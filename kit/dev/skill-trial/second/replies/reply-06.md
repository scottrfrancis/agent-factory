## Verdict

The workflow is largely sound. Three issues found: one prompt ambiguity that could corrupt code lists, one missing guard on a field length, and one policy gap where failed notices are never escalated.

### Steps: leave to the agent vs. declare in code

| Leave to the agent | Declare in code |
|---|---|
| Extracting product, hazard, advice, lots from the notice text | Verifying extracted codes match the 12-digit codes printed in the notice (code does this in `read_notice`) |
| Drafting the member email within the style constraints | Capping draft rounds at 3 and raising `Unfinished` on failure (code does this in `write_message`) |
| Judging whether the draft matches the notice and facts | Running a second, different-vendor model for the check (code does this via `agents.run`) |
| — | Blocking tills before any message or approval decision (code does this in `handle`) |
| — | Requiring officer approval when `len(buyers) > 500` (code does this in `handle`) |
| — | Sending one email per member with an idempotency key of `notice_id:member_id` (code does this in `send_one`) |
| — | Acknowledging the feed only after all sends succeed or on rejection (code does this in `handle`) |
| — | Pacing 40 concurrent notices and capping at 40 per run via `feeds.pending()` |

### Faults

**1. Prompt ambiguity: "every other 12-digit code" is open to interpretation.**
The `extract` prompt says `other_codes` should contain "every other 12-digit code in the notice, such as a replacement product." The notice may contain a 12-digit internal reference, a lot-number table entry, or a supplier ID. If the model includes such a code in `other_codes`, `listed = set(facts["upcs"]) | set(facts["other_codes"])` will contain it, while `printed = set(re.findall(r"\b\d{12}\b", text))` will also contain it, so the check passes. But the code is now in `listed` and not in `upcs`, which is harmless for this step. The real risk is the reverse: if the model *omits* a genuine recalled code from `upcs` because it misread it as "other," the check `listed != printed` still passes (the code is in `other_codes` and in `printed`), and the recall proceeds with an incomplete UPC list. Tills block the wrong set; pulls list the wrong set; members who bought the omitted UPC are never reached.
**Smallest fix:** Change the prompt for `other_codes` to "codes explicitly labelled as replacement or substitute products, not other codes from the notice." Alternatively, tighten the code check to: `if set(facts["upcs"]) != printed: raise Unfinished(...)`, making any code not in `upcs` a failure. The current `listed != printed` only verifies the union covers everything, not that `upcs` is correct.

**2. No length guard on `notice.text` before the `check` agent call.**
`agents.run` raises `AgentError` if `data` exceeds 600,000 characters. The `check` step receives `notice` (up to 40,000 chars), `facts` (small), and `message` (under 200 words ≈ 1,200 chars). Well under the limit today. But `feeds.pending()` documentation says text is "1,500 to 40,000 characters," and the check is called every draft round (up to 3 times per notice, up to 40 notices per run). If a future change to `feeds` or a new source produces longer notices, the `check` call will raise `AgentError`, which propagates through `write_message` → `handle` → `attempt` → paged to the officer. This is not data loss, but it is an unhandled path that the current code does not anticipate. Low risk today; worth a guard if `feeds` may grow.
**Smallest fix:** Add a check in `write_message` or `handle` before calling `agents.run("check", ...)`: if `len(text) + len(json.dumps(facts)) + len(json.dumps(message)) > 550_000`, raise `Unfinished("notice too long for check step")`.

**3. A notice that fails on every run is never escalated beyond a page.**
The `alerts.page` documentation says: "If the same notice is paged a second time, the officer deals with it by hand." But nothing in the code tracks how many times a notice has been paged. If a notice fails every run (e.g., a persistent `AgentError` from the model, or a code that never resolves), it is paged once per run indefinitely. The officer may look at the first page, see "codes are already blocked," and move on, only to see the same page again four hours later. There is no counter, no escalation after N pages, and no automatic fallback (e.g., release the block and put the notice on a manual queue after 3 failed runs).
**Smallest fix:** In `feeds`, add a `failed_count` to the notice record, incremented by `alerts.page` (or by `attempt` on non-`Unfinished` exceptions). After 3 consecutive failures, change the notice status to `manual` so `feeds.pending()` no longer returns it, and notify the officer once via a different channel (email or ticket) rather than a repeated page. Alternatively, the officer's runbook should specify: "If you see the same notice paged twice, block it in the feed by hand."

### Questions for the owner

1. Is it intentional that `other_codes` in the extract step is checked against `printed` codes but never used downstream? It appears to exist only to make `read_notice` stricter. If so, the current check (`listed != printed`) is weaker than `upcs == printed` and the prompt should clarify what `other_codes` is for.
2. The `alerts.page` procedure says the officer handles a notice by hand on the second page, but there is no code-side tracking of page count. Should the pipeline track and escalate, or is this purely an officer-side convention?
3. The `check` step receives the full notice text every round. With median notice length at 5,300 chars and longest at 31,800, the cost of 3 check calls per notice is 3 × (notice + facts + message). Is this acceptable, or should the check use only the `facts` dict rather than the raw notice, reducing both cost and the risk of the 600K-char limit?

### Sound

The idempotency key on `mailer.send`, the idempotent `tills.block` and `pulls.add`, the feed `ack` only after all sends, the separate-vendor model for the check step, the 40-worker cap matching the 40-notice cap, and the "block before message" ordering are all correct and were verified against the run history (no duplicate emails, no missing pull-list rows, no unblocked codes after failures).