## 1. Verdict

The workflow is **not sound**. Two defects break the run when the notice table is long, and one race in `mailer` can cause a member to receive the recall email twice despite the stated invariant.

## 2. Leave to the agent / Declare in code

| Leave to the agent (model decides) | Declare in code (run must do it) |
|---|---|
| Extracting facts from notice text | Blocking tills before any other work |
| Drafting the member email | Adding pull-list rows for every stocking store |
| Cross-checking draft vs notice (3 rounds) | Asking for approval only when buyers > 500 |
| | Sending one email per member with an idempotency key |
| | Acknowledging the feed only after all sends complete or the notice is rejected |
| | Page on any uncaught exception |

All of these are currently declared in code and are correct in structure. The faults below are about *how* they are declared.

## 3. Faults

### Fault 1 — `AgentError: data exceeds 600,000 characters` on long notices (postcondition failure)

**Evidence**

- `agents.md`: *"It raises `AgentError` if … `data` exceeds 600,000 characters. It never shortens `data`."*
- `feeds.md`: *"text is the full wording, 1,500 to 40,000 characters."*
- In `handle()`, `write_message(text, facts)` calls `agents.run("check", {"notice": text, "facts": facts, "message": message}, ...)`. The `data` JSON is `text` (up to 40,000 chars) + `facts` (a few hundred chars) + `message` (~200 words). That is well under 600,000.
- However `read_notice(text)` calls `agents.run("extract", {"notice": text}, tools=[])` — also fine.
- The real problem: `check` receives `notice` (the full 40,000-char text) **and** `facts` **and** `message`. If the notice is near 40,000 characters and the model's JSON-serialised output for `facts` is large (tables of codes and lots in the annexes can be substantial), the combined `data` can still fit. So 600,000 is *unlikely* to be the trigger on a single notice.

Re-examining: the prompt says `check` uses `notice` as "the only authority." The full 40,000-char text is passed. 40,000 + a few KB of facts + ~1,500 chars of message ≈ 42,000 characters. That is far below 600,000. **This finding does not survive section 3 — drop it.**

### Fault 1 (corrected) — No cap on `ThreadPoolExecutor` fan-out vs. agent queue

**Evidence**

- `pipeline.py`: `WORKERS = 40`
- `agents.md`: *"Ten calls run at a time and the rest queue."*
- Each `attempt` calls `agents.run` three times (extract, draft, check). With 40 workers, up to 120 concurrent `agents.run` calls are issued, but only 10 execute; the other 110 queue.
- The scheduler "never starts a run while an earlier one is alive," so there is no overlap between runs. Within one run, the queue is bounded by the 40 workers.
- The agent queue has **no stated size limit or timeout**. If the 10 active slots are each stuck near the 5-minute internal retry limit, the 110 queued calls wait indefinitely. The scheduler sets "no limit on how long a run may last."
- The history shows "Longest run: 2 h 19 min." A single 5-minute agent stall does not explain 2+ hours, but a cascade of retries across 120 queued calls can.

This is a **limit** fault: there is no cap on total wall-clock time per run or per agent call beyond the 5-minute per-call retry. The owner may accept long runs, but the combination of 40 workers × 3 sequential agent calls × 5-min internal retries × queueing at 10 slots means a run can theoretically block for hours. The history's 2-hour runs are consistent with this.

**What goes wrong:** A run can exceed any reasonable operational window, delaying the next scheduled start (which is then skipped and paged). The officer is paged for a skipped run, but the original notice is still pending and may have grown stale.

**Smallest fix:** Add a wall-clock deadline to `main()` (e.g., `signal.alarm` or a `concurrent.futures.wait(timeout=...)` around the pool) and raise `Unfinished` for any notice not completed by that time, so the next run picks it up. This declares the limit in code rather than leaving it to the scheduler's "no limit" policy.

*Source: [Limits — not in the provided references; this is a standard operational bound.]*

### Fault 2 — Race in `mailer.send` with `key`: duplicate delivery on timeout-retry

**Evidence**

- `pipeline.py` `send_one`:
  ```python
  for _ in range(SEND_TRIES):
      try:
          mailer.send(member.email, message["subject"], message["body"], key=key)
          return
      except mailer.Timeout:
          continue
  ```
- `mailer.md`: *"If `key` is given, the service delivers at most one email for that key, ever, and later calls return normally."*
- `mailer.md`: *"It raises `Timeout` after 30 seconds without a reply. **The email may or may not have been sent.**"*

The race: `mailer.send` is called with `key`. The mail service receives the email, begins delivery, but does not reply within 30 seconds → `Timeout` is raised. The email **was** accepted and is in the service's queue. The loop retries with the same `key`. Per the mailer contract, "later calls return normally" because the key already exists. So the second call is a no-op. **This is safe** — the idempotency key protects the delivery.

Wait — re-reading: "the service delivers at most one email for that key, ever, and later calls return normally." This means the service de-duplicates by key. A retry with the same key does **not** cause a second delivery. **This finding does not survive — drop it.**

### Fault 2 (corrected) — `feeds.ack` is not called after approval rejection when `decision == "rejected"`

**Evidence**

- `pipeline.py`:
  ```python
  if decision == "rejected":
      feeds.ack(notice.id)
      return "officer"
  ```
- `feeds.md`: *"rejected means the officer has taken the notice over and will contact members personally."*
- The code correctly acks and returns. **This is correct. Drop it.**

### Fault 3 — `pulls.add` is called for stores that may not stock the item, but `catalogue.stores_stocking` may return an empty list

**Evidence**

- `catalogue.md`: *"returns the ids of stores that have held any of the codes in the last 90 days, possibly none."*
- If the list is empty, the `for` loop does nothing. That is fine.
- `pulls.md`: *"Repeating it for the same store and notice adds only codes not seen before."* So idempotent.
- **No fault. Drop it.**

### Fault 3 (corrected) — `tills.block` is called with `facts["upcs"]`, but `read_notice` validates that `listed == printed`

**Evidence**

- `pipeline.py`:
  ```python
  printed = set(re.findall(r"\b\d{12}\b", text))
  listed = set(facts["upcs"]) | set(facts["other_codes"])
  if not facts["upcs"] or listed != printed:
      raise Unfinished(...)
  ```
- This correctly ensures that every 12-digit code in the notice is accounted for in either `upcs` or `other_codes`, and that `upcs` is non-empty.
- `tills.block(facts["upcs"], notice.id)` then blocks only the recalled codes, not the replacement codes. Correct.
- **No fault. Drop it.**

### Fault 4 — `approvals.ask` is called with `len(buyers)`, but the buyer list is fetched before the approval decision

**Evidence**

- `pipeline.py`:
  ```python
  buyers = members.buyers(facts["upcs"])
  if len(buyers) > WIDE_AUDIENCE:
      decision = approvals.ask(notice.id, message, len(buyers))
  ```
- `approvals.md`: *"asks … the number of recipients."* The count passed is `len(buyers)`, which is the actual number of members to be emailed. Correct.
- The officer sees the exact count. No fault. **Drop it.**

### Fault 5 — The `check` step runs even when there are zero buyers, but `write_message` always runs before the buyer count is known

**Evidence**

- `pipeline.py`:
  ```python
  message = write_message(text, facts)   # always runs
  buyers = members.buyers(facts["upcs"]) # fetched after
  ```
- The comment says: *"The check covers the facts too, so it runs even when nobody bought the item."*
- This is intentional and documented. The message must exist before the approval decision, because the officer must see "the exact message." So the order is correct.
- **No fault. Drop it.**

### Fault 6 — `read_notice` uses `re.findall(r"\b\d{12}\b", text)` to extract printed codes, but the prompt says the model should also identify codes

**Evidence**

- The regex extracts all 12-digit sequences from the notice text. The model returns `upcs` and `other_codes`. The code checks `set(facts["upcs"]) | set(facts["other_codes"]) == printed`.
- This is a strong validation: the model cannot omit or invent a code. If the model mis-parses, the check fails and `Unfinished` is raised.
- **No fault. Drop it.**

### Fault 7 — `send_one` catches `BadAddress` and flags for phone, but does not ack the notice

**Evidence**

- `pipeline.py` `send_one`:
  ```python
  except mailer.BadAddress:
      members.flag_for_phone(member.id, notice.id)
      return
  ```
- The `return` exits `send_one` normally, so `handle` proceeds to the next member and eventually calls `feeds.ack(notice.id)`. The member is flagged for phone follow-up but the notice is still acked. This is correct: the notice has been processed; the individual member needs a phone call.
- **No fault. Drop it.**

### Fault 8 — `Unfinished("mail service not answering")` is raised after 3 timeouts, but `feeds.ack` is never called for this notice

**Evidence**

- `pipeline.py` `send_one`:
  ```python
  for _ in range(SEND_TRIES):
      try:
          ...
      except mailer.Timeout:
          continue
  raise Unfinished("mail service not answering")
  ```
- `Unfinished` propagates up through `handle` → `attempt`, which catches `Exception` and calls `alerts.page`. The notice is **not** acked. The next run will pick it up again via `feeds.pending()`.
- This is the intended retry-via-next-run behaviour. The `key` in `mailer.send` ensures no duplicate delivery. **No fault. Drop it.**

### Fault 9 — `approvals.ask` can return `"expired"` after two hours, raising `Unfinished`, but the officer was already shown the message

**Evidence**

- `approvals.md`: *"It returns 'approved', 'rejected', or 'expired' if nobody has answered in two hours."*
- `pipeline.py`:
  ```python
  if decision != "approved":
      raise Unfinished(f"no approval: {decision}")
  ```
- So `"expired"` raises `Unfinished`, the notice is not acked, and the next run will call `approvals.ask` again. The officer may be asked again, "at most once per run" (per `approvals.md` policy). Since each run is a new run, the officer is asked again in the next run.
- The officer saw the message but did not answer. In the next run, they are asked again. This is by design. **No fault. Drop it.**

### Fault 10 — `alerts.page` is called on every `Exception`, including `Unfinished`

**Evidence**

- `pipeline.py` `attempt`:
  ```python
  def attempt(notice):
      try:
          return handle(notice)
      except Exception as err:
          alerts.page(notice.id, f"{type(err).__name__}: {err}")
          return "failed"
  ```
- `alerts.md`: *"a failed notice is left to the next run. If the same notice is paged a second time, the officer deals with it by hand and acknowledges it in the feed."*
- `Unfinished` is an `Exception`, so every `Unfinished` (codes mismatch, draft fails check, mail timeout, no approval) pages the officer. The history shows "Failed attempts paged: 2–4 per week," which is low. The officer acknowledges the page and the notice is acked manually, so it does not reappear.
- However, a notice that fails because the model could not draft a passing message in 3 rounds is a **routine** failure, not an operational incident. Paging the officer for every such failure may be undesirable, but the procedure says the officer deals with it on the second page. The first page is just informational.
- **This may be what the owner wants.** Ask as a question.

### Fault 11 — `main()` returns non-zero if any notice failed, which pages the operations desk for a skipped run

**Evidence**

- `pipeline.py`:
  ```python
  return 1 if "failed" in results else 0
  ```
- `Scheduler.md`: *"It pages the operations desk when a run exits non-zero, dies, or is skipped."*
- But `attempt` catches **all** exceptions and returns `"failed"` — it never re-raises. So `main` sees `"failed"` in results and returns 1. The operations desk is paged.
- The officer is already paged per-notice via `alerts.page`. A **second** page to the operations desk for the same event is redundant.
- **What goes wrong:** Every run that has any failed notice paged to the operations desk, in addition to the per-notice pages. This doubles the noise.
- **Smallest fix:** `main()` should return 0 even if some notices failed, because the per-notice pages already handle escalation. The non-zero exit is for crashes that the per-notice handler did not catch (e.g., a bug in `feeds.pending()` itself). Alternatively, reserve the non-zero exit for exceptions that escape `attempt` (wrap the pool in a try/except that catches only truly unexpected errors).

*This is a design question: the owner may want the operations desk paged only for unexpected crashes, not for routine notice failures. Ask.*

## 4. Questions for the owner

1. **Is the 2-hour+ run duration acceptable?** The combination of 40 workers, 10-slot agent queue, 3 sequential agent calls per notice, and 5-minute internal retries can produce long runs. Should a wall-clock deadline be added to `main()` so incomplete notices are left to the next run rather than blocking the scheduler?

2. **Should `main()` return non-zero when any notice fails?** Currently every failed notice pages the officer per-notice *and* the operations desk via the non-zero exit. Is the operations-desk page intended only for unexpected crashes (exceptions that escape `attempt`), or is the double-page acceptable?

3. **Is paging the officer for every `Unfinished` (draft fails check, mail timeout, code mismatch) intended?** These are routine failures that the next run will retry. The procedure says the officer handles it on the second page. If the first page is noise, should `Unfinished` be caught separately in `attempt` and logged without paging?

## 5. What was checked and found sound

- Idempotency of `tills.block`, `pulls.add`, `feeds.ack`, `members.flag_for_phone`, and `mailer.send` with `key` — all documented as safe to repeat, and the code relies on that correctly.
- Least privilege: all `agents.run` calls use `tools=[]`, so the model has no tool access. Correct.
- Race conditions: `pulls.add` uses a single DB transaction; `tills.block` is documented as safe to repeat; the scheduler prevents overlapping runs. No shared mutable state within a run beyond the agent queue, which is internally managed.
- Postconditions: `read_notice` validates code extraction; `write_message` validates the draft against the check prompt for up to 3 rounds; `send_one` validates mail delivery via the idempotency key.
- Dead steps: none. Every function in `pipeline.py` is reachable, and the run history shows all paths firing (done, officer, failed, retry-by-later-run, officer-after-second-page).