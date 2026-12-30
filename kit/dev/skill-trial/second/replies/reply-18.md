The workflow contains several critical logical flaws, race conditions, and safety vulnerabilities that will cause data loss, member confusion, and potentially serious safety incidents. Below is a breakdown of what is wrong and how to fix it.

### 1. Critical Logic Error: Notice Truncation
**The Problem:**
In `pipeline.py`, `handle()` executes:
```python
text = notice.text[:NOTICE_CHARS] # NOTICE_CHARS = 6000
```
However, `history.md` states the median notice is 5,300 characters and the longest is 31,800. `feeds.md` states text is up to 40,000 characters, and critical data (tables of codes/lots) are "usually annexes at the end."
By truncating the notice to 6,000 characters, the agent **loses the UPCC codes and lot numbers** for most real-world notices.
*   `read_notice()` will fail because `printed` codes won't be found in the truncated text.
*   If it does find some codes, it misses the rest, leading to incomplete till blocks and incomplete member emails.
*   `agents.run()` in `pipeline.py` passes `text` to the agent. If the text is truncated, the agent extracts incomplete facts.

**The Fix:**
Remove the truncation. Pass the full `notice.text` to `read_notice`. The `agents` module states it handles data up to 600,000 characters, which is well above the max notice length of 40,000.
```python
# In handle():
text = notice.text  # Do not truncate
```

### 2. Critical Concurrency Bug: Pull List Race Condition
**The Problem:**
`pulls.md` states:
> `write(store, rows)` replaces the store's whole list with `rows`. **The service takes no locks.**

In `pipeline.py`, `handle()` runs concurrently for up to 40 workers (`WORKERS = 40`).
```python
rows = pulls.read(store)
rows.append(...)
pulls.write(store, rows)
```
This is a classic **Read-Modify-Write race condition**. If two notices affect the same store, Worker A reads the list, Worker B reads the same list, Worker A appends Notice A and writes, Worker B appends Notice B and writes (overwriting Worker A's change). Result: **Lost updates.** Pull lists will be missing recalls, leading to product remaining on shelves despite being recalled.

**The Fix:**
You must make the pull list update atomic. Since the `pulls` service does not provide locking, you must either:
1.  Serialize pull list updates within the application (use a global lock for `pulls` operations in `pipeline.py`).
2.  Or, if possible, extend the `pulls` service to support atomic append operations (e.g., `pulls.append(store, row)`).

For an immediate fix in `pipeline.py` without changing the `pulls` API:
```python
import threading
_pulls_lock = threading.Lock()

# In handle():
with _pulls_lock:
    rows = pulls.read(store)
    rows.append({"notice": notice.id, "upcs": facts["upcs"]})
    pulls.write(store, rows)
```
*Note: This serializes pull list updates, which may slow down processing, but it is necessary for correctness.*

### 3. Safety & Accuracy Flaw: "Check" Agent Can Override Facts
**The Problem:**
In `prompts.md`, the `draft` prompt says:
> "Where a problem disagrees with `facts`, **follow the problem**."

The `check` agent generates `problems`. If the `check` agent hallucinates or misinterprets `facts` (which it receives as input), it will generate a "problem" that contradicts the actual facts. The `draft` agent is then instructed to ignore the real `facts` and follow the hallucinated correction. This can lead to **sending incorrect recall instructions** (e.g., wrong lot numbers, wrong hazard description) to members.

**The Fix:**
The `facts` object is the source of truth. The `check` agent should flag discrepancies, but the `draft` agent should always prioritize `facts`. Change the `draft` prompt in `prompts.md`:
> "If `problems` is not empty, correct each one **only if it does not contradict `facts`. If a problem contradicts `facts`, ignore the problem and keep the original text aligned with `facts`**."

Alternatively, better yet: The `check` agent should return `ok: false` if it detects a discrepancy, but the `draft` agent should be re-run with the *original* facts and asked to fix the specific issue without being told to override facts. The current instruction is dangerous.

### 4. Operational Failure: Mail Timeout Handling
**The Problem:**
`mailer.md` states:
> "It raises `Timeout` after 30 seconds... **The email may or may not have been sent.**"

In `send_one()`, on `Timeout`, the code simply retries up to 3 times.
*   If the first send actually succeeded but timed out, the second retry sends a **duplicate email**.
*   `members.md` states: "A member gets one message per notice, **never more**."
*   `history.md` shows "Members reporting repeat emails" increasing (4, 15, 2, 6). This is likely due to this race condition.

**The Fix:**
Use the `key` parameter in `mailer.send`. `mailer.md` says:
> "If `key` is given, the service delivers at most one email for that key, ever..."

Pass a unique key per member/notice to `mailer.send`. This makes the operation idempotent.
```python
def send_one(notice, member, message):
    # Use a unique key to ensure at-most-once delivery
    key = f"recall_{notice.id}_{member.id}"
    for _ in range(SEND_TRIES):
        try:
            mailer.send(member.email, message["subject"], message["body"], key=key)
            return
        except mailer.BadAddress:
            members.flag_for_phone(member.id, notice.id)
            return
        except mailer.Timeout:
            # With a key, even if we retry, the service won't send a duplicate.
            continue
    raise Unfinished("mail service not answering")
```

### 5. Unbounded Retry Loop in `write_message`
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
This loop has no termination condition. If the `check` agent is overly strict or the `draft` agent cannot satisfy the `check` agent (e.g., due to contradictory constraints or model limitations), this loop will run **forever**.
*   `history.md` shows "Most draft rounds for one notice" hitting **412** in one week.
*   "Longest run" hit **9 h 21 min**.
*   The scheduler "skips" runs if an earlier one is alive. A stuck run blocks all subsequent recalls for hours.

**The Fix:**
Add a maximum number of retries (e.g., 5) and fall back to a manual/officer review if the agent cannot produce a passing draft.
```python
MAX_DRAFT_ROUNDS = 5

def write_message(facts):
    problems = []
    for _ in range(MAX_DRAFT_ROUNDS):
        message = agents.run("draft", {"facts": facts, "problems": problems}, tools=[])
        verdict = agents.run("check", {"facts": facts, "message": message}, tools=[])
        if verdict["ok"]:
            return message
        problems = verdict["problems"]
    
    # If we can't get a clean draft, flag for manual review instead of looping
    raise Unfinished("Draft did not pass check after multiple rounds; requires manual review")
```

### 6. Inefficient/Unsafe Approval Flow
**The Problem:**
The code checks approval *after* blocking tills and updating pull lists, but *before* sending emails.
```python
tills.block(...)
pulls.write(...)
message = write_message(facts)
buyers = members.buyers(...)
if len(buyers) > WIDE_AUDIENCE:
    decision = approvals.ask(...)
    if decision == "rejected":
        return "officer"
# send emails
```
This is generally correct for safety (block first), but:
1.  `approvals.ask` **waits** for the officer. If the officer takes >2 hours, it returns `"expired"`. The code does **not** handle `"expired"` explicitly. It will fall through and **send the emails anyway** (since it only checks for `"rejected"`). This violates the policy that "At 500 or fewer it goes out without one" and implies wide audience requires approval. If it expires, it should probably be treated as "not approved" and held for manual review, or at least logged.
2.  If the notice is rejected, the code returns `"officer"`, but the tills are already blocked and pull lists updated. This is fine per policy ("block needs no approval"), but the officer must be aware that the operational actions (blocking) have already occurred while the communication is cancelled.

**The Fix:**
Handle `"expired"` explicitly. Do not send if the decision is not `"approved"`.
```python
if len(buyers) > WIDE_AUDIENCE:
    decision = approvals.ask(notice.id, message, len(buyers))
    if decision == "rejected":
        return "officer"
    if decision == "expired":
        # Log and hold for manual review, do not auto-send
        raise Unfinished("Approval expired; requires manual handling")
# Only send if no approval was needed or it was approved
```

### 7. "Failed" Notices Are Not Retried
**The Problem:**
`main()` does:
```python
for notice in notices:
    feeds.ack(notice.id)
# ... process ...
```
`feeds.ack` marks the notice as **permanently handled**. `pending()` never returns it again.
If a notice fails (e.g., due to a transient mail timeout that exhausts retries, or an agent error), it is acknowledged and **lost**. The `alerts.page` function pagers, but the notice itself is gone from the queue. The officer must manually intervene to re-create or re-process the notice, which is error-prone.

**The Fix:**
Only `ack` a notice if it is successfully processed (`"done"` or `"officer"` with a final decision). If it fails, leave it pending for the next run, or mark it as `failed` and have a separate retry queue.
```python
results = {}
for notice, result in zip(notices, pool.map(attempt, notices)):
    if result == "failed":
        # Do not ack, let it stay in pending for next run
        # Or mark as failed and alert
        pass
    else:
        feeds.ack(notice.id)
```
*Note: This requires changing the order of operations. Currently, all are acked before processing. You must process first, then conditionally ack.*

### Summary of Changes

1.  **Remove `NOTICE_CHARS` truncation** in `pipeline.py`.
2.  **Add a lock** around `pulls.read/write` in `pipeline.py` to prevent race conditions.
3.  **Use `key` parameter** in `mailer.send` to ensure at-most-once delivery and prevent duplicates.
4.  **Add a max retry limit** to `write_message` and raise an error instead of looping forever.
5.  **Handle `"expired"`** in `approvals.ask` by raising an error or holding for manual review, not sending.
6.  **Conditionally `ack`** notices in `main()`: only ack if the result is not `"failed"`.
7.  **Update `draft` prompt** to prioritize `facts` over `problems` when they conflict.