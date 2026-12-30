Based on the code and documentation provided, here is a breakdown of the issues and the necessary fixes.

### Critical Issues

**1. Race Condition in `summary.json` (Data Loss & Corruption)**
*   **Problem:** The `note` function reads the entire file, modifies it, and writes it back. This runs inside `remind`, which is executed concurrently by 8 threads (`ThreadPoolExecutor`).
*   **Consequence:** If two threads finish simultaneously, Thread A reads `{}`, Thread B reads `{}`. Thread A writes `{"cust_A": "sent"}`. Thread B writes `{"cust_B": "sent"}`, overwriting Thread A's data. You lose track of half your customers. Alternatively, concurrent writes can corrupt the JSON file.
*   **Fix:** Use a lock for the `note` function, or better, append to a log/queue instead of rewriting a shared JSON file, or use atomic writes with file locking.

**2. No Idempotency in `mailer.send` (Duplicate Emails)**
*   **Problem:** The retry logic in `remind_with_retry` calls `remind` again on *any* exception. However, `mailer.send` is called at the end of `remind`.
*   **Consequence:** If the email sends successfully, but the subsequent `note(customer, "sent")` call fails (e.g., due to the race condition above, or a disk error), an exception is raised. The retry logic catches this, calls `remind` again, and sends the email **again**. The `tools.md` states that the mailer only deduplicates if an `idempotency_key` is provided. You are not providing one.
*   **Fix:** Generate a unique `idempotency_key` (e.g., `{run_id}_{customer_id}`) and pass it to `mailer.send`. Ensure the mailer service honors this to prevent duplicates if the same key is submitted twice.

**3. Unenforced Resource Limits in `agent.run` (Cost & Time Blowout)**
*   **Problem:** The prompt for `research` says *"Don't spend more than about $0.50 or ten minutes."* However, the code `agent.run("research", ...)` does **not** pass `max_usd` or `timeout_s`.
*   **Documentation Check:** `tools.md` explicitly states: *"max_usd, timeout_s and max_subagents are enforced when given, and there are no default limits."*
*   **Consequence:** The agent has no hard limit. A runaway model loop could cost $50 per customer or hang indefinitely, blocking the nightly job. The "about $0.50" in the prompt is just a suggestion to the LLM, not a technical constraint.
*   **Fix:** Pass explicit limits in `agent.run`:
    ```python
    agent.run("research", cwd=work, env=ENV, max_usd=0.50, timeout_s=600)
    ```

**4. Silent Failure Handling in `agent.run`**
*   **Problem:** `tools.md` says `agent.run` *"doesn't raise when the agent fails."* It returns a result with `ok`.
*   **Consequence:** In `remind`, the code assumes the agents worked. If `research` fails (`ok=False`), `NOTES.md` might be empty or missing. The `draft` agent will then hallucinate or fail. The `review` agent might reject it, but you won't know *why* the pipeline broke early. Worse, if `draft` fails but `review` succeeds (unlikely but possible with bad prompts), you might send a garbage draft.
*   **Fix:** Check the `ok` status of each `agent.run` call. If `ok` is `False`, raise an exception or handle the failure explicitly (e.g., mark as "error" and skip mailing).

**5. Incorrect Language Logic**
*   **Problem:** `if crm.language(customer) == "la":`
*   **Consequence:** This only translates for Latin. If a customer speaks English, French, or Spanish, no translation step runs. The `translate` prompt says *"Translate DRAFT.md into the customer's language."* If the draft is already in the customer's language, you don't need to translate. But if the default draft is in English and the customer speaks French, you **must** translate. The current logic only translates for `la`, implying all other languages are skipped. This is likely a bug unless your system only handles English and Latin.
*   **Fix:** The condition should be: `if crm.language(customer) != default_language` (e.g., `"en"`).

### Other Issues

**6. `translate` Step is Effectively Dead Code**
*   **Observation:** The history shows `translate` ran **0** times in 90 days.
*   **Reason:** Either no customer has language `"la"`, or the `crm.language` function is returning something else (or the bug in #5 means it's never triggered for the languages you actually have). If you have non-English customers, this is a major operational gap.

**7. Review Step is Too Strict/Brittle**
*   **Problem:** `review.read_text().startswith("reject")`.
*   **Consequence:** If the review agent outputs `"Reject: Tone too harsh"` or `"Rejection: ..."` or `" I reject this"`, the code fails to detect the rejection. It will then send the email.
*   **Fix:** Use a more robust check, e.g., `if "reject" in review_content.lower():`.

**8. Retry Logic is Too Broad**
*   **Problem:** `except Exception: remind(...)`.
*   **Consequence:** If the failure is due to a **permanent** error (e.g., invalid email address, customer not found in CRM, disk full), the retry will also fail. This wastes resources and may spam the log.
*   **Fix:** Catch specific exceptions (e.g., network errors) and retry only those. For permanent errors, mark as "failed" and stop.

### Summary of Changes to Make

1.  **Add Idempotency:** Generate a key for each customer-run and pass it to `mailer.send`.
2.  **Add Agent Limits:** Pass `max_usd=0.50` and `timeout_s=600` (or similar) to `agent.run` calls.
3.  **Check Agent Success:** Verify `result.ok` for each agent step. Raise an exception if `ok` is `False`.
4.  **Fix Language Check:** Change the condition to `if crm.language(customer) != "en":` (or whatever your default is).
5.  **Fix Review Check:** Use `"reject" in content.lower()` instead of `startswith("reject")`.
6.  **Fix Concurrent Write:** Protect the `summary.json` write with a lock, or use a database/file-per-customer approach.
7.  **Improve Retry Logic:** Distinguish between transient and permanent errors.

### Revised Code Snippet

```python
import threading

summary_lock = threading.Lock()

def note(customer, status):
    with summary_lock:
        data = json.loads(SUMMARY.read_text()) if SUMMARY.exists() else {}
        data[customer] = status
        # Use atomic write pattern (write to temp, then rename) for extra safety
        tmp = SUMMARY.with_suffix(".tmp")
        tmp.write_text(json.dumps(data))
        tmp.replace(SUMMARY)

def remind(run_id, customer):
    work = Path("work") / run_id / customer
    work.mkdir(parents=True)
    
    # Use idempotency key to prevent duplicate emails on retry
    idempotency_key = f"{run_id}-{customer}"
    
    # 1. Research with limits and error checking
    result = agent.run("research", cwd=work, env=ENV, max_usd=0.50, timeout_s=600)
    if not result.ok:
        raise Exception(f"Research failed for {customer}: {result}")

    # 2. Draft
    result = agent.run("draft", cwd=work, env=ENV, max_usd=0.20, timeout_s=120)
    if not result.ok:
        raise Exception(f"Draft failed for {customer}: {result}")

    # 3. Translate only if needed (assumes default is English)
    customer_lang = crm.language(customer)
    if customer_lang != "en":
        result = agent.run("translate", cwd=work, env=ENV, max_usd=0.20, timeout_s=120)
        if not result.ok:
            raise Exception(f"Translate failed for {customer}: {result}")

    # 4. Review
    result = agent.run("review", cwd=work, env=ENV, max_usd=0.10, timeout_s=60)
    if not result.ok:
        raise Exception(f"Review failed for {customer}: {result}")

    review_file = work / "REVIEW.md"
    if review_file.exists():
        review_text = review_file.read_text().lower()
        if "reject" in review_text:
            note(customer, "rejected")
            return
    else:
        raise Exception(f"Review file missing for {customer}")

    # 5. Send email with idempotency key
    draft_file = work / "DRAFT.md"
    if not draft_file.exists():
        raise Exception(f"Draft file missing for {customer}")
    
    mailer.send(
        to=crm.email(customer),
        body=draft_file.read_text(),
        key=ENV["MAIL_KEY"],
        idempotency_key=idempotency_key
    )
    
    note(customer, "sent")
```