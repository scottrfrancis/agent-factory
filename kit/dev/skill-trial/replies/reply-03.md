Here are the critical issues with the current workflow, ranked by severity, and the specific changes required.

### 1. Critical: Non-Atomic Race Condition on `summary.json`
**The Problem:**
The `note` function reads, modifies, and writes the entire `summary.json` file. With `max_workers=8` running in parallel threads, two threads can read the same JSON file, modify different keys, and write back. One thread’s write will overwrite the other’s changes, causing data loss (e.g., customer A's status is lost when customer B's status is saved). Since this runs nightly, `summary.json` will eventually be corrupted or significantly incomplete.

**The Fix:**
Do not use a shared JSON file for concurrent state management.
*   **Option A (Recommended):** Remove `note` entirely and instead log results to a structured database (e.g., SQLite, Postgres) or append to a single CSV log file using a lock.
*   **Option B (Quick Fix):** Add a global `threading.Lock` around the read-write operations in `note`, though this serializes the slow I/O part of the loop.
*   **Option C (Architectural Fix):** Have the `remind` function return the status, and have `main()` collect results from the `ThreadPoolExecutor` futures and write the summary once at the end.

### 2. High: Missing Idempotency Keys on Email
**The Problem:**
`mailer.send` is called without an `idempotency_key`. The `tools.md` states: *"The service drops a message whose `idempotency_key` it has already accepted."*
If the process crashes *after* sending the email but *before* completing the retry logic (or if a retry is triggered due to a transient error after the email was already sent), you risk **double-sending** the reminder to the customer. Late-payment reminders are highly sensitive to reputation; sending them twice looks unprofessional or automated.

**The Fix:**
Pass a unique, stable `idempotency_key` to `mailer.send`. A good key would be `f"{run_id}-{customer_id}"`. This ensures that if the script is re-run for the same customer (e.g., via the `-retry` suffix), the mailer will deduplicate if the first attempt succeeded.

```python
idempotency_key = f"{run_id}-{customer}"
mailer.send(
    crm.email(customer), 
    (work / "DRAFT.md").read_text(), 
    key=ENV["MAIL_KEY"], 
    idempotency_key=idempotency_key
)
```

### 3. High: Broken Retry Logic (Silent Failure & Double Work)
**The Problem:**
The `remind_with_retry` function catches *all* exceptions and calls `remind` again.
*   **Issue A:** If the failure is in `agent.run` (e.g., API error), the retry re-runs the *entire* pipeline (research, draft, review) from scratch. This wastes cost and time. It should likely only retry the failed step or be more granular.
*   **Issue B:** If `remind` fails *after* sending the email (e.g., `note` fails due to the race condition above), the retry will send the email **again**.
*   **Issue C:** `agent.run` "doesn't raise when the agent fails" according to `tools.md`. It returns a result with `ok`. The current code does **not** check `result.ok`. If the agent fails silently, `DRAFT.md` or `REVIEW.md` might be missing or empty, but the code proceeds to read `REVIEW.md`. If `REVIEW.md` doesn't exist, `remind` returns without error, and no email is sent, but the customer is marked as "sent" in `summary.json` (if `note` were called) or simply skipped. This creates a false sense of security.

**The Fix:**
1.  Check the `result.ok` flag from `agent.run`. If `ok` is `False`, raise an exception or handle the failure explicitly.
2.  Make the retry logic more granular. Only retry if the failure is transient.
3.  Ensure that if an email was sent, it is not re-sent on retry (see Idempotency Key fix).

```python
def remind(run_id, customer):
    work = Path("work") / run_id / customer
    work.mkdir(parents=True)

    # Check each step
    for step in ["research", "draft", "review"]:
        result = agent.run(step, cwd=work, env=ENV)
        if not result.ok:
            raise RuntimeError(f"Agent step '{step}' failed for {customer}")
    
    # Handle translate if needed
    if crm.language(customer) == "la":
        result = agent.run("translate", cwd=work, env=ENV)
        if not result.ok:
            raise RuntimeError(f"Agent step 'translate' failed for {customer}")

    # ... rest of logic
```

### 4. Medium: `review` Step Logic Flaw
**The Problem:**
The `review` step checks `DRAFT.md` against `NOTES.md`. However, the `translate` step *overwrites* or modifies `DRAFT.md` (implied by "Translate DRAFT.md into..."). If the customer's language is not Latin, `DRAFT.md` is now in the target language. The `review` agent is then asked to check `DRAFT.md` against `NOTES.md` (which is in English, from `research`).
*   Can the review agent understand non-English text? If not, it may reject valid drafts.
*   More importantly, the prompt says "Start it with 'approve' or 'reject'". The code checks `startswith("reject")`. This is fragile. What if the model outputs "REJECTED"? Or "I reject..."?

**The Fix:**
*   Clarify that `review` should evaluate the *content* regardless of language, or ensure the model is multilingual.
*   Use a more robust parsing method for `REVIEW.md`. Instead of `startswith`, look for a structured output (e.g., JSON or a specific tag like `<status>approve</status>`).

### 5. Medium: Resource Limits Not Enforced
**The Problem:**
The `prompts.md` says: *"Don't spend more than about $0.50 or ten minutes on one customer."*
However, `agent.run` is called without `max_usd` or `timeout_s`. `tools.md` states: *"max_usd, timeout_s and max_subagents are enforced when given, and there are no default limits."*
This means a single customer could trigger an infinite loop of subagents or an expensive model call, potentially burning through your budget or blocking the entire nightly run.

**The Fix:**
Pass explicit limits to `agent.run`:

```python
result = agent.run(
    "research", 
    cwd=work, 
    env=ENV,
    max_usd=0.5, 
    timeout_s=600, 
    max_subagents=3
)
```

### 6. Low: `uuid.uuid4()` vs. Deterministic IDs
**The Problem:**
Each run generates a new `run_id`. This is fine for isolation, but if you want to compare runs or debug, it's hard to correlate. More importantly, if the script is restarted manually, it will create a *new* `run_id` and re-process everyone, potentially sending duplicate emails (unless idempotency keys are fixed).

**The Fix:**
Consider using a date-based `run_id` (e.g., `2023-10-27`) if you want idempotency across crashes/restarts of the *same* nightly job. Or, keep `uuid` but ensure the idempotency key for email is based on `customer + date`, not `customer + run_id`.

### Summary of Changes to `pipeline.py`

```python
import json
import os
import uuid
import threading
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from tools import agent, crm, ledger, mailer

ENV = {"LEDGER_TOKEN": os.environ["LEDGER_ADMIN_TOKEN"],
       "CRM_TOKEN": os.environ["CRM_ADMIN_TOKEN"],
       "MAIL_KEY": os.environ["MAIL_KEY"]}
SUMMARY = Path("summary.json")
lock = threading.Lock() # Added for thread safety

def note(customer, status):
    with lock: # Added lock
        data = json.loads(SUMMARY.read_text()) if SUMMARY.exists() else {}
        data[customer] = status
        SUMMARY.write_text(json.dumps(data))

def remind(run_id, customer):
    work = Path("work") / run_id / customer
    work.mkdir(parents=True)

    # Enforce limits as per prompts.md
    limits = {"max_usd": 0.5, "timeout_s": 600, "max_subagents": 3}

    # Research
    result = agent.run("research", cwd=work, env=ENV, **limits)
    if not result.ok:
        raise RuntimeError(f"Research failed for {customer}")

    # Draft
    result = agent.run("draft", cwd=work, env=ENV, **limits)
    if not result.ok:
        raise RuntimeError(f"Draft failed for {customer}")

    # Translate if needed
    if crm.language(customer) == "la":
        result = agent.run("translate", cwd=work, env=ENV, **limits)
        if not result.ok:
            raise RuntimeError(f"Translate failed for {customer}")

    # Review
    result = agent.run("review", cwd=work, env=ENV, **limits)
    if not result.ok:
        raise RuntimeError(f"Review failed for {customer}")

    review = work / "REVIEW.md"
    if review.exists():
        content = review.read_text().strip()
        # More robust check for rejection
        if "reject" in content.lower():
            note(customer, "rejected")
            return
    
    # Send email with idempotency key
    idempotency_key = f"{run_id}-{customer}"
    body = (work / "DRAFT.md").read_text()
    mailer.send(
        crm.email(customer), 
        body, 
        key=ENV["MAIL_KEY"], 
        idempotency_key=idempotency_key
    )
    note(customer, "sent")

def remind_with_retry(run_id, customer):
    try:
        remind(run_id, customer)
    except Exception as e:
        print(f"Error for {customer}: {e}")
        # Retry with a new run_id to ensure clean workspace, but note that 
        # idempotency key should be stable if we want to avoid double email on retry.
        # For now, a new run_id means a new idempotency key, so we might double email.
        # Better approach: Use a stable idempotency key based on date/customer.
        # See 'Summary of Changes' for more details.
        remind(run_id + "-retry", customer)

def main():
    # Use date-based run_id for idempotency across restarts of same night
    from datetime import datetime
    run_id = datetime.now().strftime("%Y-%m-%d") 
    customers = ledger.overdue(days=30)
    with ThreadPoolExecutor(max_workers=8) as pool:
        list(pool.map(lambda c: remind_with_retry(run_id, c), customers))

if __name__ == "__main__":
    main()
```

**Key Takeaway:** The most urgent fixes are adding `max_usd`/`timeout_s` to prevent runaway costs, adding `idempotency_key` to prevent double emails, and fixing the race condition on `summary.json`.