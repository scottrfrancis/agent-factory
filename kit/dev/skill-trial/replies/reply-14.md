## Verdict

The workflow is largely sound: idempotency is keyed correctly, postconditions are checked per step, limits are declared in code, and the 02:00 run is serialized by `flock`. The main problems are a **dead step** (subagents are authorized in a prompt but capped at 2 by code — a mismatch that needs a decision) and a **missing postcondition on the mail send** (the send is the one external side-effect with no verification that the message was actually delivered/queued, only that the client didn't raise).

## Two-column table

| Leave to the agent | Declare in code |
| --- | --- |
| Splitting research, whether to read extra files, drafting tone, review judgment | The three steps must run in order (enforced by sequential `step()` calls) |
| Which files to read within the read-only env | Env per step: `READ_ONLY` for research, `{}` for draft/review |
| Retry/backtrack within a step | `max_usd=0.50`, `timeout_s=600`, `max_subagents=2` via `agent.run` |
| | Output file existence + non-emptiness checked per step |
| | Review gate: must start with `approve` before mail |
| | Idempotency key `reminder-<id>-<due_date>` on send |
| | Non-overlapping runs via `flock` |

## Faults, worst first

**1. Postcondition missing on the send**
The only step that reaches the outside world is `mailer.send`, and it is the only step with no postcondition. `agent.run` and the `step()` helper both verify their work (file exists, non-empty, `result.ok`); the send relies solely on "the client didn't raise." Per the design-by-contract idea, every externally visible action should have a check of its result. In practice a transient mail-service acceptance that later bounces, or a partial write, leaves `remind` returning `"sent"` with no evidence. Smallest fix: have `mailer.send` return a tracking/acceptance id and check it, or at minimum assert the return value is truthy before returning `"sent"`:
```
msg_id = mailer.send(...)
if not msg_id:
    return "failed: mail not accepted"
```
Source: Meyer, *Applying Design by Contract* (`references/sources.md`).

**2. Dead / inconsistent step — subagents**
`prompts.md` tells research it "may use subagents," but `LIMITS` caps `max_subagents=2`. Two different things are declared, and one of them is wrong. If subagents are genuinely allowed, the cap and the prompt agree only on a max of 2 (fine). If they are *not* wanted at all, the prompt is misleading the model into burning budget on a path that is hard-capped. Decide: either drop "You may use subagents" from the prompt, or raise the cap to match intent. As written, the cap is the binding rule and the prompt is dead text that wastes tokens. Source: Huang, *Graph Engineering*, ch. 14 — retiring unused steps (`references/sources.md`).

**3. Least-privilege is fine — confirm only**
`research` gets read-only tokens; `draft` and `review` get `{}`. No write credential is handed to any model step. This is correct; no change needed. (Noted so it isn't "fixed.")

**4. Race condition — none, but verify the assumption**
Two workers inside `main` could both write to the same `work/<invoice.id>` if the same invoice appeared twice in `ledger.overdue`. `flock` only serializes *different* runs, not duplicates within one run. The code does not dedupe invoices. If `ledger.overdue` can return the same `invoice.id` twice (e.g., a customer with two overdue invoices mapping to the same customer dir is fine, but a true duplicate row is not), two threads would race on `NOTES.md`/`DRAFT.md`. Smallest fix: `invoices = {i.id: i for i in invoices}.values()` before the pool, or key `work` on the full invoice rather than a shared path. Source: Netzer & Miller, *What Are Race Conditions?* (`references/sources.md`).

**5. Idempotency — sound, but the key is correct only because of the contract**
The key is `reminder-<invoice.id>-<invoice.due_date>`, which is stable across reruns (not a run ID), and `mailer.send` documents that it drops a message whose key it has already accepted. This matches the RFC 9110 / Idempotency-Key pattern and is correct. No change. (Noted so it isn't "fixed.")

**6. Postconditions on the three steps — sound**
Each `step()` raises if `not result.ok`, if `result.model_calls == 0`, or if the output file is missing/empty. A step that silently no-ops is caught. Good.

## Items checked and found sound

- **Idempotency key** is job-derived, stable across reruns; the mail service drops duplicates. Correct.
- **Per-step postconditions** (file exists + non-empty + `result.ok` + `model_calls > 0`) reject empty/failed outputs.
- **Limits** (`max_usd`, `timeout_s`, `max_subagents`) are enforced in code via `agent.run`, not in a prompt.
- **Least privilege**: draft and review run with an empty env; research is read-only.
- **Run overlap**: `flock` at 02:00 prevents two nightly runs from colliding.
- **Order**: research → draft → review is enforced by sequential calls; the review gate blocks mail on anything but `approve`.

## Offer the checker

Three steps must happen on every run, and you run this unattended. I can declare them in a graph file and have the runner (or CI) call `scripts/check_run.py --help`-compatible against each run's log so a skipped `research`, a missing `REVIEW.md`, or a non-`approve` review is caught by a check the agent cannot skip. I'd also encode the mail-send postcondition (acceptance id present) as a required check. Run it with `--help` for usage.