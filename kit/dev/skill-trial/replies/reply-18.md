Based on the code and documentation provided, there are several critical failures in this workflow ranging from **silent data loss** to **catastrophic email duplicates**.

Here is the breakdown of what is wrong and what you need to change.

### 1. Critical: Silent Failure of the "Research" Step
**The Problem:**
In `remind()`, you call `agent.run("research", ...)` but you do **not** check the return value (`result.ok`). The documentation for `tools.md` explicitly states: *"It doesn't raise when the agent fails."*
If the research agent fails (e.g., API timeout, rate limit, bad output), `remind()` continues immediately to `draft`. The `draft` agent then tries to read `NOTES.md`. If `NOTES.md` is missing or empty, the draft agent will likely hallucinate or fail. If it hallucinates a polite but factually wrong email, it gets sent to a real customer with wrong data.

**The Fix:**
Capture the result and raise an exception if it fails.
```python
result = agent.run("research", cwd=work, env=ENV)
if not result.ok:
    raise RuntimeError(f"Research failed for {customer}: {result}")
```
You should do this for `draft` and `review` as well. If any step fails, let the exception bubble up so `remind_with_retry` can handle it.

### 2. Critical: Idempotency Failure in Retry Logic
**The Problem:**
`mailer.send(...)` supports an `idempotency_key` to prevent duplicate emails if a request is retried. However, you never pass one.
The function `remind_with_retry` calls `remind` again if an exception occurs.
Scenario:
1. `remind` runs.
2. `agent.run` steps succeed.
3. `mailer.send` sends the email successfully.
4. **Then** `note(customer, "sent")` fails (e.g., disk full, permission error) or the process crashes.
5. The exception propagates to `remind_with_retry`.
6. `remind` runs again with a new `run_id` (`run_id + "-retry"`).
7. All agents re-run (expensive waste of money).
8. `mailer.send` is called again. Since no `idempotency_key` was provided, the mail service sends a **duplicate email** to the customer.

**The Fix:**
Generate a stable idempotency key (e.g., based on `customer` + `invoice_id` or just `customer` if one email per run is expected) and pass it to `mailer.send`.
```python
# Generate a stable key, e.g., f"{customer}-{ledger.invoice_id}" or just f"{customer}-{run_date}"
idempotency_key = f"reminder_{customer}_{run_id_base}" 
mailer.send(
    crm.email(customer), 
    (work / "DRAFT.md").read_text(), 
    key=ENV["MAIL_KEY"], 
    idempotency_key=idempotency_key
)
```
*Note: If you use the base `run_id` for the idempotency key, you ensure that even if you retry the *entire* process, you don't send duplicates for the same nightly run. If you use a new key for the retry, you might still get duplicates if the first attempt succeeded but wasn't recorded.*

### 3. High: Race Condition in `summary.json`
**The Problem:**
You use `ThreadPoolExecutor` with 8 workers. Inside `remind()`, you call `note(customer, status)`.
The `note` function does:
```python
data = json.loads(SUMMARY.read_text()) if SUMMARY.exists() else {}
data[customer] = status
SUMMARY.write_text(json.dumps(data))
```
This is a classic **read-modify-write race condition**.
- Worker A reads `summary.json` (empty).
- Worker B reads `summary.json` (empty).
- Worker A writes `{"custA": "sent"}`.
- Worker B writes `{"custB": "sent"}`.
- **Result:** `custA` is lost from the summary.
Over 90 days, this means your `summary.json` is likely incomplete or corrupted, meaning you have no reliable record of who was successfully reminded.

**The Fix:**
Use a lock or a database. Since this is a simple script, use a `threading.Lock`.
```python
import threading
SUMMARY_LOCK = threading.Lock()

def note(customer, status):
    with SUMMARY_LOCK:
        data = json.loads(SUMMARY.read_text()) if SUMMARY.exists() else {}
        data[customer] = status
        SUMMARY.write_text(json.dumps(data))
```
*Better Fix:* Store status in a proper database (SQLite) or append to a log file, as JSON is poor for concurrent writes even with locks (atomicity issues).

### 4. Medium: Wasted Cost on Retries
**The Problem:**
`remind_with_retry` re-runs the **entire** pipeline (research, draft, review, translate) if any step fails.
If `review` rejects the email, no exception is raised, so no retry happens (correct).
But if `review` **crashes** (e.g., timeout), the whole thing re-runs. You pay for `research` and `draft` again, even though `NOTES.md` and `DRAFT.md` might still be valid from the first attempt.

**The Fix:**
Make the pipeline **idempotent per step**. Before running an agent, check if its output file already exists and is valid.
```python
def run_step(agent_name, work_dir, env, output_file):
    if output_file.exists() and output_file.stat().st_size > 0:
        return  # Skip if already done
    result = agent.run(agent_name, cwd=work_dir, env=env)
    if not result.ok:
        raise Exception(f"{agent_name} failed")
```

### 5. Minor: Translation Logic Bug
**The Problem:**
```python
if crm.language(customer) == "la":
    agent.run("translate", cwd=work, env=ENV)
```
"la" is the ISO code for **Latin**, not a spoken language. The prompt says "Translate DRAFT.md into the customer's language."
- If the customer's language is actually "en", "es", "fr", etc., the condition `== "la"` will never be true (unless "la" is a typo in your CRM for "Latin American Spanish" or similar).
- More critically, if the language **is** something other than "la", you skip translation entirely. This means English drafts are sent to non-English speakers.
- If the language **is** "la", you run translation. But the `translate` prompt says "Translate DRAFT.md into the customer's language." It doesn't say "into Latin." This suggests the prompt is generic, but the trigger is specific and likely wrong.

**The Fix:**
Clarify the logic. If the language is not English, you should probably always translate.
```python
lang = crm.language(customer)
if lang != "en":  # Assuming English is the default
    agent.run("translate", cwd=work, env=ENV)
```
And ensure the `translate` prompt includes the target language:
`"Translate DRAFT.md into {customer_language}."`

### 6. Minor: No Timeout/Cost Limit on Agent Calls
**The Problem:**
The `agent.run` call in `pipeline.py` passes `env=ENV` but **no** `max_usd`, `timeout_s`, or `max_subagents`. The documentation says: *"there are no default limits."*
The prompt says: *"Don't spend more than about $0.50 or ten minutes on one customer."*
But this is just a text instruction to the LLM. The LLM can ignore it. One runaway agent could spend $100 and run for an hour, blocking a thread in your `ThreadPoolExecutor`.

**The Fix:**
Pass explicit limits to `agent.run`:
```python
agent.run("research", cwd=work, env=ENV, max_usd=0.50, timeout_s=600)
```

### Summary of Changes Needed

1.  **Check `agent.run` results** and raise exceptions if `ok` is False.
2.  **Add `idempotency_key`** to `mailer.send` to prevent duplicate emails on retry.
3.  **Add a `threading.Lock`** around `summary.json` writes, or switch to a DB.
4.  **Add cost/timeout limits** to `agent.run` calls (`max_usd`, `timeout_s`).
5.  **Fix the translation logic** to trigger for any non-English language, not just "la".
6.  **Optimize retries** to skip steps if their output files already exist and are valid.