Based on the provided workflow, configuration, and code, there are several critical issues ranging from security vulnerabilities to logic errors and operational risks.

### 1. Critical Security Vulnerability: Credential Leakage
**Issue:** In `remind()`, the `step()` function is called for `draft` and `review` with an empty environment dictionary: `step(..., {})`.
**Risk:** The `agent.run()` documentation states: *"The agent gets the variables in `env` and **none of ours**."*
However, `READ_ONLY` contains sensitive tokens (`LEDGER_READ_TOKEN`, `CRM_READ_TOKEN`). While these are passed to `research`, the `draft` and `review` steps receive no environment variables. This is actually *safe* for those specific steps (they don't need tokens), **BUT** the real issue is how `env` is handled in `step`.
*   If the intent was that *all* steps should have no access to host secrets, that is fine.
*   **However**, look at `step()`: it passes `env` directly to `agent.run`. If a developer later adds a step that *does* need a token but forgets to pass it, it fails. More importantly, if the `agent.run` implementation is faulty and doesn't strictly isolate the environment (despite the docstring), leaking `READ_ONLY` to `draft` (which generates external email content) could lead to prompt injection exfiltration of tokens.
*   **Correction:** This is likely a minor point compared to the next one, but strictly speaking, `research` is the only one that needs tokens. Ensure `draft` and `review` absolutely cannot access any host environment variables. The current code does this correctly by passing `{}`, but it's fragile if `agent.run` defaults to inheriting parent env when `env={}` is passed (standard Python behavior for `os.environ` if not explicitly cleared). **Change:** Explicitly pass `env=None` or ensure `agent.run` wipes the environment completely if no tokens are provided.

### 2. Major Logic Bug: Idempotency Key Collision
**Issue:** The idempotency key is `"reminder-%s-%s" % (invoice.id, invoice.due_date)`.
**Risk:** The cron job runs **every night** at 02:00.
*   Suppose an invoice with `due_date=2023-10-01` is overdue on Night 1. The job sends an email with key `reminder-INV123-2023-10-01`.
*   The customer does not pay. On Night 2, the invoice is still overdue. The job runs again. It tries to send an email with the **same** idempotency key `reminder-INV123-2023-10-01`.
*   The `mailer` service "drops a message whose `idempotency_key` it has already accepted."
*   **Result:** The customer **never receives a second reminder**. The system will only ever send **one** reminder per unique (invoice, due_date) pair, even if the debt persists for 30+ days.
*   **Correction:** The idempotency key must be unique per *execution run* or per *attempt*, not per static invoice attribute.
    *   **Fix:** Include a date or run ID in the key. Example: `idempotency_key=f"reminder-{invoice.id}-{datetime.now().date()}"` or use a UUID generated for the specific job run.

### 3. Data Integrity Error: Summary Mismatch
**Issue:** In `main()`, the summary is built using:
```python
summary = {i.id: status for i, status in zip(invoices, results)}
```
**Risk:** `ThreadPoolExecutor.map` returns results in the **order of the input iterable**. This is generally safe. However, if any `remind()` call fails internally and doesn't raise (it returns a string), it's fine. But if an exception *is* raised inside `remind()` (e.g., `StepFailed`), `pool.map` will propagate that exception immediately, halting the entire main thread and crashing the script before the summary is written.
*   The `remind` function catches `Exception` and returns a string `"failed: ..."`. So `pool.map` should return a list of strings.
*   **However**, if `remind` raises an exception that is *not* caught (e.g., `KeyboardInterrupt` or a bug in the try block itself, or if `ledger.overdue` fails), the script crashes.
*   **More Subtle Bug:** `zip(invoices, results)` assumes the lengths match. `pool.map` yields one item per input, so they match. This is likely okay, but fragile.
*   **Real Bug:** The `summary.json` file is overwritten every night. It does not accumulate history. This might be intended, but the filename `summary.json` suggests a single snapshot. If the goal is to track what happened "in the last 90 days" (as in `history.md`), this code does **not** append to history. It overwrites `summary.json`. The `history.md` file mentions "Runs in the last 90 days: 90" and lists steps, but `pipeline.py` does not update `history.md`. **Who updates `history.md`?** The code does not show it. This is a missing component or a bug if `history.md` is supposed to be maintained by this script.

### 4. Operational Risk: Unbounded Concurrency with LLM Costs
**Issue:** `ThreadPoolExecutor(max_workers=8)` is used.
**Risk:** `agent.run` has a `max_usd` limit of $0.50 per agent. With 8 workers, you could have 8 agents running concurrently. If there are 100 overdue invoices, this is fine. But if there are 1000 invoices, you are queuing 1000 jobs.
*   The bigger risk is **cost spikes**. If many invoices are processed, the total cost is `num_invoices * 3_steps * $0.50`.
*   **Correction:** Add a global budget check or limit the number of invoices processed per night to prevent accidental massive LLM bill runs if the `ledger.overdue` function suddenly returns a huge list due to a data error.

### 5. Code Robustness: `StepFailed` Handling
**Issue:** In `remind()`, if `step()` raises `StepFailed`, it is caught by the generic `except Exception as error` block, and the status is recorded as `"failed: ..."`. This is good.
**However**, `agent.run` documentation says: *"It doesn't raise when the agent fails."* It returns `result.ok=False`. The `step()` function checks `if not result.ok or result.model_calls == 0: raise StepFailed`. This is correct.
**But**: What if `agent.run` raises an exception due to a network timeout? The `timeout_s` is 600. If the agent hangs and the timeout is enforced by `agent.run` (raising an exception), `step()` will let it propagate, `remind()` will catch it, and return "failed". This is okay.

### 6. Missing: `history.md` Update
**Issue:** The `history.md` file contains data that `pipeline.py` does **not** generate or update.
*   `history.md` shows "Runs in the last 90 days: 90".
*   `pipeline.py` writes to `summary.json`.
*   There is no code to append to `history.md` or update the "Times run" counts for each step.
*   **Correction:** The script is incomplete. It should append its run details to `history.md` or a log file that feeds into that summary. Without this, the "history" is stale and not updated by the nightly job.

### 7. Prompt Ambiguity: Review Step
**Issue:** The `review` prompt says: *"Write REVIEW.md. Start it with 'approve' or 'reject'."*
**Code:** `if not review.startswith("approve")`.
**Risk:** If the agent writes "Approve" (capital A) or " Approved", the check `startswith("approve")` will fail, and the email will be rejected. LLMs can be inconsistent with casing.
**Correction:** Use case-insensitive check: `if review.strip().lower().startswith("approve")`.

### 8. Environment Variable Security: `READ_ONLY` Scope
**Issue:** `READ_ONLY` is defined at module level. It is passed to `research`. But `step` is a generic function.
**Correction:** Ensure that `READ_ONLY` tokens are *never* exposed to `draft` or `review` agents, as they generate external content. The current code passes `{}` to them, which is correct, but you must ensure `agent.run` does **not** merge the parent environment. If `agent.run` uses `os.environ.update(env)` instead of setting a fresh env, the host secrets would leak. The docstring says "gets the variables in env and none of ours," which implies a clean environment, but you should verify this in the `tools` implementation.

### Summary of Changes Needed

1.  **Fix Idempotency Key:** Change `idempotency_key` to include the current date or a unique run ID so that reminders are sent on consecutive days for overdue invoices.
    ```python
    idempotency_key=f"reminder-{invoice.id}-{datetime.now().strftime('%Y%m%d')}"
    ```
2.  **Case-Insensitive Review Check:** Update the review approval check to be case-insensitive.
    ```python
    if not review.strip().lower().startswith("approve"):
    ```
3.  **Update History:** Add code to append the run details (date, invoices processed, results) to `history.md` or a log file that aggregates into it.
4.  **Add Global Cost/Cap Guard:** Add a check in `main()` to limit the number of invoices processed per run (e.g., max 100) to prevent cost overruns.
5.  **Verify Environment Isolation:** Confirm that `agent.run` creates a completely isolated environment when `env={}` is passed, ensuring no host secrets leak to `draft` or `review`.
6.  **Handle `StepFailed` Explicitly:** While the generic `except` works, it’s cleaner to catch `StepFailed` specifically for better error messages, though not strictly broken.

**Most Critical:** #1 (Idempotency) and #7 (Case Sensitivity) will cause silent failures in production.