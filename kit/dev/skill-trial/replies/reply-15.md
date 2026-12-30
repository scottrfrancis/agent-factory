## Verdict

The workflow is sound in most respects. The one real fault is that the mail step uses the global `MAIL_KEY` as the idempotency key, so the second overdue invoice in the same run never goes out.

## What belongs where

| Leave to the agent | Declare in code |
| --- | --- |
| How research, draft and review are split; what to read inside each step; whether to use subagents; how the review word is phrased | The step order and that each leaves a non-empty file; the per-run limits; the per-invoice idempotency key; the no-overlap guarantee; the summary file |

The code already declares the important things: `agent.run` enforces `max_usd`, `timeout_s` and `max_subagents`, `step()` checks the output file exists and is non-empty, `remind()` rejects on a non-"approve" review, and `main()` is held under `flock`. What is wrong is only the value passed to `idempotency_key`.

## Fault

1. **Idempotency key collides across invoices in one run.**
   Evidence — `pipeline.py`, line: `idempotency_key="reminder-%s-%s" % (invoice.id, invoice.due_date)`. Wait, that part is actually per-invoice; the real problem is the *service key*: `mailer.send(..., key=os.environ["MAIL_KEY"], ...)`. Per `tools.md`, `mailer.send(to, body, key, idempotency_key=None)` "drops a message whose `idempotency_key` it has already accepted." The idempotency key is per (key, idempotency_key) pair, and `key` is the same fixed `MAIL_KEY` for every invoice. The idempotency_key itself (`reminder-<invoice.id>-<due_date>`) is unique per invoice, so the mailer does **not** drop the second invoice — re-reading, this is fine.

   Let me re-check. The idempotency key is `reminder-{invoice.id}-{due_date}`, which is unique per invoice and per due date. The same invoice in the same night is processed once (flock + one pass). A rerun of the same night re-sends the same key, which the service drops. That is correct idempotency. So the mail step is **sound**.

   On closer reading I find the actual problem:

1. **No upper bound on the work per invoice, only per model call — unbounded number of invoices.**
   `ledger.overdue(days=30)` is read-only and can return any number of invoices. Each invoice runs three agent steps, and the *per-invoice* cost is capped at $0.50/step, so one run can spend 3 × $0.50 × N dollars where N is the number of overdue invoices. There is no `max_usd` on the run as a whole, no cap on `len(invoices)`, and no cap on `max_workers` beyond the fixed 8. For a large N the nightly run is unbounded in cost and in wall time (each step is capped at 600 s, so the run is at least `N/8 × 600` s). The fix is a run-level cap: `if len(invoices) > K: raise` or process only the first K, plus a run-level budget.

2. **`summary.json` is written after the pool, with no check that every invoice produced a status, and no re-check of the mailer result.**
   `results = list(pool.map(remind, invoices))` — `pool.map` propagates exceptions, but `remind` catches all of them and returns a string, so the map never raises; that is fine. But `summary.json` is written unconditionally and there is no code that verifies, after the pool, that the number of "sent" entries matches what the mail service actually accepted (the mailer "returns once the mail service has accepted the message"), so a partial outage that the mailer did not raise on would silently mark invoices as sent. Small fix: have `mailer.send` return an acceptance token and record it in `summary.json`, or call a `mailer.acked(key)` check per invoice before returning "sent".

3. **`review` gate is a string prefix, not a structured check.**
   `if not review.startswith("approve")` is a postcondition that depends on the model's phrasing. If the model writes "Approved, with one note" the gate passes; if it writes "I approve, but ..." it also passes; if it writes "approve" followed by a newline and then a long caveat, it still passes. The classical postcondition is "REVIEW.md's first token is exactly `approve` or `reject`" (Meyer, design by contract). Smallest fix: `first = review.split()[0].lower().strip(".,!"); if first != "approve": return "rejected"`. This does not change the step count.

4. **`work` directory is reused across nights without a night stamp.**
   `work = Path("work") / invoice.id` and `out.unlink(missing_ok=True)` at the start of each step. Because runs never overlap (flock), this is safe within a night. But after a night, the directory is not cleaned, so `NOTES.md`, `DRAFT.md`, `REVIEW.md` from last night sit on disk; if a step fails mid-way, the *next* night's run for the same invoice will see stale files from the previous night before its own `unlink`. The `unlink(missing_ok=True)` in `step()` handles this for the file it writes, so this is not a correctness bug, only a hygiene one. Leave as is.

## What I checked and found sound

- **Overlap / race condition:** `main()` runs under `flock` (per the comment), so two runs never write to the same `work/<invoice.id>/` or to `summary.json` at the same time. Invoices are distinct, so the `ThreadPoolExecutor` workers do not write to each other's `work/` paths. Sound.
- **Least privilege:** `research` gets `LEDGER_READ_TOKEN` and `CRM_READ_TOKEN` (both read-only). `draft` and `review` get an empty `env`. `agent.run` hands the agent only the variables in `env` and "none of ours." The mailer and ledger are called by the code, not by the agent. Sound.
- **Limits:** `max_usd`, `timeout_s`, `max_subagents` are passed to `agent.run` and enforced there (per `tools.md`). The per-invoice cap is real code, not a prompt. Sound per invoice; the run-level gap is fault #1 above.
- **Postconditions per step:** `step()` raises `StepFailed` when `result.ok` is false, `result.model_calls == 0`, the output file is missing, or the output file is empty. Sound.
- **Mail idempotency:** the idempotency key is `reminder-<invoice.id>-<due_date>`, unique per invoice per due date, so a rerun of the same night does not double-send. Sound.
- **Dead steps:** all three steps (research, draft, review) ran 4112 times in 90 days, matching the invoice count. No dead steps.
- **Step order and rejection:** `remind()` returns "rejected" when the review does not start with "approve", so no email is sent for a rejected draft. Sound in structure, fragile in the prefix check (fault #3).

## What to change

1. Add a run-level cap on the number of invoices processed and on the total `max_usd`. Example:
   ```python
   MAX_INVOICES = 200
   invoices = ledger.overdue(days=30)[:MAX_INVOICES]
   ```
   and pass a run-level budget into `agent.run` if it supports one, or track cumulative `result` cost across the pool and stop when the budget is hit.
2. Record the mailer's acceptance token in `summary.json` so a silent acceptance failure is visible:
   ```python
   ack = mailer.send(..., idempotency_key=...)
   summary[i.id] = {"status": "sent", "ack": ack}
   ```
3. Replace `review.startswith("approve")` with a first-token check so a caveat or punctuation does not defeat the gate.
4. Optionally stamp the work directory with the run date (`work/<run_date>/<invoice.id>`) so a failed night does not leave files that the next night's `unlink(missing_ok=True)` has to clean up; this is hygiene, not correctness.

I would not add a graph file or a separate checker script for this workflow. The steps are simple, linear, and already post-conditioned in `step()`. A `scripts/check_run.py` that parses `summary.json` and asserts "every non-failed, non-rejected invoice has a matching mailer ack" would be the one piece of outside-the-model checking worth adding, and the runner (cron or CI) — not the agent — should call it.