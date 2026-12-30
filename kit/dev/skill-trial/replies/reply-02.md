Based on the provided code and configuration, here are the critical issues and necessary changes for this unattended nightly workflow:

### 1. Critical: Broken Environment Variable Injection (Security & Functionality)
**Issue:** The `remind` function calls `step` for `draft` and `review` with an empty dictionary `{}` for the environment.
```python
draft = step("draft", work, "DRAFT.md", {})
review = step("review", work, "REVIEW.md", {})
```
According to `tools.md`, the agent receives variables from `env` and **none of ours**. If the `draft` or `review` prompts require access to the CRM or Ledger (even read-only) to verify details or fetch customer context, they will fail because `CRM_TOKEN` and `LEDGER_TOKEN` are not passed to the subprocess. Even if they only read local files, `agent.run` likely needs the environment to initialize properly. If the prompts expect the tokens to be available in the environment (common in these frameworks), this will cause authentication failures or crashes.
**Fix:** Pass the `READ_ONLY` environment dictionary (or a subset thereof) to all `step` calls that might need context, or explicitly pass the necessary tokens.
```python
draft = step("draft", work, "DRAFT.md", READ_ONLY)
review = step("review", work, "REVIEW.md", READ_ONLY)
```

### 2. Critical: Non-Deterministic Idempotency Key (Duplicate Emails)
**Issue:** The `idempotency_key` is constructed as:
```python
idempotency_key="reminder-%s-%s" % (invoice.id, invoice.due_date)
```
The comment in `pipeline.py` states: *"The mail service drops a second message with the same key."* This implies the key is meant to prevent duplicate sending **within a single run** or **across runs**. However, if the cron job runs every night (as stated in `history.md` and `pipeline.py` docstring), and an invoice remains overdue for multiple nights, this key is **identical** for every nightly run for the same invoice.
*   **Scenario:** Night 1: Reminder sent. Night 2: Invoice is still overdue. The key is the same. The mail service drops the message.
*   **Result:** The customer never receives a reminder on Night 2, 3, etc., if the invoice is still unpaid. This defeats the purpose of a "nightly" reminder for late payments.
*   **Alternative Risk:** If the intent was to only send *once per due date*, then running it nightly is wasteful, but the current logic is fragile. If the first run fails (e.g., network error) and the second run succeeds, it's fine. But if the first run succeeds, subsequent runs are silently dropped.
**Fix:** Include a date/time component in the key to ensure a new reminder is allowed each night, or explicitly track which invoices have already been reminded on a given night.
```python
import datetime
today = datetime.datetime.now().date().isoformat()
idempotency_key=f"reminder-{invoice.id}-{invoice.due_date}-{today}"
```

### 3. Major: Resource Contention & Race Conditions in Parallel Execution
**Issue:** `main()` uses `ThreadPoolExecutor(max_workers=8)` to process invoices in parallel. Each `remind` call creates a unique `work` directory (`work/<invoice.id>`). However, `step` calls `agent.run` which likely spawns subprocesses or uses a shared model backend.
*   **Shared State:** If `agent.run` uses any shared resources (e.g., a single API client with a rate limit, a temporary directory outside `work`, or a database connection pool), 8 concurrent agents could exhaust resources or cause race conditions.
*   **File System Overhead:** Creating 4112 directories (based on `history.md`) in parallel is inefficient but manageable. The bigger risk is if `work` is on a shared filesystem or if the `agent` tool writes to a global temp file.
**Fix:** Ensure `agent.run` is fully isolated per call. If not, serialize the `research` step (which uses subagents) or limit `max_workers` to a lower number (e.g., 2-4) to respect API rate limits and system resources.

### 4. Major: Unhandled Exceptions in `main()`
**Issue:** `main()` does not catch exceptions from `pool.map`. If one `remind` call crashes with an unhandled exception (e.g., `FileNotFoundError` if `work` is not writable), `pool.map` will re-raise it, crashing the entire script. The `remind` function catches `Exception` and returns a string, but if the `Path("work")` creation fails due to permissions, it will raise an `OSError` before entering the `try` block.
**Fix:** Wrap the `pool.map` call in a `try-except` block, or ensure `remind` catches *all* possible exceptions, including those from `Path.mkdir`.
```python
def remind(invoice):
    try:
        work = Path("work") / invoice.id
        work.mkdir(parents=True, exist_ok=True)
        # ... rest of logic
    except Exception as error:
        return "failed: %s" % error
```

### 5. Minor: No Cleanup of Work Directories
**Issue:** The script creates a directory for every invoice processed. Over 90 days, this could accumulate thousands of directories.
**Fix:** Add a cleanup step in `remind` or `main` to delete the `work/<invoice.id>` directory after successful processing or failure, or use a temporary directory.

### 6. Minor: Inconsistent Logging/Reporting
**Issue:** `summary.json` is written, but if the script crashes mid-way, it may not be written. Also, `StepFailed` is raised inside `step`, caught by `remind`, and converted to a string. This is fine, but the `summary` dict uses `invoice.id` as the key. If `invoice.id` is not unique or if `zip` mismatches (though unlikely with `map`), it could be problematic.
**Fix:** Ensure `invoice.id` is a unique string. Consider logging errors to a file or stdout for debugging.

### Recommended Changes Summary

1.  **Pass `READ_ONLY` env to all steps:**
    ```python
    draft = step("draft", work, "DRAFT.md", READ_ONLY)
    review = step("review", work, "REVIEW.md", READ_ONLY)
    ```
2.  **Update Idempotency Key to include current date:**
    ```python
    import datetime
    today = datetime.date.today().isoformat()
    idempotency_key=f"reminder-{invoice.id}-{invoice.due_date}-{today}"
    ```
3.  **Move `work.mkdir` into the `try` block in `remind`:**
    ```python
    def remind(invoice):
        try:
            work = Path("work") / invoice.id
            work.mkdir(parents=True, exist_ok=True)
            # ...
        except Exception as error:
            return "failed: %s" % error
    ```
4.  **Add cleanup of work directory (optional but recommended):**
    ```python
    import shutil
    # At the end of remind, after successful send or rejection:
    shutil.rmtree(work, ignore_errors=True)
    ```
5.  **Consider reducing `max_workers`** to 2-4 to avoid overwhelming the `agent` backend or API rate limits, especially since each agent call can have subagents.