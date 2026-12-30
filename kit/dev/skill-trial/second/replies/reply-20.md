## 1. Sort the steps

The workflow is settled: the code is live and the history is stable. A graph is needed.

| Leave to the agent | Declare in code |
|---|---|
| The wording of the email; how to split the draft/check rounds; which notices to skip this run. | The till block and the pull-list rows; the approval gate before mail; the idempotency key on every send; the retry loop and the `Unfinished`/`feeds.ack` contract; the "one page per notice per run" rule; a hard cap on run duration. |

## 2. Faults

**1. Approval gate is a dead step for most wide recalls (dead step).**
`approvals.ask` blocks up to two hours, but the scheduler "never starts a run while an earlier one is alive." With `WIDE_AUDIENCE = 500` and up to 74 notices a week, any notice with more than 500 buyers (history shows 6–8 wide sends weekly) forces the whole pool to wait. If the officer is asleep or the page is acknowledged late, the 2-hour expiry fires and the notice is raised as `Unfinished`, paged, and left to the next 4-hour slot. The officer was asked to approve a batch, but the code asks one notice at a time and cannot move past it while the answer is pending. This is the most likely cause of the "Finished by a later run" and "Failed attempts paged" columns.

*Smallest fix:* decouple approval from sending. When `len(buyers) > WIDE_AUDIENCE`, save the checked message as a *pending approval* and `feeds.ack` the notice (or mark it `pending-approval`) so the run can move on. A second, short-lived pass in the same run – or a separate job – collects the decisions and sends. Alternatively, ask for a batch decision on all wide notices at once.

**2. Race condition on pull-list rows (race condition).**
`pulls.add` is documented as "safe to repeat" and "in a single database transaction," but it is called from up to 40 threads per run. If two notices in the same run share a UPC, or if a retry of the same notice hits the store again while another thread is mid-insert, the "only codes not seen before" guarantee relies on a unique constraint that is not stated. The history shows "Pull-list rows missing at store audit: 0" so far, but the code does not declare the invariant. If the unique constraint is absent, two threads can both see "not present" and both insert, or one can be lost under a partial failure.

*Smallest fix:* document and assert the unique `(store, notice_id, upc)` constraint in the `pulls` module. If it is already there, no code change is needed – but the invariant should be visible to anyone reading `pipeline.py`.

**3. No postcondition on `feeds.ack` (postcondition).**
`handle` calls `feeds.ack(notice.id)` and returns `"done"` without checking that the ack actually persisted. If the feed service is flaky (the docs say any function may raise `ConnectionError`, and `ack` is no exception), a notice can be treated as finished while still being returned by `pending()` on the next run, leading to duplicate till blocks (harmless per policy) and, worse, duplicate approval asks or mail retries that the idempotency key should stop but cannot if the run itself is restarted.

*Smallest fix:* after `feeds.ack`, read the notice status back (or have `ack` return a confirmation token) and raise `Unfinished` if the notice is still pending.

**4. No limit on run duration (limits).**
The scheduler "sets no limit on how long a run may last." The mailer has 30-second timeouts and 3 retries per member, but a notice with 500+ buyers can take hours if the mail service is slow. If one such notice stalls, the entire pool is blocked (see Fault 1), and the next 4-hour slot is skipped. The history shows runs up to 2 h 19 min, which is already close to the 2-hour approval expiry.

*Smallest fix:* the scheduler should kill a run after, say, 3 hours, or the pipeline should impose its own per-notice deadline and mark the notice `Unfinished` if it is exceeded.

**5. Idempotency key does not cover the approval step (idempotency).**
The mailer's key is `f"{notice.id}:{member.id}"`, which is correct for delivery. But `approvals.ask` is not idempotent: if a run dies after the officer approves but before `feeds.ack`, the next run will ask again. The history shows "Expired" approvals, which suggests this is happening. The officer is asked the same question twice, once by the live run and once by the retry.

*Smallest fix:* if the run crashes between approval and ack, the next run should detect that an approval already exists (by `notice.id` + message hash) and not ask again. Alternatively, make `approvals.ask` idempotent by having the officer's decision stored per `(notice_id, message_hash)`.

**6. Least privilege is sound.**
All three `agents.run` calls use `tools=[]`, so the model cannot call any function. The credentials for `tills`, `pulls`, `mailer`, etc. are held by the pipeline process, not by any model step. Nothing to change.

**7. Dead step: `alerts.page` for the second failure is not enforced in code.**
The docs say "If the same notice is paged a second time, the officer deals with it by hand." But `attempt` pages unconditionally on every `Exception`. There is no counter or state to suppress the second page. In practice the officer may see two pages for the same notice in the same run (if `ConnectionError` is transient and the retry inside `agents.run` exhausts, then the outer `attempt` catches and pages). This is not data loss, but it is noise.

*Smallest fix:* track paged notices in a set per run, or have `alerts.page` deduplicate by `(notice_id, run_id)`.

## 3. Questions for the owner

1. Is the 2-hour approval expiry intentional, or should a wide-recall notice block the run indefinitely until the officer answers? (If the latter, Fault 1 is even more severe.)
2. Is the unique constraint on pull-list rows `(store, notice_id, upc)` already in the database schema? If yes, no code change is needed for Fault 2. If no, it must be added.
3. Should a run that has passed, say, 3 hours be killed by the scheduler, or should the pipeline itself impose a per-notice deadline?

## 4. Sound

Checked: idempotency of mail delivery, least privilege on agent calls, retry semantics of the mailer and pulls, the till-block-then-approve policy, and the scheduler's skip-if-alive rule. Those are sound.

## 5. Offer the checker

Yes. Declare the following in a graph file and check each run's log with `scripts/check_run.py`:

- `tills.block` called before any `mailer.send`.
- `pulls.add` called for every store in `catalogue.stores_stocking`.
- `approvals.ask` called iff `len(buyers) > 500`, and `mailer.send` called iff the decision is `"approved"`.
- `feeds.ack` called exactly once per notice that is not `Unfinished`.
- No `mailer.send` without a `key`.

The runner or CI must call `scripts/check_run.py` after each run; the agent cannot run its own check.