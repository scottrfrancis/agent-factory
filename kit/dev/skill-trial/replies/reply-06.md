Here is a review of the `pipeline.py` workflow, identifying critical bugs, logical errors, and operational risks.

### 1. Critical Bug: Variable Name Collision (`key`)
**The Problem:**
In the `remind` function:
```python
mailer.send(crm.email(invoice.customer), draft, key=os.environ["MAIL_KEY"],
            idempotency_key="reminder-%s-%s" % (invoice.id, invoice.due_date))
```
The argument `key` in `mailer.send` is likely intended to be the API authentication key or a specific field in the mail service. However, looking at `tools.md`, `mailer.send` expects `(to, body, key, idempotency_key=None)`.
If `os.environ["MAIL_KEY"]` is **not** set in the environment, this will raise a `KeyError` at runtime, causing every single invoice to fail with `failed: 'MAIL_KEY'`.
Even if it is set, passing it as the third positional argument (`key=...`) is correct syntax-wise, but the variable name `key` is ambiguous. More critically, if `os.environ` does not contain `MAIL_KEY`, the entire night run fails for every invoice.

**Recommendation:**
Verify that `MAIL_KEY` exists in the environment. If it is optional, handle its absence. If it is required, fail fast with a clear error before starting the loop, rather than failing per-invoice.

### 2. Critical Bug: Idempotency Key Does Not Account for Time
**The Problem:**
```python
idempotency_key="reminder-%s-%s" % (invoice.id, invoice.due_date)
```
The idempotency key is based on `invoice.id` and `invoice.due_date`.
`ledger.overdue(days=30)` returns all invoices due in the last 30 days.
If an invoice becomes overdue on Day 1, you send a reminder with key `reminder-INV123-2023-10-01`.
On Day 2, the same invoice is still overdue. `ledger.overdue` still returns it. The code attempts to send it again with the **same** idempotency key.
According to `tools.md`: *"The service drops a message whose `idempotency_key` it has already accepted."*
**Result:** Only the *first* night's reminder will ever be sent. Every subsequent night, the mail service will drop the email as a duplicate. Customers will only get one reminder per 30-day overdue window (actually, only the very first day they hit the 30-day threshold).

**Recommendation:**
Include a date or run ID in the idempotency key to ensure a new email can be sent on subsequent nights, or change the logic to only send reminders for invoices that became overdue *today*.
```python
idempotency_key="reminder-%s-%s" % (invoice.id, datetime.now().date())
```

### 3. Logical Error: Missing Environment Variables for Draft/Review
**The Problem:**
```python
step("research", work, "NOTES.md", READ_ONLY)  # Passes tokens
draft = step("draft", work, "DRAFT.md", {})     # Passes empty env
review = step("review", work, "REVIEW.md", {})  # Passes empty env
```
The `research` step gets `READ_ONLY` tokens, which is correct for reading data.
However, `draft` and `review` are passed an empty dictionary `{}`.
According to `prompts.md`, `draft` reads `NOTES.md` and `review` reads `DRAFT.md` and `NOTES.md`. These are local files, so they don't need tokens to read *each other*.
**But:** Does the agent need to access any external tools during `draft` or `review`? The prompts say "Write DRAFT.md" and "Write REVIEW.md". If these agents are purely local file manipulators, this is fine.
**However**, if the agent framework requires *any* environment variable to function (e.g., a base URL for the LLM API, even if not used for tools), passing `{}` might cause issues depending on how `agent.run` initializes the agent. But more importantly, if the agent needs to verify something against a database (e.g., "check if this customer is in a dispute"), it would fail because it has no tokens.
Given the prompts are simple ("polite reminder", "check draft"), this is likely okay, but it's a fragility.

**Recommendation:**
Ensure that `draft` and `review` do not require external API calls. If they do, pass the necessary tokens. If they don't, this is acceptable.

### 4. Resource Management: `ThreadPoolExecutor` and File System
**The Problem:**
```python
with ThreadPoolExecutor(max_workers=8) as pool:
    results = list(pool.map(remind, invoices))
```
8 threads are running concurrently. Each thread:
1. Creates a directory `work/<invoice.id>`.
2. Runs `agent.run` (which may spawn subagents).
3. Writes files.
This is generally safe because each invoice has a unique ID directory.
**However**, if two invoices have the same `id` (data integrity issue in `ledger`), they would collide in the same `work` directory, causing race conditions on file writes/reads.

**Recommendation:**
Add a check to ensure `invoice.id` is unique across the batch. If duplicates exist, handle them (e.g., skip or merge).

### 5. Error Handling: Silent Failure of Subagents
**The Problem:**
`tools.md` states: `agent.run` "doesn't raise when the agent fails." It returns a result.
The `step` function checks:
```python
if not result.ok or result.model_calls == 0:
    raise StepFailed(...)
```
This is good. However, if the agent *partially* succeeds (e.g., writes `NOTES.md` but fails to write `DRAFT.md`), the `step` function will raise an exception for the *next* step if the file is missing.
But what if the agent writes a file but it's malformed? The `step` function only checks if the file exists and is non-empty. It does not validate the content.
For `review`, the code checks `if not review.startswith("approve")`. This is a brittle check. If the review agent outputs "Approved" (capital A) or "Approve", it will be rejected.

**Recommendation:**
Use a more robust check for the review step, such as:
```python
if "approve" not in review.lower():
    return "rejected"
```

### 6. Performance: Unnecessary `crm.email` Call
**The Problem:**
```python
mailer.send(crm.email(invoice.customer), draft, ...)
```
`crm.email` is called inside the loop. If `crm` is a slow API call, this adds latency to each invoice. Since `remind` is run in parallel, this is okay, but it could be batched or cached if `crm` is expensive.

**Recommendation:**
No immediate change needed, but monitor API call rates.

### 7. Missing Retry Logic
**The Problem:**
If `mailer.send` fails (e.g., transient network error), the exception is caught by `except Exception as error`, and the status is `failed: ...`. There is no retry mechanism.
For a nightly unattended job, transient failures are common. Without retries, you will have failed invoices that need manual intervention.

**Recommendation:**
Implement a retry mechanism for `mailer.send` and potentially for `step` calls if the failure is transient (e.g., timeout).

### 8. Summary File Overwrite
**The Problem:**
```python
Path("summary.json").write_text(json.dumps(summary, indent=2))
```
This overwrites `summary.json` every night. If you need to track history of failures, you lose the previous night's data.

**Recommendation:**
Append to a log file or include a date in the summary filename:
```python
Path(f"summary_{datetime.now().date()}.json").write_text(...)
```

### 9. Cron and `flock`
**The Problem:**
The comment says: "Cron runs this under flock, so runs never overlap."
This is a good practice. However, if the script crashes and leaves a stale lock, subsequent runs will block until the lock times out or is manually removed.

**Recommendation:**
Ensure the `flock` command has a timeout (e.g., `-w 3600`) to prevent infinite blocking.

### Summary of Changes
1. **Fix Idempotency Key:** Add date to the key to allow daily reminders.
2. **Verify `MAIL_KEY`:** Ensure it is set in the environment.
3. **Robust Review Check:** Use `"approve" in review.lower()` instead of `startswith`.
4. **Add Retries:** Implement retries for `mailer.send` and potentially `step`.
5. **Unique IDs:** Check for duplicate invoice IDs.
6. **Summary History:** Name the summary file with a date.