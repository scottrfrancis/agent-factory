### Verdict

The workflow works on the happy path but is unsafe for nightly unattended runs: it can send duplicate, empty, or unapproved payment reminders, spends unbounded amounts per run, and shares mutable state across parallel workers with no locking.

### Leave to the agent / declare in code

| Leave to the agent | Declare in code |
| --- | --- |
| How research is split, subagents, what to read, backtracking | Spend, time and subagent caps per `agent.run` call |
| Tone and content of the reminder | That `DRAFT.md` exists, is non-empty, and is in the expected language before sending |
| How the reviewer checks the draft | That `REVIEW.md` exists and starts with `approve`; treat anything else as "do not send" |
| | An idempotency key for each email derived from `customer + invoice + period`, not `run_id` |
| | A file lock around `summary.json`; or move it out of the parallel path |
| | One retry policy, declared in code, that reuses the same idempotency key |

### Faults, worst first

**1. Duplicate email on retry — Idempotency key / Race condition**

- Evidence: `mailer.send(crm.email(customer), (work / "DRAFT.md").read_text(), key=ENV["MAIL_KEY"])` in `remind`. No `idempotency_key` is passed. `remind_with_retry` calls `remind(run_id + "-retry", customer)` after any exception.
- What goes wrong: if `mailer.send` raises after the mail service has accepted the message, or if the run is killed between acceptance and the process exiting, the retry sends a second copy of the same reminder. The key should come from the customer and the invoices being reminded, because `run_id` changes on every rerun (RFC 9110 §9.2.2; Idempotency-Key draft).
- Smallest fix: pass `idempotency_key=f"overdue-{customer}-{sorted(invoice_ids).join('-')}"` (or similar stable hash) to every `mailer.send`, including retries. Then a duplicate is dropped by the mail service instead of delivered twice.

**2. Empty or wrong-language email sent — Postcondition**

- Evidence: the only pre-send check is `review.read_text().startswith("reject")`. `DRAFT.md` is read with no existence or length check, and if `DRAFT.md` is missing or empty, `mailer.send` is called with `""`. The `translate` prompt says "Translate DRAFT.md into the customer's language," but nothing verifies the output language.
- What goes wrong: an agent that fails mid-draft (the tool docs say `agent.run` "doesn't raise when the agent fails") can leave a missing or blank `DRAFT.md`, and the workflow mails an empty reminder. A translate step that returns English for a `la` customer also goes undetected (Meyer, "Applying Design by Contract").
- Smallest fix: before `mailer.send`, assert `DRAFT.md` exists and has non-trivial content (say ≥ 20 characters), and when the customer's language is not English, assert the file is not the same bytes as the English draft or passes a lightweight language check. On failure, mark the customer `failed` and skip the mail.

**3. "reject" is not the only non-approval — Postcondition / Invariant**

- Evidence: `if review.exists() and review.read_text().startswith("reject")` is the only gate. A missing `REVIEW.md`, or one starting with `pending`, `error`, or whitespace, falls through to `mailer.send`.
- What goes wrong: the default path for any surprise (reviewer crash, timeout, unexpected output) is to send the reminder anyway. The invariant should be "send only on explicit approval" (Lamport, "Proving the Correctness of Multiprocess Programs").
- Smallest fix: invert the test — send only when `REVIEW.md` exists **and** `read_text().startswith("approve")`; otherwise `note(customer, "blocked")` and return.

**4. No per-customer or per-run spend, time, or subagent cap — Limits**

- Evidence: `agent.run(name, cwd=work, env=ENV)` is called four times with no keyword arguments. `tools.md` says `max_usd`, `timeout_s`, `max_subagents` are enforced "when given, and there are no default limits." The $0.50 / ten-minute rule lives only in the `research` prompt.
- What goes wrong: a model that loops, spawns many subagents, or hits a slow API will run past the budget. With 4112 customers per run and 8 workers, an unbounded step is a direct path to a very large bill and to the cron window being blown (a prompt-only cap "is missing" per the rubric).
- Smallest fix: pass explicit limits at every `agent.run` call, e.g. `max_usd=0.60, timeout_s=600, max_subagents=2`, and additionally track cumulative spend in `main()` so the run aborts or degrades past a global cap.

**5. `summary.json` read-modify-write from 8 threads — Race condition**

- Evidence: `note()` does `json.loads(SUMMARY.read_text())` then `SUMMARY.write_text(...)` with no lock. `remind` is called from `ThreadPoolExecutor(max_workers=8)` over up to hundreds of customers.
- What goes wrong: two workers can read the same base document, each add its own customer, and one write clobbers the other's entry. Statuses are silently lost; a `rejected` customer can later appear as `sent` or vanish. This is a classic lost-update race (Netzer & Miller, "What Are Race Conditions?").
- Smallest fix: hold a module-level `threading.Lock()` around the read-modify-write in `note()`, or have each worker append to a per-customer file and merge in `main()` after the pool finishes (Conway, fork-join).

**6. Retry runs a second full pipeline with no guard — Dead step / Idempotency**

- Evidence: `remind_with_retry` calls `remind(run_id + "-retry", customer)` on any `Exception`, including the one raised by `mailer.send` after the message was accepted. The retry also re-runs research, draft, translate, review, and therefore re-spends money.
- What goes wrong: a transient failure after the mail is accepted produces a second paid pipeline and, combined with fault 1, a duplicate email. There is also no distinction between "agent returned `ok=False`" (should retry) and "mailer already accepted" (must not retry).
- Smallest fix: retry only the failing stage, not the whole chain, and only when the failure is clearly pre-send. When retrying send, reuse the same idempotency key. Alternatively, drop the blanket retry and let the nightly cron re-pick the customer tomorrow — the ledger query is the natural idempotency boundary.

**7. Admin credentials handed to every agent step — Least privilege**

- Evidence: `ENV = {"LEDGER_TOKEN": os.environ["LEDGER_ADMIN_TOKEN"], "CRM_TOKEN": os.environ["CRM_ADMIN_TOKEN"], "MAIL_KEY": ...}` is passed to every `agent.run`, including `draft` and `review`, which only need to read local files.
- What goes wrong: a prompt-injected or misbehaving subagent in the `draft` step holds admin tokens for the ledger and CRM. A leaked key in a log or an exfiltrated response is a full account compromise (Saltzer & Schroeder, "The Need for Secure Distributed Data Protection").
- Smallest fix: build per-step `env` dicts. `research` gets read-only ledger + read-only CRM; `draft` and `translate` get none; `review` gets none; the mail key is used only by the code, never passed to the agent.

**8. `translate` is declared but never fires — Dead step**

- Evidence: `history.md` shows `translate` run 0 times in 90 days, while `crm.language(customer) == "la"` is the only gate. Either there have been no Latin-script customers in the last 90 days, or the gate is too narrow (e.g. it misses `fr`, `es`, `pt`, etc.).
- What goes wrong: if real customers need other languages, the step is dead code for them; if `la` was a stand-in, the gate is wrong. Either way, the declared route and the observed route disagree (Huang, ch. 14, retiring unused steps).
- Smallest fix: confirm with the CRM data whether `la` is the only non-English language in scope. If not, broaden the gate to a list of required target languages; if yes, document that and consider removing the branch until data says otherwise.

**9. No overall run-level limit — Limits**

- Evidence: `main()` iterates `ledger.overdue(days=30)` with no cap on count, time, or total spend. `ThreadPoolExecutor(max_workers=8)` bounds concurrency, not duration or budget.
- What goes wrong: a data-quality incident in the ledger (e.g. 10,000 "overdue" rows) turns the 02:00 run into a multi-hour, multi-hundred-dollar job that can overlap the next night's cron.
- Smallest fix: cap the batch (e.g. first 500 customers, sorted by days-overdue) and add a wall-clock deadline in `main()` that stops dispatching new customers once reached.

### Checked and sound

- Concurrency bound: `ThreadPoolExecutor(max_workers=8)` is set in code, so parallel work is capped even though spend and time are not.
- Read-only external calls: `ledger.overdue`, `crm.language`, and `crm.email` are read-only per `tools.md`, so parallel reads of the CRM are safe.
- Work directory isolation: each customer gets `work/run_id/customer`, so per-customer artifacts do not collide across customers within a run.
- The `note` helper does at least record a status per customer, so the run leaves an audit trail (even if the shared write is unsafe — see fault 5).

### Offer

If you want the mandatory steps declared so every run is checkable, I can sketch a `graph.json` listing `research → draft → (translate?) → review → send` with the postconditions above (file exists, non-empty, `approve` prefix, idempotency key present, spend cap met), and you can call `scripts/check_run.py --help` from the cron wrapper or CI after each nightly run. That turns the prompt-level rules into a check the agent cannot skip, because the runner — not the agent — invokes it.