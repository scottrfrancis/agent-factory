## Verdict

The workflow has three faults that would lose data, duplicate emails, or waste a night's run: the notice text is truncated before the codes are read, the mail step has no idempotency key so timeouts can double-send, and the pull-list writer is an unchecked read-modify-write that races with the 40 workers.

## Leave to the agent / declare in code

| Leave to the agent | Declare in code |
|---|---|
| Which facts to pull, how to draft and check the email, whether to inspect a code's till status | Code-match gate (`read_notice`), the >500-recipient approval, till block, pull-list write, fan-out send, page-on-fail |

The split is right; the faults are in how the declared steps are executed.

## Faults (worst first)

**1. Truncation drops the codes, so most notices fail at night — dead postcondition / loss of data**
`text = notice.text[:NOTICE_CHARS]` (`pipeline.py`) cuts the notice to 6,000 characters, but `feeds` says the code/lot tables are "usually annexes at the end" and notices run to 40,000 characters. `read_notice` then checks `listed != printed` over the truncated text: the 12-digit codes that live in the cut-off tail are in `printed` but not `facts`, so it raises `Unfinished`. The history is the smoking gun — median notice length is 5,300 (just under the cut) and a spike in "failed and paged" (41 mail timeouts, longest run 9 h 21 min, 412 draft rounds) shows the pipeline has been churning on the long notices.
*Fix:* read the full `notice.text`; remove the `NOTICE_CHARS` slice. (If size is a concern, `feeds.text` is already bounded at 40,000.)

**2. Timeout can double-send — idempotency fault**
In `send_one` the loop catches `mailer.Timeout` and retries `mailer.send(member.email, …)` with `key=None`. `tools.md` says a timeout "the email may or may not have been sent" and that only a call *with* a key "is delivered at most one… ever." With no key, a retry after an ambiguous timeout sends a second copy. History: 15 members reported repeat emails in the worst week.
*Fix:* pass a stable key derived from the job, e.g. `key=f"{notice.id}:{member.id}"`. That makes every retry a no-op after first delivery and kills the repeat. (Do **not** use a run ID — it changes on every rerun and would re-send.) [Idempotency key]

**3. Pull-list write is a lost update under concurrency — race condition**
`handle` does `rows = pulls.read(store); rows.append(…); pulls.write(store, rows)`, and `pulls.write` "replaces the store's whole list… no versions and takes no locks." With 40 notices at once, two notices whose products are both stocked at the same store can interleave: each reads the same base list, appends its own row, and the second write overwrites the first. History: "Pull-list rows missing at store audit" is 1–4 a week.
*Fix:* make the write atomic (server-side append/merge) or serialize per store with one writer. Smallest change that works without a new service: route all `pulls` writes through a single worker/queue so only one thread touches a store's list at a time. [Race condition]

**4. 412-round draft/check loop with no bound — unbounded retry**
`write_message` is `while True:` with no cap. `check` is a different vendor's model, so a persistent disagreement (or a notice it can't reconcile) can spin — history shows 412 rounds and a 9 h 21 min run, which also blocks the scheduler (it "skips" the next start and pages the desk).
*Fix:* bound the loop (e.g. 10 rounds) and raise `Unfinished` so it pages and is retried next run instead of stalling the whole pool.

**5. `ack` before the work is done — data loss on a dead run**
`main` calls `feeds.ack(notice.id)` for every notice *before* submitting them, and `ack` "marks a notice as handled, permanently." If the process dies mid-run (it exits 1, but a crash is possible), `pending()` "never returns it again" — those notices are gone from the feed. The page says "a failed notice is left to the next run," which is only true if the process is alive.
*Fix:* ack each notice only after its `attempt` returns successfully (per-notice, in the completion path). This is the one item to confirm against intent, because the scheduler skips overlapping runs — but losing a recall notice to a crash is not acceptable, so the safe default is ack-after-success.

## Questions for the owner

1. **ack timing:** is `ack` before work intentional to avoid re-processing, or can it move to after a notice finishes cleanly? (A crashed run currently loses its notices from the feed.)
2. **Truncation:** was the 6,000-character cap meant to protect the model, and are we sure the regulator/supplier sources always put codes in the body rather than the end annexes? Either way the full text should be read.
3. **`extract` tools:** the `extract` step is handed `tools=["tills"]` but only "reads" the notice. Should it have till access, or was that a leftover? If not needed, drop it (least privilege).

## Sounded

Limits (40 workers, 3 send tries, 5-min agent timeout, 2 h approval window), the two-vendor `check` model, the `listed != printed` code gate, and the approval/reject/expiry policy all behave as documented and are not faults.