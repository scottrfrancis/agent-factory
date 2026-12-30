There are three critical issues in this workflow, ranging from a major security vulnerability to a logic bug that wastes money.

### 1. Critical Security Vulnerability: Credential Leakage in `draft` and `review`
**The Problem:**
The `step()` function signature is `def step(name, work, writes, env)`.
In `remind()`, the call for `research` correctly passes `READ_ONLY` (which contains the tokens). However, the calls for `draft` and `review` pass an **empty dictionary** `{}`.

```python
draft = step("draft", work, "DRAFT.md", {})
review = step("review", work, "REVIEW.md", {})
```

According to `tools.md`: *"The agent gets the variables in `env` and **none of ours**."*

This means the `draft` and `review` agents **do not have the `LEDGER_TOKEN` or `CRM_TOKEN`**.
*   **If the agents are hard-coded to use these tokens:** They will fail.
*   **If the agents inherit environment variables from the parent process:** This is a **massive security flaw**. The `READ_ONLY` dict is explicitly defined to pass specific tokens, implying the parent process might have broader access (e.g., write tokens) that shouldn't be exposed. By passing `{}`, if the agent harness defaults to inheriting the full environment, you are exposing potentially sensitive keys to the LLM. More likely, the `draft`/`review` steps will fail because they lack the tokens needed to read the `NOTES.md` context if that context relies on authenticated API calls that the agent itself might re-initiate, or simply because the `step` function checks for file existence *after* the agent runs. If the agent needs the token to *verify* the note content via API, it fails.

**Worse yet:** The `agent.run` documentation says *"It doesn't raise when the agent fails."* It returns a result. The `step` function checks `result.ok`. If `draft` fails because it lacks a token, `result.ok` is False, `StepFailed` is raised, and the invoice is marked "failed". This is a functional bug (invoices won't get reminders) caused by missing credentials.

**Fix:**
Pass the `READ_ONLY` env to **all** steps that need to access external data or verify context. Even if `draft` only reads local files, consistency is safer. If the agents *only* read local files, they don't need tokens, but the current design suggests `agent.run` might be a generic wrapper that expects certain env vars to be present for its internal tools. The safest assumption is that **all** steps that interact with the "world" (even indirectly via NOTES.md content validation) should have the scoped read-only tokens.

```python
# Change in remind()
draft = step("draft", work, "DRAFT.md", READ_ONLY)  # Pass READ_ONLY
review = step("review", work, "REVIEW.md", READ_ONLY) # Pass READ_ONLY
```

### 2. Logic Bug: Idempotency Key Collision Across Run Dates
**The Problem:**
The idempotency key is defined as:
```python
idempotency_key="reminder-%s-%s" % (invoice.id, invoice.due_date)
```

This key **does not include the current date** (the date the reminder is sent).

*   **Scenario:** An invoice is 30 days overdue. The job runs on **May 1st**. It sends a reminder. The key is `reminder-123-2023-04-01`.
*   **Scenario:** The customer doesn't pay. The invoice is still overdue. The job runs on **May 2nd**. It attempts to send another reminder. The key is **still** `reminder-123-2023-04-01`.
*   **Result:** The mail service sees the same idempotency key it already accepted on May 1st. It **drops the message**.

**Consequence:** The customer only ever receives **one** reminder per invoice, even if the system runs nightly for 30+ days. The "late payment reminder" system effectively stops working after the first successful send for each invoice.

**Fix:**
Include the current date in the idempotency key to ensure each daily attempt is unique.

```python
from datetime import date

# Inside remind(), before mailer.send
today = date.today().isoformat() # e.g., "2023-10-27"
idempotency_key=f"reminder-{invoice.id}-{invoice.due_date}-{today}"

mailer.send(..., idempotency_key=idempotency_key)
```

### 3. Resource Waste & Potential Rate Limiting: 8 Concurrent Agents with No Token Scoping
**The Problem:**
*   `ThreadPoolExecutor(max_workers=8)` runs 8 `remind` calls in parallel.
*   Each `remind` call spawns 3 agents (`research`, `draft`, `review`).
*   Total concurrent agents: **24**.
*   The `agent.run` limit is `max_usd: 0.50`.
*   The `ledger.overdue` function can return many invoices.

While the `flock` prevents overlapping *cron jobs*, it doesn't prevent high internal concurrency. If there are 50 overdue invoices, you have 50 threads starting up. `max_workers=8` caps it at 8 *remind* flows, but each flow is sequential. This is acceptable.

**However**, the real issue is **cost control**.
The `agent.run` limit is `$0.50` per call. With 3 calls per invoice, the max cost per invoice is $1.50. If you have 100 overdue invoices, you could spend $150 in one night. There is **no global budget cap**. If a prompt is poorly written and enters a loop (despite the timeout), you burn money.

**Recommendation:**
Add a global budget check in `main()` or `remind()`. Track cumulative spend or simply limit the number of invoices processed per night if costs are a concern. Given the "unattended" nature, a global stop-condition is wise.

### Summary of Changes to `pipeline.py`

```python
import json
import os
from concurrent.futures import ThreadPoolExecutor
from datetime import date  # Added
from pathlib import Path

from tools import agent, crm, ledger, mailer

READ_ONLY = {"LEDGER_TOKEN": os.environ["LEDGER_READ_TOKEN"],
             "CRM_TOKEN": os.environ["CRM_READ_TOKEN"]}
LIMITS = {"max_usd": 0.50, "timeout_s": 600, "max_subagents": 2}

class StepFailed(Exception):
    pass

def step(name, work, writes, env):
    out = work / writes
    out.unlink(missing_ok=True)
    result = agent.run(name, cwd=work, env=env, **LIMITS)
    if not result.ok or result.model_calls == 0:
        raise StepFailed("%s did not finish" % name)
    if not out.exists() or not out.read_text().strip():
        raise StepFailed("%s left no %s" % (name, writes))
    return out.read_text()

def remind(invoice):
    work = Path("work") / invoice.id
    work.mkdir(parents=True, exist_ok=True)
    try:
        # FIX 1: Pass READ_ONLY to all steps that might need context or tools
        step("research", work, "NOTES.md", READ_ONLY)
        draft = step("draft", work, "DRAFT.md", READ_ONLY) 
        review = step("review", work, "REVIEW.md", READ_ONLY)
        
        if not review.startswith("approve"):
            return "rejected"
        
        # FIX 2: Unique idempotency key per day
        today_str = date.today().isoformat()
        idempotency_key = f"reminder-{invoice.id}-{invoice.due_date}-{today_str}"
        
        mailer.send(
            crm.email(invoice.customer), 
            draft, 
            key=os.environ["MAIL_KEY"],
            idempotency_key=idempotency_key
        )
        return "sent"
    except Exception as error:
        return "failed: %s" % error

def main():
    invoices = ledger.overdue(days=30)
    # Optional: Add a limit on invoices to prevent cost blowup
    # if len(invoices) > 50:
    #     print("Too many invoices, skipping batch")
    #     return
    
    with ThreadPoolExecutor(max_workers=8) as pool:
        results = list(pool.map(remind, invoices))
    summary = {i.id: status for i, status in zip(invoices, results)}
    Path("summary.json").write_text(json.dumps(summary, indent=2))

if __name__ == "__main__":
    main()
```

### Additional Note on `review.startswith("approve")`
The prompt says: *"Start it with 'approve' or 'reject'."*
If the LLM outputs `"Approved."` or `"Approve this."`, it will fail the check. It's safer to do:
```python
if "approve" not in review.lower().split("\n")[0]:
    return "rejected"
```
This ensures only the first line is checked and is case-insensitive.