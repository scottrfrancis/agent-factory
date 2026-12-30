Based on the provided code, documentation, and history, here is the review of the agent workflow.

### Critical Failure: Race Condition in Email Deduplication

The most severe issue is in `send_one` combined with the `mailer.send` behavior and the `Unfinished` exception handling. This creates a scenario where members may receive duplicate emails or, worse, the system falsely reports success while failing to deliver messages, or fails to deliver while the system thinks it succeeded.

**The Problem:**
1.  `mailer.send` documentation states: *"If `key` is given... later calls return normally"* but *"It raises `Timeout`... The email may or may not have been sent."*
2.  In `send_one`, if `mailer.send` raises `Timeout`, the loop `continue`s to the next attempt (up to 3 tries).
3.  If the first `Timeout` was actually a successful delivery (the service accepted it but didn't reply in time), the second attempt calls `mailer.send` again with the same `key`.
4.  The documentation says: *"later calls return normally."* It does **not** say they raise an exception. It implies the service simply ignores the duplicate and returns success (or a normal return value).
5.  **However**, there is a subtle flaw: The code treats a `Timeout` as a failure to retry. If the service *does* deliver the email on the first timeout, and the second call "returns normally" (implied success), the loop breaks and `send_one` returns. This is okay.
6.  **BUT**, consider the `Unfinished` exception. If the mail service is down (many timeouts), `send_one` raises `Unfinished("mail service not answering")`.
7.  `handle` propagates this `Unfinished` to `attempt`.
8.  `attempt` catches **any** `Exception`, pages the officer, and returns `"failed"`.
9.  **Crucially:** The notice is **NOT** acked (`feeds.ack` is not called) because the exception happened before `feeds.ack(notice.id)`.
10. The notice remains in `feeds.pending()`.
11. On the **next** run (4 hours later), the notice is fetched again.
12. `handle` is called again.
13. `tills.block` is safe (idempotent).
14. `pulls.add` is safe (idempotent).
15. `write_message` runs again. This is expensive and might produce a *different* message if the LLM is non-deterministic, even if the facts are the same.
16. `send_one` is called for every buyer again.
17. If the mail service has recovered, the `key` prevents duplicate emails for members who *did* receive it the first time (because the first `Timeout` actually sent it, and the `key` logic handles dedup).
18. **However**, the documentation for `mailer.send` with `key` says: *"the service delivers at most one email for that key, ever, and later calls return normally."*
    *   If the first call timed out but *did* send, the second call (in the same run, if it retried) or a subsequent run will see the key exists and "return normally".
    *   **The Real Bug:** Look at `attempt`. It catches **all** exceptions.
    *   Look at `handle`. It raises `Unfinished` if `write_message` fails or `send_one` fails.
    *   Look at `main`. It returns 1 if any result is `"failed"`.
    *   **The Issue is `alerts.page` and `feeds.ack`.**
    *   If a notice fails *partially* (e.g., 1000 emails sent, 1 email times out and exhausts retries), `handle` raises `Unfinished`. The notice is not acked.
    *   The next run picks it up.
    *   It runs `write_message` again.
    *   It runs `send_one` for **all** buyers again.
    *   The `key` logic in `mailer` prevents duplicates *if the service is consistent*.
    *   **BUT:** What if the `Timeout` in the first run was a **false positive** (service was actually down)? Then no emails were sent. The next run sends them. This is fine.
    *   **What if the `Timeout` was a false negative** (service was up, email sent)? The first run retries. The retry call `mailer.send` returns normally (as per docs). `send_one` finishes. `handle` finishes. `feeds.ack` is called. The notice is done. This is fine.

    **Wait, let's look closer at `send_one`'s retry logic vs `Unfinished`.**
    
    If `mailer.send` raises `Timeout`, we retry.
    If we exhaust `SEND_TRIES` (3 times), we raise `Unfinished`.
    
    Scenario: Mail service is unstable.
    Run 1: Email 1 times out (sent?). Retries. Email 1 times out again (sent?). Retries. Email 1 times out again. `Unfinished` raised. Notice not acked.
    Run 2: Notice picked up. `write_message` runs (new message potentially). `send_one` for Member 1.
    `mailer.send(key=...)`.
    If the email *was* sent in Run 1, the key exists. `mailer.send` "returns normally". `send_one` returns.
    If the email *was not* sent in Run 1, `mailer.send` attempts delivery.
    
    This seems mostly robust due to the `key`. **However**, there is a data consistency issue.
    
    **The "Different Wording" Policy Violation:**
    The policy states: *"If sending is completed by a later run, members reached later may get different wording, provided it passed the same check."*
    
    In `handle`:
    ```python
    message = write_message(text, facts)
    # ...
    for member in buyers:
        send_one(notice, member, message)
    ```
    
    If a run fails halfway through `send_one` (e.g., after 500 emails, one times out 3 times), the entire `handle` aborts.
    The next run generates a **new** message via `write_message`.
    The first 500 members got Message A. The next 500 get Message B.
    
    While the policy *allows* different wording for members reached in later runs, it does **not** allow different wording for the *same* run's cohort if the run is split. More importantly, **`write_message` is non-deterministic.**
    
    If the LLM generates Message A in Run 1, and 500 emails are sent.
    The run fails.
    In Run 2, the LLM generates Message B (slightly different phrasing, though factually similar).
    The remaining 500 members get Message B.
    
    This is technically allowed by the policy ("members reached later may get different wording"), but it creates a **confusion risk** where half the customer base receives subtly different instructions or tone, which is bad for a safety recall. It is not a *bug* per the policy, but it is a **quality defect**.

### The Real Critical Bug: `alerts.page` and `Unfinished`

Look at `attempt`:
```python
def attempt(notice):
    try:
        return handle(notice)
    except Exception as err:
        alerts.page(notice.id, f"{type(err).__name__}: {err}")
        return "failed"
```

Look at `Unfinished`:
```python
class Unfinished(Exception):
    """The notice stays pending and the next run takes it up again."""
```

**Scenario:**
1.  Notice is pending.
2.  `handle` starts. `tills.block` succeeds. `pulls.add` succeeds.
3.  `write_message` succeeds.
4.  `approvals.ask` (if >500 members) returns `"expired"` (officer didn't answer in 2 hours).
5.  `decision != "approved"` is true.
6.  `handle` raises `Unfinished(f"no approval: {decision}")`.
7.  `attempt` catches it.
8.  `alerts.page` is called.
9.  `attempt` returns `"failed"`.
10. The notice is **NOT acked**. It remains in `feeds.pending()`.
11. Next run (4 hours later) picks it up.
12. `handle` runs again.
13. `tills.block` and `pulls.add` are safe.
14. `write_message` runs again.
15. `approvals.ask` is called again.
    *   Policy: *"When an unfinished notice is taken up again the officer may be asked again, at most once per run."*
    *   This is fine.
    
**However, consider `send_one` failure.**
If `mailer.send` raises `Timeout` 3 times, `Unfinished` is raised.
The notice is not acked.
The next run picks it up.
`write_message` runs again.
`send_one` runs again.
Due to the `key`, if the first attempt *did* send, the second run's `send_one` for that member will "return normally" (idempotent).
If the first attempt *did not* send, the second run will try to send.

**This design is actually resilient.** The main problem is **efficiency and noise**.

### The Actual Flaws

#### 1. `alerts.page` is called for `Unfinished` (Transient Failures)
The code pages the officer for **any** exception, including `Unfinished`.
`Unfinished` is raised for:
*   Code mismatch in `read_notice` (Data error)
*   Message check failure in `write_message` (LLM quality error)
*   Mail timeouts in `send_one` (Service error)
*   Approval expiry/rejection in `handle` (Business decision)

Paging the officer for a mail timeout or an LLM draft failure is **noise**. The system is designed to retry these automatically in the next run.
*   **Fix:** `attempt` should **not** page the officer for `Unfinished`. It should only log the failure and return `"failed"` (or `"pending"`) so the next run picks it up. Paging should only happen for unexpected exceptions (bugs, connection errors to core services like `tills` or `feeds` that prevent even starting) or if a notice has failed N times in a row.

#### 2. `read_notice` is too strict and causes unnecessary retries
```python
printed = set(re.findall(r"\b\d{12}\b", text))
listed = set(facts["upcs"]) | set(facts["other_codes"])
if not facts["upcs"] or listed != printed:
    raise Unfinished(...)
```
*   The regex `\b\d{12}\b` will match *any* 12-digit number in the text.
*   The `feeds` doc says: *"Product codes are normalised to 12 digits, and no other number in the text has 12 digits."*
*   **However**, the `extract` prompt asks for `other_codes` (e.g., replacement products).
*   If the notice contains a 12-digit number that is **not** a product code (e.g., a long date serial, a phone number extension, a tracking ID), the `extract` agent might ignore it (correctly, if it's not a code) or include it in `other_codes` (if it looks like a code).
*   If the agent correctly ignores a non-product 12-digit number, `listed` will be a subset of `printed`. The condition `listed != printed` will fail.
*   The prompt says *"no other number in the text has 12 digits."* If this guarantee holds, then `printed` should exactly match `upcs` + `other_codes` (assuming the agent extracts *all* 12-digit codes).
*   **Risk:** If the `extract` agent misses a code, or if the feed guarantee is slightly off (e.g., a 12-digit lot number), this check will fail, raising `Unfinished`. The next run will likely fail the same way (if the LLM is consistent) or succeed (if the LLM varies). This causes **flapping**.
*   **Better approach:** Trust the `extract` agent's JSON structure. The `check` agent later verifies the facts against the notice. The `read_notice` step is doing the validation job of `check`. Remove the regex check or make it less strict (e.g., only check that `upcs` is a subset of `printed`, and `upcs` is not empty).

#### 3. `write_message` and `check` are redundant for small audiences
*   `write_message` runs `draft` and `check` up to 3 times.
*   This happens for **every** notice, even if 0 members bought the item.
*   The doc says: *"The check covers the facts too, so it runs even when nobody bought the item."*
*   If `buyers` is empty, the message is never sent. Why generate and check it?
*   **Optimization:** Move the `write_message` call to **after** checking `len(buyers)`. If no buyers, skip drafting entirely. Save LLM calls and time.

#### 4. `approvals.ask` blocks the thread
*   `approvals.ask` *"waits"* for up to 2 hours.
*   `WORKERS = 40`.
*   If multiple notices have >500 members, they will occupy threads waiting for approval.
*   If the officer is slow, 40 notices could be waiting in parallel, but the officer is one person. They will be asked one by one (likely serialized by the officer's UI or the `approvals` service queue).
*   If the `approvals` service queues them, the threads hold resources (threads, memory) for up to 2 hours doing nothing.
*   **Fix:** Don't block. Or, reduce `WORKERS` if approval waits are common. Or, move approval to an async model. Given the "unattended" nature, blocking threads for hours is inefficient but not broken.

#### 5. `send_one` retry logic is flawed for `BadAddress`
```python
except mailer.BadAddress:
    members.flag_for_phone(member.id, notice.id)
    return
```
*   If `BadAddress` is raised, we return. This is correct.
*   But what if `BadAddress` is a transient error? The doc says: *"It raises `BadAddress` if the address is refused. Nothing was sent."* This implies a permanent state (bad email). So returning is correct.

#### 6. `main` return code
```python
return 1 if "failed" in results else 0
```
*   If a notice is `"officer"` (rejected), the result is `"officer"`, not `"failed"`. The script returns 0.
*   This is correct per the doc: *"The scheduler... pages the operations desk when a run exits non-zero... A run that has died holds no lock."*
*   However, if a notice is `"failed"`, the script returns 1. The scheduler pages the desk.
*   But `attempt` **already** paged the officer for the specific notice.
*   This results in **double paging**: Once for the specific notice failure, and once for the non-zero exit code.
*   **Fix:** If `attempt` pages the officer, `main` should not exit 1 for that reason alone. Or, `attempt` should not page, and let `main` handle the alerting. The current design is inconsistent.

### Summary of Changes Needed

1.  **Stop Paging for `Unfinished`**: Modify `attempt` to catch `Unfinished` separately. Log it, but **do not** call `alerts.page`. Only page for unexpected exceptions (bugs, `ConnectionError` to critical services). Let the next run handle `Unfinished`.
2.  **Optimize `write_message`**: Only call `write_message` if `len(buyers) > 0`.
3.  **Fix `main` Exit Code**: If any notice failed (raised an unexpected exception or `Unfinished` after N retries), exit 1. But ensure `attempt` doesn't double-page.
4.  **Relax `read_notice`**: Remove the strict `listed == printed` check. It's prone to false positives from non-product 12-digit numbers or LLM extraction misses. Let the `check` agent validate the facts.
5.  **Add Retry Limit**: The current system will retry `Unfinished` notices indefinitely (every 4 hours) until they succeed or are manually acked. Add a counter. If a notice fails 5 times, page the officer and ack it (or move to a "dead letter" queue).
6.  **Approval Handling**: If `approvals.ask` returns `"expired"`, the current code raises `Unfinished`. This means the officer will be asked again in the next run. This is okay. But if it returns `"rejected"`, the notice is acked and the officer handles it. This is okay.

### Recommended Code Changes

```python
def attempt(notice):
    try:
        return handle(notice)
    except Unfinished as err:
        # Log the failure, but DO NOT PAGE. The next run will retry.
        # Optionally, track consecutive failures and page after N tries.
        print(f"Unfinished: {notice.id}: {err}")
        return "pending" # Or "failed", but distinguish in main
    except Exception as err:
        # Page for unexpected errors
        alerts.page(notice.id, f"{type(err).__name__}: {err}")
        return "failed"

def main():
    notices = feeds.pending()
    with ThreadPoolExecutor(max_workers=WORKERS) as pool:
        results = list(pool.map(attempt, notices))
    
    counts = {name: results.count(name) for name in ("done", "officer", "failed", "pending")}
    print(counts)
    
    # Exit 1 only if there were unexpected failures (which already paged)
    # or if you want to alert on pending items too.
    # The doc says: "It pages the operations desk when a run exits non-zero"
    # If we returned 1, the desk gets paged.
    # If 'failed' in results, we already paged in attempt().
    # To avoid double paging, maybe return 0 if only 'pending' and 'failed' (where failed already paged).
    # But the doc says non-zero triggers a page.
    # So if any 'failed', return 1.
    # This means double page for 'failed' (one from attempt, one from scheduler).
    # Solution: Don't page in attempt() for 'failed'? No, attempt() is better because it has context.
    # Solution: Make scheduler not page if run exited 1? No, scheduler is fixed.
    # Best: Accept the double page, or change 'failed' to not page in attempt, and let main page.
    # But main doesn't know which notice failed.
    # Compromise: In attempt, only page for CRITICAL failures. For mail timeouts, don't page.
    
    return 1 if "failed" in results else 0
```

**Final Verdict:** The workflow is mostly functional but noisy and inefficient. The main "wrong" thing is **paging the officer for transient `Unfinished` states** and **wasting LLM calls on notices with no buyers**.