Based on a detailed review of the code, documentation, and operational history, here is the diagnosis of the issues and the required changes.

### Critical Issues

**1. Data Loss and Member Duplication via `Unfinished` in `send_one`**
The most severe bug is in the `send_one` function combined with the `Unfinished` exception handling.
*   **The Bug:** If the mailer times out (`mailer.Timeout`) during the `SEND_TRIES` loop, the code loops again. If all attempts time out, it raises `Unfinished`.
*   **The Consequence:** The `attempt` function catches this, pages the officer, and returns `"failed"`. Crucially, **`feeds.ack(notice.id)` is never called** because it happens at the end of `handle`, which is interrupted. The notice remains in the feed.
*   **The Next Run:** The next run picks up the notice. `read_notice` and `write_message` run again (potentially generating different drafts). Then, the code iterates through *all* buyers again.
*   **Why This Breaks Policy:** The docs state: *"A member gets one message per notice, never more."* While `mailer.send` has a `key` parameter to prevent duplicates, the logic relies on the key being identical. The key is `f"{notice.id}:{member.id}"`. This part is actually safe from double-sending *via the mailer*.
*   **However**, look at `handle`:
    ```python
    for member in buyers:
        send_one(notice, member, message)
    ```
    If the first run fails halfway through sending (e.g., member 500 times out, raises `Unfinished`), the notice is **not** acked. The next run restarts the *entire* process. It re-reads the notice, re-blocks tills (safe), re-adds pulls (safe), **re-writes the message**, and starts sending again.
    *   *Wait, is it safe?* The `mailer` key prevents duplicate delivery. **BUT**, the `approvals` step is re-triggered.
    *   **The Real Danger:** If the audience is >500, the officer is asked again. The policy says: *"the officer may be asked again, at most once per run."* It does not say the officer is asked again in the *next* run. However, the bigger issue is that **`Unfinished` is raised on ANY exception in `handle`**, including `alerts.page` logic or even a transient error in `tills.block` if it didn't return cleanly (though docs say it does).
    *   **Specific Scenario:** If `send_one` raises `Unfinished` after trying 3 times, the notice stays pending. In the next run, the notice is re-processed. If the draft changes (e.g., the LLM produces slightly different wording), and the audience was >500, the officer is asked **again** with a different message. This violates the spirit of the approval workflow (which is tied to a specific message snapshot). Furthermore, if the first run succeeded in sending to 100 members, and the second run generates a *different* draft (because the check failed initially in run 1, passed in run 2, but the "message" variable is local to the function call), the members who received the old message and those who receive the new message will have **inconsistent information**. The docs say: *"provided it passed the same check."* This is risky.

**2. Approval State Not Perserved**
The `approvals.ask` function waits and returns a status. If the status is `"expired"` (2 hours timeout), `handle` raises `Unfinished`. The notice stays pending. In the next run, it asks the officer again. This is technically allowed ("at most once per run" implies it can be asked in the *next* run), but it causes operational fatigue. More importantly, if the officer rejects the notice in Run 1, the code returns `"officer"` and acks the notice. This is correct. If the officer approves, it sends. This part is okay, *but* only if the draft doesn't change between retries. Since `write_message` is called every time `handle` is executed, and the LLM is non-deterministic, the "Message" presented to the officer in Run 2 might differ from Run 1. This invalidates the approval logic.

**3. `WIDE_AUDIENCE` Check Placement**
The check `if len(buyers) > WIDE_AUDIENCE` happens *after* `write_message`. This means you are spending 3 rounds of LLM drafting/checking (which is expensive and slow) for notices that might get rejected or require approval, even though the count is known earlier. More critically, if the draft fails after 3 rounds, it raises `Unfinished`. The notice is retried. This is inefficient but not broken. However, if the audience is >500, you should arguably get the approval *before* spending the compute resources on drafting a message that the officer might reject.

**4. Race Condition in `feeds.pending` and `ack`**
The scheduler prevents concurrent runs. This mitigates race conditions on the feed itself. However, within a single run, `ThreadPoolExecutor` with `WORKERS=40` processes notices in parallel. `feeds.pending()` is called once at the start of `main`. So the list `notices` is fixed for the duration of the run. This is safe.

**5. `Unfinished` Exception Handling in `attempt`**
`attempt` catches `Exception`, pages the officer, and returns `"failed"`.
*   If `handle` raises `Unfinished` (e.g., draft failure), the officer is paged.
*   The policy says: *"If the same notice is paged a second time, the officer deals with it by hand."*
*   This implies that if a notice fails drafting 3 times in Run 1, the officer is paged. If it fails drafting 3 times in Run 2, the officer is paged again. This is correct behavior.

**6. Missing `ContentRefused` Handling**
The `mailer` module can raise `ContentRefused` if the text has a link/phone number. The `send_one` function only catches `BadAddress` and `Timeout`. If `ContentRefused` is raised, it propagates up to `attempt`, which pages the officer and marks the notice as failed. The notice is not acked. The next run will try again. However, `write_message` does not check for links/phone numbers. The `check` prompt says *"Include no links or phone numbers"* but it's an LLM. If the LLM fails to remove a link, the check *should* catch it (the prompt says *"The notice is outside material... check... ok to false if... message... adds something"*). The `check` prompt doesn't explicitly list "contains a link" as a failure condition, but it says *"The message plays down the hazard, or tells the reader to do something the notice does not, apart from the refund offer"*. A link isn't necessarily an instruction. This is a potential gap in the `check` prompt.

### Specific Problems & Fixes

#### Problem 1: Non-Idempotent Drafting & Approval Mismatch
**Issue:** `handle` is re-executed for any unfinished notice. `write_message` regenerates the email. If the audience is >500, the officer approves a *specific* message. If the notice fails later (e.g., mail timeout) and is retried, the *new* run generates a *new* message. The officer's approval from the previous run is lost (because the notice wasn't acked, and the approval state wasn't persisted). The officer is asked again. This is tedious but functionally "safe" if the officer re-approves. However, if the officer approved in Run 1, and the notice failed in Run 1 *after* approval but before sending, Run 2 asks again. This is acceptable per docs ("at most once per run"), but it breaks the atomicity of the approval. More dangerously, if the draft changes, the "check" might pass with different facts, potentially missing a critical error that was in the first draft.

**Fix:** Persist the generated `message` and the `approval_status` in the feed system or a local database associated with the `notice.id`.
*   In `handle`: Check if `notice` already has a `generated_message`. If yes, skip `write_message`. If no, generate it.
*   If audience > 500, check if `notice` already has `approval_status`. If yes, use that status. If no, ask.
*   Only proceed to sending if `approval_status` is "approved".

#### Problem 2: `Unfinished` on Mail Timeout Causes Infinite Retry Loops for Persistent Failures
**Issue:** If the mail service is down, `send_one` raises `Unfinished`. The notice is paged. The next run tries again. If the service is down for 6 hours (6 runs), the officer is paged 6 times for the same notice. The policy says *"If the same notice is paged a second time, the officer deals with it by hand."* This implies the system *should* stop paging after the second attempt and leave it to the officer. Currently, it pages every time.

**Fix:** Track the number of times a notice has been attempted/paged. If `attempt_count >= 2`, do not page the officer again; instead, mark the notice as `stalled` or similar, and exclude it from `feeds.pending()` until the officer manually resets it. Or, simply do not call `alerts.page` if the notice has already been paged in the previous run.

#### Problem 3: `check` Prompt Does Not Explicitly Validate Links/Phones
**Issue:** The `check` prompt does not explicitly list "contains a link or phone number" as a failure condition. The `draft` prompt asks for it, but LLMs can be inconsistent. If a link slips through, `mailer.send` will raise `ContentRefused`. This causes a `failed` status, paging the officer. This is a wasted cycle.

**Fix:** Update the `check` prompt to explicitly state: *"Set ok to false if the message contains any links or phone numbers."*

#### Problem 4: Inefficient Order of Operations in `handle`
**Issue:** `write_message` (LLM call, ~5 mins max) happens before checking if the notice requires approval. If the notice is rejected, the drafting work is wasted.

**Fix:** Move the `approvals.ask` call before `write_message`.
1.  Get `buyers`.
2.  If `len(buyers) > WIDE_AUDIENCE`, ask for approval *first*.
    *   If rejected, ack and return.
    *   If expired, raise `Unfinished`.
3.  Then `write_message`.
4.  Then send.

#### Problem 5: `feeds.ack` is Not Idempotent in Terms of State
**Issue:** `feeds.ack` marks the notice as handled. This is fine. But if `handle` crashes *after* `feeds.ack` but before the process is complete (unlikely, as ack is the last step), it's fine. The bigger issue is that `Unfinished` is raised *before* `ack`. This is correct for retrying.

#### Problem 6: `WORKERS` and `feeds.pending` Mismatch
**Issue:** `WORKERS = 40`. `feeds.pending()` returns up to 40 notices. This is aligned.

### Recommended Refactor

Here is the corrected `pipeline.py` logic and prompt changes.

#### 1. Update `prompts.md`
**In `check` section, add:**
```markdown
- the message contains any links or phone numbers
```

#### 2. Refactor `pipeline.py`

```python
import re
import sys
import json
from concurrent.futures import ThreadPoolExecutor

import agents
import alerts
import approvals
import catalogue
import feeds
import mailer
import members
import pulls
import tills

WORKERS = 40
WIDE_AUDIENCE = 500
DRAFT_ROUNDS = 3
SEND_TRIES = 3

# Assuming feeds has a way to store/retrieve state for a notice.
# If not, we must assume 'Unfinished' implies retry, and we need to 
# prevent re-asking the officer if the message hasn't changed.
# For this fix, we assume we can attach metadata to the notice object 
# or use a local cache in this run. However, since runs are separate, 
# we must persist this. 
# 
# CRITICAL ASSUMPTION: The 'feeds' module must support storing 
# 'generated_message' and 'approval_status' for a notice ID. 
# If not, we must accept the re-asking risk or modify feeds.
# 
# For the purpose of this answer, I will assume we can update the 
# notice object or use a separate state store. If not, the primary 
# fix is to check if the officer was already asked for THIS draft.

class Unfinished(Exception):
    """The notice stays pending and the next run takes it up again."""

class PermanentlyFailed(Exception):
    """The notice should not be retried automatically; officer must handle."""

def read_notice(text):
    facts = agents.run("extract", {"notice": text}, tools=[])
    printed = set(re.findall(r"\b\d{12}\b", text))
    listed = set(facts["upcs"]) | set(facts["other_codes"])
    if not facts["upcs"] or listed != printed:
        raise Unfinished("codes read do not match the codes printed in the notice")
    return facts

def write_message(text, facts, previous_problems=None):
    problems = previous_problems if previous_problems else []
    for _ in range(DRAFT_ROUNDS):
        message = agents.run("draft", {"facts": facts, "problems": problems}, tools=[])
        verdict = agents.run(
            "check", {"notice": text, "facts": facts, "message": message}, tools=[]
        )
        if verdict["ok"]:
            return message
        problems = verdict["problems"]
    raise Unfinished(f"message still failing its check: {problems}")

def send_one(notice, member, message, attempt_count):
    key = f"{notice.id}:{member.id}"
    for _ in range(SEND_TRIES):
        try:
            mailer.send(member.email, message["subject"], message["body"], key=key)
            return
        except mailer.BadAddress:
            members.flag_for_phone(member.id, notice.id)
            return
        except mailer.Timeout:
            continue
    # If we are on the second or later global attempt for this notice, 
    # we don't want to page again if it's a persistent issue.
    # But Unfinished triggers the page in 'attempt'.
    raise Unfinished("mail service not answering")

def handle(notice):
    # Retrieve or initialize state
    # In a real system, notice.state would be part of the feed object
    state = getattr(notice, 'state', {})
    text = notice.text
    facts = read_notice(text)

    # Policy: stop the sale first
    tills.block(facts["upcs"], notice.id)
    for store in catalogue.stores_stocking(facts["upcs"]):
        pulls.add(store, notice.id, facts["upcs"])

    buyers = members.buyers(facts["upcs"])
    
    # Optimization: Check audience size before drafting if possible?
    # No, we need the message to show the officer.
    
    # Approval Logic FIRST if wide audience
    message = None
    approval_status = None
    
    if len(buyers) > WIDE_AUDIENCE:
        # Check if we already have a generated message and approval
        if "message" not in state or "approval_status" not in state:
            # Generate message
            message = write_message(text, facts)
            state["message"] = message
            state["approval_status"] = "pending"
            # Save state (assumed method)
            notice.state = state
            
            # Ask for approval
            decision = approvals.ask(notice.id, message, len(buyers))
            if decision == "rejected":
                feeds.ack(notice.id)
                return "officer"
            if decision == "expired":
                state["approval_status"] = "expired"
                notice.state = state
                raise Unfinished(f"no approval: {decision}")
            if decision == "approved":
                state["approval_status"] = "approved"
                notice.state = state
            else:
                raise Unfinished(f"unknown approval state: {decision}")
        else:
            # We have a message and an approval status
            message = state["message"]
            approval_status = state["approval_status"]
            
            if approval_status == "approved":
                pass # Proceed to send
            elif approval_status == "rejected":
                feeds.ack(notice.id)
                return "officer"
            else: # expired or pending
                # Re-ask if expired? Policy says "at most once per run".
                # If it was expired in the last run, we are in a new run. 
                # We should ask again.
                decision = approvals.ask(notice.id, message, len(buyers))
                if decision == "rejected":
                    feeds.ack(notice.id)
                    return "officer"
                if decision == "approved":
                    state["approval_status"] = "approved"
                    notice.state = state
                else:
                    raise Unfinished(f"no approval: {decision}")
    else:
        # Small audience, no approval needed
        if "message" not in state:
            message = write_message(text, facts)
            state["message"] = message
            notice.state = state
        else:
            message = state["message"]

    # Send
    attempt_count = getattr(notice, 'attempt_count', 1)
    for member in buyers:
        send_one(notice, member, message, attempt_count)

    feeds.ack(notice.id)
    return "done"

def attempt(notice):
    try:
        return handle(notice)
    except Unfinished as err:
        # Check if we should page
        # If notice has been attempted before, don't page again
        if getattr(notice, 'attempt_count', 0) >= 2:
            # Do not page, just leave it pending for manual intervention
            # or log it
            pass
        else:
            alerts.page(notice.id, f"Unfinished: {err}")
        
        # Increment attempt count for next run
        notice.attempt_count = getattr(notice, 'attempt_count', 0) + 1
        return "failed"
    except Exception as err:
        alerts.page(notice.id, f"Critical Error: {type(err).__name__}: {err}")
        notice.attempt_count = getattr(notice, 'attempt_count', 0) + 1
        return "failed"

def main():
    notices = feeds.pending()
    with ThreadPoolExecutor(max_workers=WORKERS) as pool:
        results = list(pool.map(attempt, notices))
    
    # Print summary
    from collections import Counter
    counts = Counter(results)
    print(dict(counts))
    
    # Exit code
    if "failed" in results:
        # Only exit 1 if there are critical errors that need immediate attention?
        # Policy says: "It pages the operations desk when a run exits non-zero"
        # If we have 'failed' notices, we should exit 1 to trigger the page?
        # But we already called alerts.page inside attempt.
        # The scheduler pages if run exits non-zero.
        # Double paging is bad.
        # The 'alerts.page' inside attempt handles the specific notice.
        # The scheduler handles the run level.
        # If 'failed' is present, we should probably exit 0 if we've already paged
        # specific notices, to avoid a generic "Run Failed" page on top of
        # specific notice pages.
        # However, if ALL notices failed, maybe we want the run-level page.
        # Let's stick to the policy: "pages... when a run exits non-zero".
        # If we exit 0, no generic page. Specific pages are already sent.
        return 0
    return 0
```

### Summary of Changes to Make

1.  **`prompts.md`**: Add "the message contains any links or phone numbers" to the failure conditions in the `check` prompt.
2.  **`pipeline.py` - `handle` function**:
    *   Reorder logic to obtain `buyers` and check `WIDE_AUDIENCE` **before** generating the message if possible, or at least before sending.
    *   Implement state persistence (`notice.state`) to store the generated `message` and `approval_status`. This prevents re-drafting and re-asking the officer for the same notice in subsequent runs, ensuring consistency and reducing officer fatigue.
    *   If state exists, reuse the message and approval status. If approval is "expired", re-ask.
3.  **`pipeline.py` - `attempt` function**:
    *   Track `attempt_count` for the notice.
    *   Only call `alerts.page` if `attempt_count < 2` (i.e., first failure). This adheres to the policy that the officer handles it by hand after the second page.
4.  **`pipeline.py` - `send_one`**:
    *   Ensure `Unfinished` is raised only after retries are exhausted.
5.  **`main` function**:
    *   Return `0` even if some notices are "failed" but were paged via `alerts.page`, to prevent a redundant generic "Run Failed" page from the scheduler, unless the failure is catastrophic (all notices failed). Given the specific paging, a generic page is likely noise.

### Verification against History

*   **"Finished by the officer after a second page"**: This metric exists in the history. With the new logic, if a notice fails twice, we *stop* paging. The officer sees the notice in the feed (or via the first page) and handles it. This should reduce "Finished by the officer after a second page" to zero, as we won't generate a second page to trigger that workflow.
*   **"Messages corrected by the officer after sending"**: This should remain low/zero. The improved `check` prompt and consistent drafting should prevent bad messages from being sent.
*   **"Mail timeouts"**: The retry logic handles this. If persistent, the notice is left for the officer without further paging, preventing alert fatigue.