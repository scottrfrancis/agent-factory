## Verdict

The workflow will send duplicate reminder emails whenever a customer's run fails and is retried, because no idempotency key is passed to the mail service; it also silently skips customers whose drafts are missing or rejected on the review file, and it gives the agent the full admin tokens and no cost or time limits it was asked to respect.

## Leave to the agent / Declare in code

| Leave to the agent | Declare in code |
| --- | --- |
| How `research` splits the work, whether it uses subagents, what it reads | `REVIEW.md` must exist and must not start with `reject` before `DRAFT.md` is read |
| The content and tone of `NOTES.md`, `DRAFT.md`, the translation, `REVIEW.md` | `mailer.send` must be called with an `idempotency_key` derived from the customer |
| Whether to backtrack between steps inside a single agent call | `summary.json` must be written under a lock (single writer) |
|  | `agent.run` must be called with `max_usd` and `timeout_s` for `research` |
|  | `result.ok` from `agent.run` must be checked; a failed run must not be treated as success |

## Faults, worst first

**1. Duplicate e-mail on retry — missing idempotency key.**
The mailer's docs say the service drops a message whose `idempotency_key` it has already accepted, and the call in `pipeline.py` is `mailer.send(crm.email(customer), (work / "DRAFT.md").read_text(), key=ENV["MAIL_KEY"])` with no `idempotency_key`. The retry wrapper `remind_with_retry` re-runs `remind` with a *different* `run_id` (`run_id + "-retry"`), so even a run-scoped key would change on retry and the service would not deduplicate. If the first attempt actually delivered the e-mail but the process was interrupted after `mailer.send` returned and before `note(customer, "sent")` ran, the retry sends a second copy. The key must come from the customer (or customer + billing period), not from `run_id`, because the same customer is being reminded about the same invoices in both attempts. Fix: pass `idempotency_key=f"late-{customer}"` (or include an invoice hash) to `mailer.send`, and use the same `run_id` on retry so the workspace state is visible. Source: [Idempotency key](references/sources.md).

**2. No postcondition on `agent.run` — failed agent treated as success.**
`tools.md` states `agent.run` "returns a result with `ok` and `model_calls`. It doesn't raise when the agent fails." `pipeline.py` never inspects the return value: `agent.run("research", cwd=work, env=ENV)` and the others are called for side effect. If `research` fails, `NOTES.md` is absent or stale; `draft` then runs against missing input; `review` may still write `REVIEW.md` starting with `approve`; and the e-mail goes out with an empty or garbled body. The check that should exist is, after each `agent.run`, `if not result.ok: raise / mark customer as failed / retry`. This is the same root cause for the missing-draft case in fault 3. Source: [Postcondition](references/sources.md).

**3. Missing or absent `DRAFT.md` passes as "sent".**
The only guard before sending is `if review.exists() and review.read_text().startswith("reject")`. If `draft` never wrote `DRAFT.md` (see fault 2), or if `review` crashed and left no `REVIEW.md`, the code falls through to `mailer.send(..., (work / "DRAFT.md").read_text(), ...)` which will raise `FileNotFoundError` — that exception is caught by `remind_with_retry`, which retries and sends again, or (if a stale `DRAFT.md` from a previous run happens to exist in the same customer directory because `work` is per-`run_id` per-customer, this is less likely, but a stale `REVIEW.md` from a prior failed run in the same directory is possible on retry) sends a message that was never actually drafted this cycle. The postcondition "DRAFT.md exists and is non-empty AND REVIEW.md exists and starts with approve" must be checked in code before `mailer.send`. Source: [Postcondition](references/sources.md).

**4. Prompt-stated limits are not enforced in code.**
`prompts.md` says "Don't spend more than about $0.50 or ten minutes on one customer," but `tools.md` says `max_usd` and `timeout_s` "are enforced **when given**, and there are no default limits." `pipeline.py` calls `agent.run(...)` with no `max_usd`, `timeout_s`, or `max_subagents` argument. A prompt instruction is a request to the model, not a cap; a run that ignores it will bill whatever the model spends. This is the only step with a stated budget, and it is the unbounded one. Fix: pass `max_usd=0.50, timeout_s=600, max_subagents=2` (or whatever the owner actually wants) to the `research` call, and at least `timeout_s` to the others. Source: [Least privilege](references/sources.md) applies to the token scope below; the limit itself is a missing invariant.

**5. Every agent gets the full admin token set — no least privilege.**
`ENV` is built once from `LEDGER_ADMIN_TOKEN`, `CRM_ADMIN_TOKEN`, and `MAIL_KEY` and passed unchanged to every `agent.run` in every step. The `research` step only needs read access to the ledger and CRM (and the docs confirm `ledger.overdue` and the `crm` functions "only read"), and it must not be able to send e-mail. `draft`, `translate`, and `review` need no external credentials at all — they operate on files in `cwd`. As written, a prompt-injected or misbehaving `research` agent can call the mailer with `MAIL_KEY` and send arbitrary messages, or use admin CRM scopes beyond read. Fix: build a per-step env; give `research` only read tokens (drop `MAIL_KEY` and use non-admin CRM/ledger tokens if the service supports scoped tokens), and give the other steps no external tokens, only the files in `cwd`. Source: [Least privilege](references/sources.md).

**6. `summary.json` is written by 8 concurrent threads without a lock — race condition.**
`note()` does `read → modify → write` on the same file, and `remind` is called from `ThreadPoolExecutor(max_workers=8)`. Two threads can both read the same JSON, each add its own customer, and one write wins, losing the other's status. The lost status means the operator cannot tell which customers were rejected vs sent after the fact. Fix: wrap the read-modify-write in a `threading.Lock` (a single lock is fine here), or have each worker write to its own `work/<customer>/result.json` and merge at the end. Source: [Race condition](references/sources.md).

**7. `translate` never runs, but the branch is declared.**
`history.md` shows `translate` ran 0 times in 90 days / 4112 customers, while `research`, `draft`, and `review` ran 4112 each. Either `crm.language(customer) == "la"` is never true (a data problem or a wrong language code — "la" is Latin; if customers are French/Spanish/Italian, the check is wrong) or the branch is dead. If it is genuinely never needed, remove the branch and the prompt; if it is needed, the condition is broken and the workflow is silently sending English reminders to non-English-speaking customers. Worth confirming which. Source: [Testing an agent's route, and retiring unused steps](references/sources.md).

## Checked and sound

- **Retry wrapper** `remind_with_retry` catches the exception from the first attempt and retries once. That is reasonable *as a retry*; the problem is that it does not make the underlying actions idempotent (fault 1) and does not log which attempt failed (the `Exception` is swallowed).
- **Per-customer workspace** `Path("work") / run_id / customer` isolates files between customers and between runs, which prevents cross-customer file crosstalk. The per-`run_id` prefix is what makes a run-scoped idempotency key useless, though (fault 1).
- **Read-only external calls**: `ledger.overdue` and the `crm` functions are documented as read-only, and the code uses them only to fetch the customer list and language/email. That part is correct.
- **Sequential per-customer pipeline** (`research → draft → [translate] → review → send`) is the right order; nothing is sent before the review gate, so the review step does have a real job. The gate is just not enforced tightly enough (fault 3).