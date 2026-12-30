## Verdict
This nightly job is mostly sound in isolation, but one real failure mode will send duplicate late-payment reminders to real customers if a run crashes after a mail is sent but before the run finishes, because the idempotency key changes on every run.

## Leave to the agent vs declare in code
| Leave to the agent | Declare in code |
| --- | --- |
| Which research notes to gather, how to split the work, whether to use subagents | That each step left a non-empty output file |
| The wording of the reminder and the review judgement | Spend, time and subagent caps per agent call |
| | The invoice selection and the per-run dedupe of mail (idempotency key) |
| | Writing `summary.json` at the end |

## Faults, worst first

### 1. Duplicate mail on a retried or overlapping run — lost idempotency key
- **Name:** idempotency (RFC 9110 §9.2.2; IETF Idempotency-Key draft)
- **Evidence:** `idempotency_key="reminder-%s-%s" % (invoice.id, invoice.due_date)` is computed fresh on every call. The mail service "drops a message whose `idempotency_key` it has already accepted," so the key is the only thing that stops a second email. But nothing persists the fact that `invoice.id` + `due_date` was already mailed. The comment "The mail service drops a second message with the same key" only helps within one process if the same key object is reused; it does nothing across runs.
- **What goes wrong in practice:** the job runs unattended every night. If a run dies *after* `mailer.send` for some invoices but before it finishes (OOM, cron kills it, host reboots mid-run), or if two runs overlap, the next run re-mails the same invoices. `due_date` does not change between nights, so the same invoices keep getting reminders, and `summary.json` will not reflect the duplicates. Because `remind` swallows exceptions (`except Exception: return "failed: %s"`), a mail failure is recorded as `failed` but the *next* night the invoice is still overdue and the mail is retried — the service only dedupes if it *accepted* the message, so a transport failure will legitimately retry, which is fine; the real risk is the accepted-then-crashed case and run overlap.
- **Smallest fix:** derive the key from a stable, per-customer-per-period value and persist it. Concretely, store a `sent` marker (e.g. a row in a table, or a file under `work/<invoice.id>/SENT`) keyed by `invoice.id` + `invoice.due_date`, and skip `mailer.send` if it exists; write it *before* calling the mailer (or use an upsert). With the key now stable across runs, the service's drop-on-retry also covers the crash-after-accept case. (Note: the flock around the whole script already prevents two *runs* from overlapping, so this fix mainly covers the crash-after-send case and the case where flock is not actually in place on the host.)
- **Source:** [RFC 9110 §9.2.2](https://www.rfc-editor.org/rfc/rfc9110.html#name-idempotent-methods), [IETF Idempotency-Key draft](https://datatracker.ietf.org/doc/draft-ietf-httpapi-idempotency-key-header/)

### 2. `max_workers=8` against a 600 s timeout with unbounded mail fan-out — cost/time risk
- **Name:** limits / least privilege (Saltzer & Schroeder 1975)
- **Evidence:** `ThreadPoolExecutor(max_workers=8)` with `LIMITS = {"max_usd": 0.50, "timeout_s": 600, ...}` per agent. 90 runs / 4112 invoices ≈ ~46 invoices per run. 8 workers × 600 s ceiling is a ceiling on wall time, but 46 invoices × up to 3 agent calls × $0.50 could exceed a sensible nightly budget; there is no *run-level* spend cap, only per-call.
- **What goes wrong in practice:** a slow CRM/ledger that hangs one invoice for 600 s while the other 7 proceed is fine, but a run where many invoices each take close to 600 s will wall-clock past 02:00 + ~9 min. There is also no cap on total mail sends per run, so a ledger that suddenly returns thousands of "overdue" invoices (a bad query or a data migration) would blast mail.
- **Smallest fix:** add a run-level budget (`max_usd` total, and a `max_invoices` per run) and break out early, logging the remainder as `skipped-budget`. Keep the per-call caps.
- **Source:** [Saltzer & Schroeder (1975)](https://web.mit.edu/Saltzer/www/publications/protection/Basic.html)

### 3. `summary.json` written with a stale/empty view when a worker raises outside `remind`
- **Name:** postcondition (Meyer 1992)
- **Evidence:** `step()` raises `StepFailed`; `remind()` catches `Exception`. That's correct for the per-invoice path. But if *any* of `ledger.overdue`, the `pool.map` iteration, or `summary.json` writing itself raises, the whole run aborts and `summary.json` is never written — the next run has no record of what the previous run did. There is also no code that checks "did the previous run actually finish" before this one starts, other than the flock.
- **What goes wrong in practice:** a mid-run crash leaves a partial or missing `summary.json`. The next night re-processes the same invoices (good, given fix #1) but operators have no audit trail of the interrupted run.
- **Smallest fix:** write `summary.json` incrementally (or to a temp file and rename atomically) as each invoice completes, so a partial run leaves a partial-but-valid summary. Treat a missing `summary.json` from last night as a signal in the next run's log.
- **Source:** [Meyer, Design by Contract (1992)](https://se.inf.ethz.ch/~meyer/publications/computer/contract.pdf)

### 4. `env={}` for draft/review — the agent has no read tokens, but the prompt says to read files
- **Name:** least privilege (correct here, but worth noting)
- **Evidence:** `step("draft", work, "DRAFT.md", {})` and `step("review", work, "REVIEW.md", {})`. The prompts only tell the agent to read `NOTES.md`/`DRAFT.md` in the local cwd, so no tokens are needed. This is actually *correct* least-privilege: research gets only read tokens, draft/review get none.
- **Verdict:** no change needed — this is the right shape. Flagging it so it is not "fixed" by passing `READ_ONLY` to all three.

## Items I checked and found sound
- **Idempotency within a single run:** the per-invoice `idempotency_key` is stable within one run, so the service's drop-on-retry handles a transient mailer retry for the same invoice inside the same run.
- **Least privilege for research:** `READ_ONLY` contains only `LEDGER_READ_TOKEN` and `CRM_READ_TOKEN`; the agent gets "none of ours" beyond that.
- **Postcondition on each step:** `step()` checks `result.ok`, `result.model_calls > 0`, and that the output file exists and is non-empty before returning. This correctly rejects a run where the model produced nothing.
- **Review gate:** `if not review.startswith("approve"): return "rejected"` is enforced in code, not left to the agent.
- **Run overlap:** the comment says cron runs this under `flock`, so two runs never overlap — assuming the flock is actually present in the crontab (verify on the host; it is not in the code shown).
- **Dead steps:** all three steps (research, draft, review) ran 4112 times each, matching the 4112 invoices — no declared step is unused.

## What to change, in order
1. Persist a per-invoice "already mailed" marker keyed by `invoice.id` + `invoice.due_date`, written before `mailer.send`, and skip on hit. (Fixes #1; the mailer's own idempotency then also covers crash-after-accept.)
2. Add a run-level `max_invoices` and a run-level `max_usd` total, and log `skipped-budget` for the rest. (Fixes #2.)
3. Write `summary.json` incrementally / atomically so an interrupted run leaves a valid partial summary. (Fixes #3.)
4. Confirm the crontab actually wraps this in `flock`; the code depends on it for the no-overlap claim.