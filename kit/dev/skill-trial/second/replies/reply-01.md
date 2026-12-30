Based on the code, configuration, and historical data provided, there is a critical logic error in `pipeline.py` that creates a **security vulnerability** and explains the anomalous performance metrics in the 7 Dec week.

### The Core Problem: Truncation of Input

In `handle(notice)`, the code executes:
```python
text = notice.text[:NOTICE_CHARS]
```
where `NOTICE_CHARS = 6000`.

According to `tools.md`:
1.  Notice text can be up to **40,000 characters**.
2.  "Tables of codes and lots are usually annexes at the end."
3.  `feeds` normalizes codes, and `pipeline.py` validates that `listed == printed`.

**The Failure Mode:**
If a recall notice is longer than 6,000 characters, the table containing the UPC codes and lot details (which are at the end) is **cut off** before being passed to the `extract` agent.
1.  The `extract` agent sees text without the UPCs.
2.  It returns `upcs: []` (or only partial codes if the table started before the cut).
3.  `read_notice` checks `if not facts["upcs"] ...: raise Unfinished`.
4.  **However**, if the truncation cuts *after* some codes but before others, or if the agent hallucinates/infers codes from partial data, `read_notice` might pass.
5.  **The Real Danger:** If `read_notice` passes with *incorrect* or *partial* UPCs (e.g., it missed the main recalled code because the table was cut), the pipeline proceeds.
    *   `tills.block(facts["upcs"], ...)` blocks **the wrong products** or only part of the recall.
    *   `members.buyers(facts["upcs"])` emails the **wrong members** (people who bought the un-recalled items, or misses the people who bought the recalled items).
    *   Since the text was truncated, the `check` agent (which only sees the `facts` from `extract` and the `message`) cannot verify the `facts` against the *original* notice. It only verifies internal consistency. It has no way to know the `extract` agent missed codes.

### Why the 7 Dec Week Was Bad

*   **412 Draft Rounds:** The `write_message` function loops until `check` returns `ok`. If the `facts` are incomplete or conflicting (due to truncation), the `draft` agent might produce a message that the `check` agent rejects repeatedly for inconsistencies, or the `draft` agent might keep changing its interpretation of the limited data, causing a runaway loop.
*   **9h 21min Longest Run:** This suggests a notification that got stuck in the `write_message` loop or failed repeatedly in a way that prevented quick exit, consuming all workers for hours.
*   **Pull-list rows missing:** If `facts["upcs"]` were empty or wrong, `pulls.write` would append incorrect rows, or the store would not get the correct pull list.

### Additional Issues

1.  **Race Condition in `pulls.write`:**
    *   `pulls.read(store)` and `pulls.write(store, rows)` are not atomic. The service "takes no locks."
    *   If two notices run in parallel (WORKERS=40) for the same store, they both read the same list, append their row, and write back. One row is lost. This explains the "Pull-list rows missing at store audit" column in the history.

2.  **Idempotency of Emails:**
    *   `send_one` does not use the `key` parameter in `mailer.send`.
    *   `tools.md` says: "A member gets one message per notice, never more."
    *   If a `Timeout` occurs (which is frequent: 12-41 times/week), the code retries. But if the first attempt *actually sent* the email (the timeout was just a network delay on the response), the retry will send a **duplicate email**.
    *   The history shows "Members reporting repeat emails" (2-15 per week). This is directly caused by the lack of idempotency key usage.

3.  **Approval Logic Gap:**
    *   The code asks for approval *after* blocking tills and writing pull lists, but *before* sending emails.
    *   If the officer **rejects** the notice (`decision == "rejected"`), the code returns `"officer"`.
    *   The `tills` and `pulls` actions have **already happened**.
    *   `tools.md` says: "When an unfinished notice is taken up again the officer may be asked again... The officer releases those blocks by hand."
    *   This is acceptable *if* the officer manually releases blocks. However, the history shows "Failed and paged" cases. If a notice fails *after* blocking but *before* approval, the officer must manually unblock. This is inefficient but safe.
    *   **Critical Gap:** If the notice is rejected, the code does *not* release the blocks. It relies on the officer. This is stated as acceptable in `tools.md` policy, but it adds burden. More importantly, if the *reason* for rejection is that the `facts` were wrong (due to truncation), the blocks are on the wrong products. The officer must detect this.

4.  **`feeds.ack` Timing:**
    *   `main()` calls `feeds.ack(notice.id)` for **all** pending notices *before* processing them.
    *   If the process crashes mid-run, the notices are marked "handled" but were not processed. They are **lost**.
    *   `tools.md` says: "If a run dies... it pages... A failed notice is left to the next run." This implies failed notices *should* be retried. But `ack` is permanent.
    *   **Correction:** Ack should happen only after successful completion, or the state must be managed differently. As it stands, a crash or timeout in the mailer (which raises `Unfinished` but is caught by `attempt`) will result in the notice being marked done (ack'd) but not fully sent, and **never retried**. Wait, `attempt` catches exceptions and returns "failed". `main` prints the result. The `ack` was already called. So **failed notices are permanently lost**.

### What to Change

1.  **Remove Truncation:**
    *   Delete `text = notice.text[:NOTICE_CHARS]`.
    *   Pass the full `notice.text` to `read_notice`.
    *   `agents.run` handles up to 600,000 chars, so 40,000 is safe.
    *   This fixes the security vulnerability and the "412 rounds" bug.

2.  **Fix Idempotency in Mailer:**
    *   In `send_one`, generate a unique key for each member-notice pair, e.g., `key=f"recall-{notice.id}-{member.id}"`.
    *   Pass this to `mailer.send(to, subject, body, key=key)`.
    *   This ensures that even if the first send times out but actually succeeds, the retry will not send a duplicate.

3.  **Fix Atomicity in Pull Lists:**
    *   The `pulls` module has no locks. You must ensure no two threads write to the same store simultaneously.
    *   **Option A (Best):** Change the scheduler/pipeline to serialize pull-list updates per store. Use a dictionary of locks: `store_locks = {}`. In `handle`, acquire a lock for each store before reading/writing pulls.
    *   **Option B:** Modify `pulls` service to accept append-only operations (if possible). Since you can't change the service, Option A is required.

4.  **Fix `feeds.ack` Logic:**
    *   Move `feeds.ack(notice.id)` to **inside** the `handle` function, only after all steps (tills, pulls, message, emails) are successfully completed.
    *   If `handle` raises an exception, the notice is not acked, and will be picked up in the next run.
    *   Be careful with `ThreadPoolExecutor`: The `attempt` wrapper catches exceptions. You need to ensure that if `handle` succeeds, you ack it. If it fails, you don't.
    *   *Implementation:*
        ```python
        def attempt(notice):
            try:
                result = handle(notice)
                if result == "done":
                    feeds.ack(notice.id)
                return result
            except Exception as err:
                alerts.page(notice.id, f"{type(err).__name__}: {err}")
                return "failed"
        ```
    *   *Note:* If `result == "officer"` (rejected), you should probably *not* ack it if the officer might re-approve later? No, `tools.md` says "rejected means the officer has taken the notice over." It's off the automated pipeline. So ack it. But if it *failed*, don't ack it.

5.  **Review `write_message` Loop:**
    *   Add a maximum retry limit (e.g., 10) to prevent infinite loops in case of persistent inconsistency between `draft` and `check`.
    *   Log the `problems` to help debug if it happens again.

6.  **Security:**
    *   The `extract` agent is given `tools=["tills"]`. This means it can call `tills.status` or `tills.block` *during* the extraction phase. This is dangerous. An agent should not have side-effect tools during a read/extraction phase.
    *   Change `tools=[]` for the `extract` step. It should only extract facts. Blocking is done later by the main pipeline.

### Summary of Changes

| Issue | Fix |
|---|---|
| **Truncated text** (Security/Correctness) | Remove `[:NOTICE_CHARS]`. Pass full text. |
| **Duplicate emails** (UX) | Use `key` in `mailer.send`. |
| **Lost pull rows** (Data Integrity) | Add per-store locking in pipeline. |
| **Lost notices on failure** (Reliability) | Ack only after success, not before. |
| **Agent side-effects** (Security) | Remove `tills` tools from `extract` agent. |
| **Infinite loop risk** (Availability) | Add max retries to `write_message`. |

Implementing these fixes will resolve the security hole, the duplicate emails, the missing pull list rows, and the loss of failed notices.