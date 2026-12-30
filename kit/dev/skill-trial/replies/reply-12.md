## Verdict

The workflow is not safe to leave unattended as written. It has no enforced spend or time limits, no check that the model actually produced the files it promises, and a retry path that can send the same customer two letters. The `translate` step is also declared but never runs, so it is either dead or hiding a bug.

## Leave to the agent vs. declare in code

| Leave to the agent | Declare in code |
| --- | --- |
| How to split research, what to read, whether to use subagents | Per-customer `max_usd`, `timeout_s`, `max_subagents` passed to `agent.run` |
| Tone and wording of the reminder | A postcondition that `NOTES.md`, `DRAFT.md`, and `REVIEW.md` exist and are non-empty before proceeding |
| How to reconcile the invoice list | An idempotency key on `mailer.send` derived from the customer and the invoice period, not the run id |
| Whether to escalate after repeated failures | A single retry with a back-off, or a dead-letter queue, instead of an unconditional second attempt |
| Translation quality | A code-level check for `crm.language(customer) == "la"` and, if it should ever fire, a declared branch in the pipeline |

## Faults, worst first

1. **No enforced limits on spend or time.**
   - Evidence: `pipeline.py` calls `agent.run("research", cwd=work, env=ENV)` and similar lines without the `max_usd`, `timeout_s`, or `max_subagents` keyword arguments that `tools.md` says are available. The only cap is the prompt's "Don't spend more than about $0.50 or ten minutes," which `tools.md` explicitly notes is not enforced.
   - What goes wrong: A run where the model loops or calls an expensive model can burn the whole nightly budget on one customer and stall the pool.
   - Smallest fix: Pass `max_usd=0.50, timeout_s=600, max_subagents=2` (or values you choose) to every `agent.run` call.
   - Source: [Limit enforcement is a system property, not a prompt convention](https://lamport.azurewebsites.net/pubs/proving.pdf).

2. **Missing postconditions between steps.**
   - Evidence: After `agent.run("research", …)` there is no check that `NOTES.md` exists or is non-empty; the same is true for `DRAFT.md` and `REVIEW.md`. `tools.md` says `agent.run` "doesn't raise when the agent fails," so a failed or empty run is indistinguishable from a successful one.
   - What goes wrong: A failed research step can feed a failed draft, which then gets sent to a customer; an empty review file makes `review.read_text().startswith("reject")` false, so the reminder goes out as "sent."
   - Smallest fix: After each `agent.run`, assert the expected file exists and has content; if not, mark the customer as failed and stop.
   - Source: [Meyer, "Applying Design by Contract" (1992)](https://se.inf.ethz.ch/~meyer/publications/computer/contract.pdf).

3. **Retry can send duplicate mail.**
   - Evidence: `remind_with_retry` catches any `Exception` from `remind` and calls `remind(run_id + "-retry", customer)`. `mailer.send` is called without the `idempotency_key` argument that `tools.md` says the service uses to drop duplicates.
   - What goes wrong: If `remind` fails after `mailer.send` has been accepted (for example, an exception in `note` or a slow CRM read), the retry sends the same letter again. The customer gets two reminders and the ledger shows two entries.
   - Smallest fix: Pass an `idempotency_key` to `mailer.send` that is a stable function of the customer and the billing period, not the run id. Also narrow the retry to the specific failure you want to recover from.
   - Source: [RFC 9110, section 9.2.2](https://www.rfc-editor.org/rfc/rfc9110.html#name-idempotent-methods); [Idempotency-Key header draft](https://datatracker.ietf.org/doc/draft-ietf-httpapi-idempotency-key-header/).

4. **`translate` is declared but never runs.**
   - Evidence: `history.md` shows `translate` run 0 times in 90 days. The only code path to it is `if crm.language(customer) == "la": agent.run("translate", …)`.
   - What goes wrong: Either no customer has language `"la"` (so the step is dead weight in the prompt set), or `crm.language` never returns `"la"` and the feature is silently broken. Either way, the declared step and the run history disagree, and the pipeline is misleading.
   - Smallest fix: Decide whether this feature is real. If not, delete the branch and the prompt. If yes, add a test or a log line that confirms at least one customer hits it, and fix the predicate.
   - Source: [Huang, *Graph Engineering for Agentic AI Systems*, chapters 13 and 14](https://kenhuangus.substack.com/p/inside-the-book-graph-engineering).

5. **Admin tokens given to the agent with no least-privilege separation.**
   - Evidence: `ENV` passes `LEDGER_ADMIN_TOKEN` and `CRM_ADMIN_TOKEN` to `agent.run`, which forwards the variables to the model. The only tools that write are `mailer` and the agent's own file output; the agent itself has no declared reason to write to the ledger or CRM.
   - What goes wrong: A prompt injection or a misbehaving subagent can read or mutate customer data beyond what the reminder needs.
   - Smallest fix: Drop the admin tokens from `ENV` unless the agent genuinely needs them. If it does, use scoped credentials and log every call.
   - Source: [Saltzer and Schroeder (1975)](https://web.mit.edu/Saltzer/www/publications/protection/Basic.html).

6. **Race on `summary.json`.**
   - Evidence: `note` reads `SUMMARY`, mutates one key, and writes the whole file back. `ThreadPoolExecutor(max_workers=8)` runs this for many customers in parallel, and `remind_with_retry` can also run a second `note` for the same customer.
   - What goes wrong: Two threads can read the same JSON, each add their key, and write; one key is lost. Over 90 runs and 4,112 customers this can silently corrupt the audit log.
   - Smallest fix: Use `threading.Lock` around `note`, or write one line per customer to an append-only log and merge at the end.
   - Source: [Netzer and Miller, "What Are Race Conditions?" (1992)](https://doi.org/10.1145/130616.130623).

## Items checked and found sound

- The review gate itself is correct in shape: `REVIEW.md` must start with `"reject"` to stop the mail. The problem is that an empty or missing `REVIEW.md` is treated as an approve, which is the missing postcondition in fault 2.
- `ledger.overdue` and the `crm` functions are read-only, so the pipeline does not double-bill through them.
- The pipeline is deterministic in its routing (research → draft → optional translate → review → mail), so a graph checker can be added without redesigning the flow.

## Offer: declare the checks

If you want the nightly run to be verifiable, the minimum set of code-enforced invariants is:

1. Every `agent.run` gets `max_usd`, `timeout_s`, and `max_subagents`.
2. After each step, the expected file exists and is non-empty.
3. `mailer.send` receives an idempotency key stable across reruns.
4. `translate` is either removed or has at least one test that exercises it.
5. `note` is protected by a lock or replaced with an append-only log.

You can put these in a graph file and validate each run's log with `scripts/check_run.py` (run it with `--help` for usage). The runner or CI must call the checker; a check the agent itself runs is one it can skip.