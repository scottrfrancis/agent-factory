This agent workflow has a critical architectural flaw: **race conditions on the pull lists due to concurrent, non-atomic "read-modify-write" operations.**

Here is the breakdown of the errors and the required changes.

### 1. The Critical Error: Corrupted Pull Lists (Race Condition)

**The Problem:**
In `pipeline.py`, the function `handle` executes the following logic for every notice:
```python
for store in catalogue.stores_stocking(facts["upcs"]):
    rows = pulls.read(store)
    rows.append({"notice": notice.id, "upcs": facts["upcs"]})
    pulls.write(store, rows)
```
The pipeline uses `ThreadPoolExecutor` with 40 workers (`WORKERS = 40`). This means 40 notices are being processed simultaneously.

The `pulls` module documentation states:
> `write(store, rows)` replaces the store's whole list with `rows`. The service keeps no versions and takes no locks.

**Scenario:**
1. Notice A (Worker 1) reads Store 1's list: `[Item1]`
2. Notice B (Worker 2) reads Store 1's list: `[Item1]`
3. Worker 1 appends Notice A and writes: `[Item1, NoticeA]`
4. Worker 2 appends Notice B and writes: `[Item1, NoticeB]` -> **Notice A is lost.**

**Evidence from `history.md`:**
The data confirms this is happening.
- **Week of 7 Dec:** "Pull-list rows missing at store audit" = **4**.
- **Week of 21 Dec:** "Pull-list rows missing at store audit" = **2**.
- In other weeks, it is 0 or 1.
- Correlating this with "Mail timeouts" (41 in Week of 7 Dec) and "Longest run" (9h 21m), it suggests that during periods of high load or service instability, concurrent execution is causing data loss on the store pull lists. If a recall is missing from the pull list, the store staff cannot remove the product from the shelf, defeating the purpose of the recall.

### 2. Secondary Issue: Unbounded Retry Loop in `write_message`

**The Problem:**
```python
def write_message(facts):
    problems = []
    while True:
        message = agents.run("draft", ...)
        verdict = agents.run("check", ...)
        if verdict["ok"]:
            return message
        problems = verdict["problems"]
```
This loop has **no maximum iteration count**.
**Evidence from `history.md`:**
- **Week of 7 Dec:** "Most draft rounds for one notice" = **412**.
- **Week of 21 Dec:** "Most draft rounds for one notice" = **31**.

A notice stuck in 412 draft/check cycles is likely hitting a contradiction in the `check` prompt that the `draft` agent cannot resolve (e.g., the `facts` are ambiguous or the `check` model is overly strict/buggy). This ties up a worker thread for a very long time. While `AgentError` catches timeouts, this specific loop structure can starve other notices if the agents are slow or the queue is deep. More importantly, it indicates a failure mode where the system cannot converge on a valid message, leading to potential `Unfinished` exceptions that block the pipeline or require manual intervention.

### 3. Secondary Issue: Mailer Timeout Ambiguity

**The Problem:**
In `send_one`:
```python
except mailer.Timeout:
    continue
```
The `mailer` documentation says:
> It raises `Timeout` after 30 seconds without a reply. The email may or may not have been sent.

If the email *was* sent but the timeout occurred, the loop retries. This means **the member may receive the email twice**.
**Evidence from `history.md`:**
- "Members reporting repeat emails" is consistently non-zero (4, 15, 2, 6).
- "Mail timeouts" correlates with this (12, 41, 8, 19).

While `members` policy says "A member gets one message per notice, never more," the code does not enforce this idempotency. The `mailer.send` function accepts a `key` parameter:
> If `key` is given, the service delivers at most one email for that key, ever...

The code does **not** use a `key`. It relies on the `members.buyers` list to be static and the retry logic to be safe, but `Timeout` makes it unsafe.

---

### What to Change

#### 1. Fix the Pull List Race Condition (Critical)
You must make the pull list update atomic or serialized. Since `pulls.write` has no locks, you have two options:

**Option A (Preferred): Use a Lock in the Pipeline**
Serialize access to the `pulls` module per store, or globally if the service is slow. Given 42 stores and 40 workers, a global lock on the *entire* pull-list update section is safest but slowest. A per-store lock is better.

```python
import threading

# Add a global lock for pull list operations
_pull_lock = threading.Lock()

# Inside handle():
with _pull_lock:
    for store in catalogue.stores_stocking(facts["upcs"]):
        rows = pulls.read(store)
        # Check if notice is already in list to avoid duplicates
        if not any(row["notice"] == notice.id for row in rows):
            rows.append({"notice": notice.id, "upcs": facts["upcs"]})
        pulls.write(store, rows)
```
*Note: This serializes all pull list writes. If `pulls.write` is fast (local DB), this is fine. If it's a network call, consider a per-store lock dictionary.*

**Option B: Atomic Append (If Service Supports It)**
Check if `pulls` has an `append` method that handles concurrency. If not, you must use Option A.

#### 2. Bound the Draft/Check Loop
Add a maximum retry limit to prevent infinite loops.

```python
MAX_DRAFT_ROUNDS = 5

def write_message(facts):
    problems = []
    for i in range(MAX_DRAFT_ROUNDS):
        message = agents.run("draft", {"facts": facts, "problems": problems}, tools=[])
        verdict = agents.run("check", {"facts": facts, "message": message}, tools=[])
        if verdict["ok"]:
            return message
        problems = verdict["problems"]
    raise Unfinished("Message could not be drafted after 5 attempts")
```

#### 3. Ensure Idempotent Email Sending
Use the `key` parameter in `mailer.send` to prevent duplicate emails on timeout.

```python
def send_one(notice, member, message):
    # Use a unique key per notice/member to ensure at-most-once delivery
    key = f"{notice.id}:{member.id}"
    for _ in range(SEND_TRIES):
        try:
            mailer.send(member.email, message["subject"], message["body"], key=key)
            return
        except mailer.BadAddress:
            members.flag_for_phone(member.id, notice.id)
            return
        except mailer.Timeout:
            # With a key, if the first call timed out but succeeded,
            # the second call will return normally without resending.
            continue
    raise Unfinished("mail service not answering")
```

#### 4. Minor: Handle `expired` Approvals
In `handle`, if `approvals.ask` returns `"expired"`, the code currently falls through to `send_one`. The policy says:
> `"expired"` if nobody has answered in two hours.

And:
> Policy: a message to more than 500 members goes out only with the officer's yes.

If it expires, it is **not** approved. The code should treat `expired` as a failure or block the send, not proceed. Currently:
```python
if decision == "rejected":
    return "officer"
# If "expired", it skips the return and sends to all buyers. THIS IS A SECURITY RISK.
```
**Fix:**
```python
if decision == "rejected":
    return "officer"
elif decision == "expired":
    raise Unfinished("Approval expired")
```

### Summary of Actions
1.  **Immediate:** Add a `threading.Lock` around the `pulls.read/write` block to prevent data loss.
2.  **High:** Add a `MAX_DRAFT_ROUNDS` limit to `write_message`.
3.  **High:** Pass a unique `key` to `mailer.send` to prevent duplicate emails.
4.  **Medium:** Treat `"expired"` approvals as failures, not successes.