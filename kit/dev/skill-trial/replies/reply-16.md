1. Verdict: The workflow is unsafe to run unattended: it will send duplicate reminders on failures (no idempotency), has no limits or post-condition checks (agents may fail silently or run unbounded), races on a shared file, and ships unnecessary admin credentials to every agent step. Fix the idempotency and missing checks before the next run; several faults are below.

2. What to leave to the agent vs declare in code

| Leave to the agent | Declare in code |
| --- | --- |
| How to research, draft, translate, review; whether to use subagents; backtracking; content quality | The idempotency key for mail, and that a retry must not re-send |
| | Caps on USD, time, subagents, and parallelism per run and per customer |
| | The post-condition that the agent's files (NOTES.md, DRAFT.md, REVIEW.md) exist and REVIEW.md decides approve/reject |
| | The approval gate that blocks `mailer.send` unless review says "approve" |
| | Which credentials each step needs (the agent should not hold ledger/CRM admin tokens) |
| | The file a run must leave (summary.json) and its safe, atomic write |

3. Faults, worst first

1. **Missing idempotency (the duplicate-payment class of bug; for mail, duplicate send).**
   - Evidence: `mailer.send(crm.email(customer), (work / "DRAFT.md").read_text(), key=ENV["MAIL_KEY"])` — `idempotency_key` is never passed, so the service never deduplicates (`tools.md`). And `remind_with_retry` runs `remind(run_id + "-retry", customer)` after any exception.
   - What goes wrong: If the first `remind` sends the email and then fails later (e.g. `note()` raises, or `review.exists()` race), the retry re-sends the same reminder. If a full cron job is re-run (the script has no guard), the same overdue set is mailed again. There is no key tying a message to the job/customer, and `run_id` changes on every rerun (`main` builds a fresh `uuid4`), so even a per-run key would not protect a rerun.
   - Smallest fix: build the idempotency key from a stable business key (customer + invoice due date or customer + job date), not `run_id`/`uuid`, and pass it: `mailer.send(..., idempotency_key=f"{customer}:{due_date}")`. The service already drops a message whose key it has accepted, so a rerun or retry becomes a no-op. Sources: [Idempotency](https://www.rfc-editor.org/rfc/rfc9110.html#name-idempotent-methods); [Idempotency key](https://datatracker.ietf.org/doc/draft-ietf-httpapi-idempotency-key-header/).

2. **Dead step / broken condition (the `translate` step never fires).**
   - Evidence: `if crm.language(customer) == "la":` and history shows `translate | 0` across 4,112 runs.
   - What goes wrong: The condition is wrong (probably should compare to `"fr"` for French, or use the CRM's actual language code), so non-English customers are never translated and are instead emailed the English draft. This is a silent, systematic correctness failure the run history masks.
   - Smallest fix: correct the comparison to the real language code(s) the CRM returns (e.g. `in {"fr"}` or match the CRM's code), and add a unit test or a log line so a 0-count step is noticed. Source: [Testing an agent's route, and retiring unused steps](https://kenhuangus.substack.com/p/inside-the-book-graph-engineering).

3. **Missing postconditions (silent agent failure passes as success).**
   - Evidence: `agent.run` "returns a result with `ok` and `model_calls`. It doesn't raise when the agent fails" (`tools.md`), yet `remind` ignores the return value entirely. The only check is `if review.exists() and review.read_text().startswith("reject")`; everything else proceeds to `mailer.send`.
   - What goes wrong: If `research` or `draft` fails, `NOTES.md`/`DRAFT.md` may be missing or empty. `work/"DRAFT.md".read_text()` then either raises (caught by the retry, which re-runs the whole pipeline and can still send) or sends an empty/garbage email. A failed agent step is indistinguishable from success.
   - Smallest fix: capture the result and assert the precondition for the next step: `r = agent.run(...); if not r.ok: raise` (or mark the customer failed and do not mail), and before sending check `DRAFT.md` exists and is non-empty. Source: [Postcondition](https://se.inf.ethz.ch/~meyer/publications/computer/contract.pdf).

4. **Missing limits (caps exist only in the prompt).**
   - Evidence: `agent.run` "have no default limits" and `**limits` are not passed anywhere; the cap "about $0.50 or ten minutes" lives only in `prompts.md`.
   - What goes wrong: A run-away agent has no hard budget, timeout, or subagent cap, so one customer can burn unbounded spend or hang; 8 workers × 4,112 customers amplifies it. A cap written in a prompt is a cap some runs will break.
   - Smallest fix: pass `max_usd`, `timeout_s`, and `max_subagents` to each `agent.run(...)`, and cap `max_workers` (8 is already high for I/O-bound mail; also consider a per-run total budget). 

5. **Least privilege (admin credentials handed to every agent step).**
   - Evidence: `ENV` includes `LEDGER_ADMIN_TOKEN` and `CRM_ADMIN_TOKEN` and is passed unchanged to `research`, `draft`, `translate`, and `review`.
   - What goes wrong: The research agent (which "may use subagents") holds admin tokens for the ledger and CRM it never needs for reading invoices/contact history, and so does the draft/review agent. A compromised or prompt-injected agent can act with admin rights.
   - Smallest fix: give each step a scoped token for only what it reads (e.g. a read-only `CRM_READ_TOKEN` for research/review, none for draft/translate), and keep admin tokens out of the agent environment. Source: [Least privilege](https://web.mit.edu/Saltzer/www/publications/protection/Basic.html).

6. **Race condition on a shared file (`summary.json`).**
   - Evidence: `note()` does read → mutate → `SUMMARY.write_text(...)` with no lock, and is called from up to 8 threads (`ThreadPoolExecutor(max_workers=8)`).
   - What goes wrong: Two workers can both read the same JSON, both write, and the later write clobbers the earlier one, losing status entries. It also isn't atomic (a crash mid-write corrupts the file that the next run reads first).
   - Smallest fix: serialize the write — `threading.Lock` around `note()` (single writer), and write atomically (temp file + `os.replace`). Source: [Race condition](https://doi.org/10.1145/130616.130623).

7. **Weak approval gate (the reject check is fragile).**
   - Evidence: `if review.exists() and review.read_text().startswith("reject")`.
   - What goes wrong: A review that says "rejected" (past tense), "REJECT", or "reject: bad tone" does not start with `"reject"` as a token boundary in some cases, and a `REVIEW.md` that exists but starts with something else is treated as "not rejected" → email sent. The prompt says it should start with "approve" or "reject", but code only handles one prefix.
   - Smallest fix: treat anything that is not an explicit "approve" as "do not send" (fail-closed), and normalize (strip/lower) before checking. Prefer requiring `approve` to proceed.

8. **Retry semantics re-run the whole pipeline (compounds #1 and #3).**
   - Evidence: `remind_with_retry` calls `remind(run_id + "-retry", customer)` after any exception, re-running research, draft, (translate) and review from scratch.
   - What goes wrong: A transient failure on the final `note()` re-runs everything — extra spend, extra latency, and (with #1 unfixed) a possible double send. The retry is not scoped to the failed step.
   - Smallest fix: make the idempotency fix first (then a full re-run is harmless), and/or retry only the failing stage rather than the whole chain.

4. Checked and found sound
- Read-only data sources: `ledger.overdue` and the `crm` functions only read (`tools.md`), so the pool's parallel reads are safe.
- `mailer.send` is correctly documented as raise-on-fail / accept-on-success, so the `try/except` in `remind_with_retry` does catch real send failures (the problem is what the retry does, not that it doesn't catch).
- Working-directory isolation per customer (`work/run_id/customer`) is appropriate; no cross-customer file collision in the agent steps.
- The `ledger`/`crm` calls are not themselves the fault; the issue is the tokens they're given (#5), not that they're read.

Offer for the checker: if you want, I can declare the per-run invariants (each customer must have NOTES.md, DRAFT.md, REVIEW.md; REVIEW must be "approve" before any send; every `mailer.send` must carry a stable idempotency key; summary.json must be written atomically) in a graph file, and I can check each night's run log against them with `scripts/check_run.py`. The runner or CI has to call it — a check that the agent itself runs is one the agent can skip.