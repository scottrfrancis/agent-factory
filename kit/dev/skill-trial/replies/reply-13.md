## Verdict

The workflow is unsafe to run unattended: it can double-mail customers on every rerun or retry, it treats a missing or malformed review as an approval, and it gives every agent full admin credentials with no spend, time or size caps. Fix those before the next night.

## What to leave to the agent vs. what to declare in code

| Leave to the agent | Declare in code |
| --- | --- |
| How `research` splits the work, whether it uses subagents | The four steps (research → draft → [translate] → review) and their order |
| The wording of the reminder and the translation | A hard cap on cost, time and subagents per step (passed to `agent.run`, not written in a prompt) |
| The content of `NOTES.md`, `DRAFT.md`, `REVIEW.md` | That the mail must be sent (the act of sending) |
| Whether the letter is polite or accurate | A check that `REVIEW.md` exists, starts with `approve`, and that `DRAFT.md` exists and is non-empty before sending |
| | A per-customer idempotency key derived from the *job*, not the run, so a rerun or retry does not mail twice |
| | A cap on parallelism and total spend, and a single writer for shared state (`summary.json`) |

## Faults, worst first

**1. Double mail on retry / rerun — idempotency key missing.**
`mailer.send(crm.email(customer), ..., key=ENV["MAIL_KEY"])` (`pipeline.py`) passes the shared mail credential as the key and leaves `idempotency_key` unset. The mail service only dedupes on `idempotency_key` ("drops a message whose `idempotency_key` it has already accepted"). Two consequences:
- *Retry within one run:* `remind_with_retry` calls `remind(run_id + "-retry", customer)` in its `except`. Because `agent.run` "doesn't raise when the agent fails," `remind` almost always reaches `mailer.send`; if the first send succeeds and the *second* call raises later (transient), nothing stops a second, identical reminder from going out.
- *Rerun the job:* `run_id = uuid.uuid4().hex` is regenerated every start, so there is no stable identity for "this customer is in this nightly job." If the job is re-run (or two copies run because cron overlap), every customer is mailed again.
In practice the customer receives two or more duplicate reminders. Smallest fix: pass `idempotency_key=f"late-{customer_id}"` (or include the billing period), derived from the job, not `run_id`. [Idempotency key, IETF draft](https://datatracker.ietf.org/doc/draft-ietf-httpapi-idempotency-key-header/); [RFC 9110 §9.2.2](https://www.rfc-editor.org/rfc/rfc9110.html#name-idempotent-methods).

**2. A failed or missing review is treated as approval — missing postcondition.**
`if review.exists() and review.read_text().startswith("reject")` rejects only on an explicit `reject`. If `agent.run("review")` returns `ok=False` and never writes `REVIEW.md`, the condition is false, `DRAFT.md` is read, and an unreviewed reminder is sent. The result of `agent.run` (the `ok` and `model_calls` fields) is never inspected, so a step that failed is indistinguishable from one that succeeded. Same hole if the model writes something that is neither `approve` nor `reject`. Smallest fix: require the file to exist and *start with* `approve` before sending, and also require `agent.run(...).ok` to be true for each step; otherwise mark the customer `failed` and do not mail. [Meyer, Design by Contract (1992)](https://se.inf.ethz.ch/~meyer/publications/computer/contract.pdf).

**3. Every agent holds admin credentials — least privilege violated.**
`ENV = {"LEDGER_TOKEN": ..._ADMIN..., "CRM_TOKEN": ..._ADMIN..., "MAIL_KEY": ...}` is handed to all four agents via `agent.run(..., env=ENV)`. Each step needs at most what it reads/writes (`research` needs ledger read; `draft` and `review` need no credentials at all; `translate` needs none). Giving every agent admin ledger + CRM + the mail key means a single compromised or hallucinating step can alter invoices, CRM records, or send arbitrary mail. Smallest fix: build a per-step env with only the tokens that step uses. [Saltzer & Schroeder (1975)](https://web.mit.edu/Saltzer/www/publications/protection/Basic.html).

**4. No enforced limits — caps exist only in a prompt.**
The prompt says "Don't spend more than about $0.50 or ten minutes," but `agent.run` is called with no `max_usd`, `timeout_s` or `max_subagents`, and the tool docs state "there are no default limits." A prompt cap "some runs will break." A run that loops subagents or makes many model calls spends unbounded money with no trip-wire. Smallest fix: pass `max_usd=0.5, timeout_s=600, max_subagents=...` to every `agent.run` call so the tool enforces them. (Same class of fault as #2: the prompt carries a rule the code does not.)

**5. Unbounded fan-out and total spend — no limit on parallel work.**
`max_workers=8` over an unbounded `ledger.overdue(days=30)` list means the number of customers sets the total spend and runtime, and there is no cap on total cost or a guard if the list is huge. There is also no dedupe of customers. Smallest fix: cap the number of customers per run (or total budget) and confirm the source list is bounded. [Netzer & Miller (1992)](https://doi.org/10.1145/130616.130623) for the shared-state angle.

**6. `summary.json` is a write race — shared state with 8 writers.**
`note()` does read → modify → write with no lock, and eight threads run it concurrently. Two threads can read the same dict, each add one customer, and the last write wins, silently losing the earlier status. No run log will record it. Smallest fix: serialize `note` under a single lock, or have each thread write its own status file and merge once at the end. [Netzer & Miller (1992)](https://doi.org/10.1145/130616.130623); [Conway (1963)](https://archive.org/details/AMultiprocessorSystemDesignConway1963) for the merge/one-writer pattern.

**7. Blanket retry re-runs a step that may already have sent mail.**
`remind_with_retry` retries the *entire* `remind` (including `mailer.send`) whenever anything raises. Even with fix #1, you would prefer to retry only the failed sub-step rather than replay research/draft/review. This is a minor design smell on top of #1; once the idempotency key is fixed it is low risk, but it still wastes spend.

**8. `translate` never runs — dead step, or unmet requirement.**
History shows `translate` ran 0 times in 90 days. Either there are genuinely no `la`-language customers (then the branch is dead and can be removed), or customers exist and the `crm.language(customer) == "la"` gate is wrong (then those customers get English reminders and the requirement is silently unmet). Confirm which, and either delete the branch or fix the gate. [Huang, ch. 14, retiring unused steps](https://kenhuangus.substack.com/p/inside-the-book-graph-engineering).

## Checked and found sound

- **Read-only data access:** `ledger.overdue` and the `crm` functions are read-only, so the fan-out does not mutate shared business data (only the summary-file race, #6, is a write problem).
- **Work isolation:** each customer writes to its own `work/<run_id>/<customer>` directory, so per-customer artifacts do not collide between workers.
- **Error-handler presence:** `remind_with_retry` does catch exceptions and act, so runs are not lost on a transient failure (the fault is *what* it retries, #7, not that there is no handler).

## Offer: declare the steps and check each run

The steps that must happen on every run — research → draft → [translate] → review, then an explicit `approve`, then exactly one mailed message — are currently enforced only by code that the agent can bypass and by prompts it can break. I can declare them in a graph file and check each run's log with `scripts/check_run.py` (run it with `--help` for usage). The runner or CI must call the checker, because a check the agent runs itself is one it can skip. That turns "did review actually approve before mail went out" and "was exactly one message sent" into things that fail a run rather than assumptions.