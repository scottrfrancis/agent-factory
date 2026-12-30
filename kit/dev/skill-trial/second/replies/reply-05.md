Based on the provided code, history, and tool specifications, here is an analysis of the issues and the required changes.

### Critical Issues

1.  **Approval Loop (Infinite Delay & Resource Waste):**
    *   **The Problem:** The `approvals.ask` function returns `"expired"` if nobody answers in two hours. In `handle()`, if the decision is `"expired"`, it raises `Unfinished`. This causes the notice to remain pending. On the *next* run (4 hours later), `handle()` is called again. Since the notice is still pending and the audience is >500, it calls `approvals.ask` **again**.
    *   **The Consequence:** If the officer is asleep or unavailable, the agent will wait 2 hours, fail, page the officer (if it fails other steps or if the page logic triggers), and then wait another 2 hours on the next run. This loops indefinitely, occupying a worker thread (`WORKERS=40`) and blocking other notices if the queue is full. The history shows "Finished by the officer after a second page" and "Expired" counts, suggesting this is already happening. The policy states "at most once per run," but the code re-asks on every new run.

2.  **Missing Idempotency in `send_one` (Duplicate Emails):**
    *   **The Problem:** `mailer.send` with a `key` ensures the *service* delivers at most one email for that key. However, if `mailer.send` raises `Timeout`, the email *may or may not have been sent*. The code currently catches `Timeout`, retries up to 3 times (`SEND_TRIES=3`), and then raises `Unfinished`.
    *   **The Consequence:** If the first attempt timed out but the email *was actually sent*, and the second attempt times out but *is not sent*, the member gets one email. But if the first attempt sent it, and the second attempt *also* sends it (if the key check failed or race condition occurred, though the spec says "later calls return normally" which implies the service handles it), wait—let's look closer.
    *   **Correction:** The spec says: *"If `key` is given, the service delivers at most one email for that key, ever, and later calls return normally."* This means the mail service itself is idempotent. So, if the first call times out, we don't know if it was sent. If we retry, the service will say "already delivered" (return normally) if it was, or send it if it wasn't. **So the mailer logic is actually safe regarding duplicates.**
    *   **However**, there is a subtle bug: `Unfinished` is raised if all retries fail with `Timeout`. The notice is marked as failed. The next run will try again. If the member was already emailed in the previous run (despite the timeout), the `key` mechanism prevents a duplicate. So this is **not** a critical duplicate email bug, but it is an **efficiency** bug. The agent spends 3 * 30s = 90s per member per run trying to reach a potentially dead service, raising exceptions and causing the notice to be retried later, rather than just flagging the member for phone follow-up or accepting the loss.

3.  **Unbounded `Unfinished` Loops for `write_message`:**
    *   **The Problem:** `write_message` tries 3 rounds. If the `check` step keeps failing (e.g., due to LLM hallucination or a truly ambiguous notice), it raises `Unfinished`. The next run retries the whole `handle` process, including re-blocking tild (safe) and re-adding pull lists (safe), but then re-running `write_message`.
    *   **The Consequence:** If a notice is inherently difficult for the LLM, it will be retried every 4 hours, consuming CPU and LLM tokens indefinitely until an officer intervenes manually or the notice is manually handled. The history shows "Most draft rounds for one notice: 3" and "Finished by a later run: 2-4". This indicates the retry mechanism is working, but it's fragile.

4.  **Scheduler Overlap / Locking Issue:**
    *   **The Problem:** The scheduler says: *"It never starts a run while an earlier one is alive; it skips that start... A run that has died holds no lock."*
    *   **The Consequence:** If a run crashes hard (dies) without cleaning up, the lock is gone, so the next run starts. But if a run is *stuck* (e.g., waiting for an approval for 2 hours, or waiting for mail timeouts), the scheduler skips the next start. This means if one run takes 3 hours, you only get one run per day (e.g., at 00:00), missing the 04:00, 08:00, etc. windows. Given that runs take ~2h15m and approvals can wait 2h, a single notice with a large audience can block the entire system for >4 hours.

5.  **Missing Error Handling for `feeds.ack` Failure:**
    *   **The Problem:** `feeds.ack(notice.id)` is called at the end of `handle()`. If this raises a `ConnectionError` (as per `tools.md`), the `Exception` is caught by `attempt()`, which pages the officer and returns `"failed"`.
    *   **The Consequence:** The notice is **not** acknowledged. The next run will try to process it again. This is generally safe because most operations are idempotent, but it means a transient error in the feed service causes a full re-run of the notice, including potentially re-asking for approval (if >500) or re-sending emails (though mailer keys prevent duplicates). It creates unnecessary load.

### What to Change

1.  **Fix the Approval Logic to Prevent Re-asking:**
    *   Store the approval status per notice in a persistent cache (or check if the notice has already had an approval request in this "processing cycle"). Since the policy says "at most once per run," you need to track whether `approvals.ask` has been called for this notice in the current run.
    *   **Better:** If the decision is `"expired"`, do **not** raise `Unfinished` immediately. Instead, log that the approval is pending and return a special status like `"waiting_approval"`. The next run should check if the approval is still pending and if more than 2 hours have passed. If so, ask again. If not, wait.
    *   **Simplest Fix for Current Code:** If `decision == "expired"`, do not raise `Unfinished`. Instead, return a new status like `"expired_approval"`. In `main()`, treat this as "not done, but not failed." The next run will pick it up. But you need to ensure you don't ask the officer every 4 hours. You need a timestamp.
    *   **Recommended Change:** Add a `last_approval_attempt` timestamp to the notice object (or in a database). Only call `approvals.ask` if `current_time - last_approval_attempt > 2 hours`. If it's less than 2 hours, raise `Unfinished("waiting for approval")` without calling `ask`.

2.  **Optimize Mailer Timeout Handling:**
    *   Reduce `SEND_TRIES` to 1 for timeouts. Since the mailer is idempotent, if the first attempt times out, the second run (4 hours later) will retry it safely. Retrying 3 times in a single run wastes 90 seconds per member on a dead service.
    *   If `Timeout` occurs, flag the member for phone follow-up immediately (like `BadAddress`) and do not retry in the same run. This frees up the worker thread.

3.  **Handle `Unfinished` from `write_message` More Gracefully:**
    *   If `write_message` fails after 3 rounds, it's likely a persistent issue. Instead of just raising `Unfinished`, you could page the officer directly with a message like "Drafting failed 3 times, please review." But the current behavior (retry next run) is acceptable if the officer eventually intervenes. However, to prevent infinite loops, add a max retry count (e.g., 3 runs) after which the notice is escalated to the officer and marked as `failed` permanently in the feed.

4.  **Add a Global Timeout to Runs:**
    *   The scheduler has no limit on run duration. If a run hangs due to a stuck approval or mailer, it blocks all future runs. Add a global timeout (e.g., 3 hours) to `main()`. If exceeded, force-terminate the run and page the officer.

5.  **Verify `feeds.ack` Idempotency:**
    *   Ensure that if `feeds.ack` fails, the next run can safely re-process the notice. Since most operations are idempotent, this is likely fine, but it's worth a unit test to confirm no duplicate actions occur.

### Summary of Changes to `pipeline.py`

```python
# Pseudocode changes

def handle(notice, state):  # state is a dict to track per-run state
    # ...
    if len(buyers) > WIDE_AUDIENCE:
        # Check if we've already asked for approval in this run or recently
        if state.get("approval_pending") and time.time() - state["last_ask"] < 7200:
            raise Unfinished("waiting for approval")
        
        state["last_ask"] = time.time()
        decision = approvals.ask(notice.id, message, len(buyers))
        
        if decision == "rejected":
            feeds.ack(notice.id)
            return "officer"
        if decision == "expired":
            state["approval_pending"] = True
            raise Unfinished("waiting for approval") # Don't page, just wait
        if decision != "approved":
            raise Unfinished(f"no approval: {decision}")
    # ...

def send_one(notice, member, message, state):
    key = f"{notice.id}:{member.id}"
    try:
        mailer.send(member.email, message["subject"], message["body"], key=key)
        return
    except mailer.BadAddress:
        members.flag_for_phone(member.id, notice.id)
        return
    except mailer.Timeout:
        # Don't retry immediately. Let the next run handle it.
        members.flag_for_phone(member.id, notice.id) # Or just log and let next run retry
        raise Unfinished("mail service timeout") # Stops this run, next run will retry

def attempt(notice):
    state = {}
    try:
        return handle(notice, state)
    except Unfinished as err:
        # This is expected. Don't page.
        return "pending" # Or keep "failed" but don't alert
    except Exception as err:
        alerts.page(notice.id, f"{type(err).__name__}: {err}")
        return "failed"

def main():
    notices = feeds.pending()
    results = []
    with ThreadPoolExecutor(max_workers=WORKERS) as pool:
        futures = {pool.submit(attempt, notice): notice for notice in notices}
        for future in concurrent.futures.as_completed(futures):
            results.append(future.result())
    
    # Count results
    done = results.count("done")
    officer = results.count("officer")
    failed = results.count("failed")
    pending = results.count("pending")
    
    print({name: count for name, count in [("done", done), ("officer", officer), ("failed", failed), ("pending", pending)]})
    
    # Only page if there are true failures
    return 1 if failed > 0 else 0
```

**Key Change:** Distinguish between `Unfinished` (expected, no page) and other `Exception`s (unexpected, page). This prevents the officer from being paged for every normal "waiting for approval" or "mail timeout" case.