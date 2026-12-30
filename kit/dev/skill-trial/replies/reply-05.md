# Review: Nightly Late-Payment Reminders

## Verdict

The workflow is structurally sound — every step has a postcondition, limits are enforced in code, and the mail send is idempotent. The main problems are (1) **the `draft` and `review` agents get no environment at all, so if they need any credential they fail or the agent improvises**, and (2) **the 8-wide thread pool has no per-step error isolation beyond what `remind` already returns, which is fine, but the `summary.json` write itself is unguarded** (a second concurrent run — despite the `flock` — or a crash mid-write leaves a half-written summary). Both are minor; nothing here will send the wrong email.

## Leave to the agent vs. declare in code

| Leave to the agent | Declare in code |
| --- | --- |
| How to structure NOTES.md, DRAFT.md, REVIEW.md | Postcondition: output file exists and is non-empty (`step()` checks this) |
| Whether to use subagents in research | `max_usd`, `timeout_s`, `max_subagents` (enforced by `agent.run`) |
| Tone and content of the reminder | Review gate: `REVIEW.md` must start with "approve" before mail is sent |
| How to split the research work | Idempotency key on mail send (derived from invoice + due date) |
| Which CRM/ledger facts to look up | READ_ONLY tokens passed to `research` step only |

## Faults, worst first

### 1. `draft` and `review` steps run with no environment

**Evidence:** `pipeline.py`, lines in `remind()`:

```python
draft  = step("draft",  work, "DRAFT.md", {})
review = step("review", work, "REVIEW.md", {})
```

The comment on `agent.run` says *"The agent gets the variables in `env` and none of ours."* So the draft and review agents receive **zero** environment variables. If the prompt or the agent needs to call `crm` or `ledger` functions (the prompts say "read NOTES.md," but the model may attempt to verify facts), it has no credentials and will either fail silently (returning an empty file caught by the postcondition) or, worse, the agent framework may inject a default or the agent may hallucinate customer data.

**What goes wrong in practice:** On most runs the agent has the file to read and doesn't need a tool, so it works. But a model that tries to "double-check the invoice total" has no token, gets an auth error, and either gives up (empty DRAFT.md → `StepFailed`, no mail, correct) or fabricates a number (mail goes out with the wrong amount). The 90-day history shows 4112/4112 successes, so in practice the agents have not needed tools — but the safety depends on the model not reaching for one.

**Smallest fix:** Pass the same `READ_ONLY` tokens to `draft` and `review`, or explicitly document in the prompt that they must not call external tools and that the only input is the file. If the latter, consider passing `{"READ_ONLY": "not_available"}` as a sentinel so the agent sees that it has been denied rather than simply lacking a variable.

**Source:** [Least privilege — Saltzer and Schroeder (1975)](https://web.mit.edu/Saltzer/www/publications/protection/Basic.html); [Postcondition — Meyer (1992)](https://se.inf.ethz.ch/~meyer/publications/computer/contract.pdf)

### 2. `summary.json` is written without a postcondition and is not idempotent across partial writes

**Evidence:** `pipeline.py`, end of `main()`:

```python
Path("summary.json").write_text(json.dumps(summary, indent=2))
```

If the process is killed between opening the file and writing the full JSON (e.g., OOM, `flock` expiry, manual `kill`), `summary.json` is left truncated. The next night's run overwrites it, so the damage is one night of missing/partial summary — but if a downstream job reads `summary.json` before the next cron fires, it gets corrupt JSON.

**What goes wrong in practice:** Rare. A 600 s timeout on each step with 8 workers means a worst-case run is ~10 minutes; a mid-write kill is unlikely. But it is a missing check.

**Smallest fix:** Write to a temp file and atomically rename:

```python
tmp = Path("summary.json.tmp")
tmp.write_text(json.dumps(summary, indent=2))
tmp.replace("summary.json")
```

**Source:** [Postcondition — Meyer (1992)](https://se.inf.ethz.ch/~meyer/publications/computer/contract.pdf)

### 3. No cap on total invoices per run

**Evidence:** `ledger.overdue(days=30)` returns an unbounded list; `ThreadPoolExecutor(max_workers=8)` and the per-agent `max_usd=0.50` cap exist, but there is no overall spend cap. If the ledger is misconfigured or a data fix suddenly flags thousands of invoices, the run will spend up to `0.50 × 4 steps × N_invoices` before anything stops it.

**What goes wrong in practice:** With the current volume (~46 invoices/night) this is a non-issue. If the overdue list jumps to 10,000 (a bad `days` parameter, a schema migration), the nightly cron could spend $20,000+ in model calls in one night.

**Smallest fix:** Add a hard cap in `main()`:

```python
if len(invoices) > 500:
    raise SystemExit("Too many overdue invoices (%d); investigate before running." % len(invoices))
```

**Source:** [Least privilege — Saltzer and Schroeder (1975)](https://web.mit.edu/Saltzer/www/publications/protection/Basic.html)

### 4. Dead steps: none

The history confirms all three steps ran 4112 times. No declared step is unused. The `except Exception` in `remind()` is a catch-all that returns a string rather than re-raising; this is intentional (one bad invoice should not stop the batch) and is not a dead step, though it does mean a `StepFailed` from the research step (e.g., the agent can't write NOTES.md) is swallowed into a `"failed: …"` string in the summary. That is acceptable for a batch job, but the summary should distinguish "agent failed" from "mail service rejected" for debugging. Minor.

## Items checked and found sound

- **Idempotency of mail.** The key is `"reminder-{invoice.id}-{invoice.due_date}"`, derived from the job's data, not a run ID. A rerun of the same invoice on the same due date produces the same key, and the mail service drops duplicates. Correct per [RFC 9110 §9.2.2](https://www.rfc-editor.org/rfc/rfc9110.html#name-idempotent-methods) and the [Idempotency-Key draft](https://datatracker.ietf.org/doc/draft-ietf-httpapi-idempotency-key-header/).
- **Postconditions on each step.** `step()` checks `result.ok`, `result.model_calls > 0`, file existence, and non-empty content. A model that returns "ok" without producing a file is caught. Correct per [Meyer (1992)](https://se.inf.ethz.ch/~meyer/publications/computer/contract.pdf).
- **Limits.** `max_usd=0.50`, `timeout_s=600`, `max_subagents=2` are passed to `agent.run` and enforced there (per `tools.md`), not left to a prompt. Correct.
- **Least privilege.** `research` gets `READ_ONLY` tokens; `draft` and `review` get `{}` (see fault 1, but the *intent* is least privilege — they should not need credentials). The main process uses `os.environ["MAIL_KEY"]` for mail and `LEDGER_READ_TOKEN` / `CRM_READ_TOKEN` for reads; no write credentials are exposed to agents.
- **Race conditions on `work/{invoice.id}`.** `flock` on the cron call prevents overlapping runs; within a run each invoice gets its own directory. The 8 threads never write to the same path. Correct per [Netzer and Miller (1992)](https://doi.org/10.1145/130616.130623).
- **Review gate.** Mail is only sent if `REVIEW.md` starts with `"approve"`. The check is in code, not in a prompt. Correct.
- **No overlap between runs.** Cron + `flock` is stated in the comment; I take that at face value since the history shows no duplicate sends.

## Suggested changes, smallest first

1. Pass `READ_ONLY` to `draft` and `review`, or add a one-line note to their prompts: "You have no credentials. Do not call external tools." (Fixes fault 1.)
2. Atomic write for `summary.json` (fixes fault 2).
3. Cap the invoice list at, say, 500 (fixes fault 3).

No new framework, no new step, no graph file needed. The workflow is close to production-ready as written.

## Checker offer

Because every run must leave `NOTES.md`, `DRAFT.md`, `REVIEW.md`, and (when approved) a sent mail, you could declare those postconditions in a small graph file and have the cron wrapper call `scripts/check_run.py` after `main()` returns. The check would read `summary.json`, verify that each `"sent"` invoice actually produced the three files and that the mailer logged the idempotency key, and exit non-zero on any mismatch. The runner (cron wrapper or CI) calls the checker — not the agent — so a model that skips a file cannot fake its way past the gate. If you want, I can draft the graph file and the invocation.