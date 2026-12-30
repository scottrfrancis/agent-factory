This workflow has serious, data-losing faults that the four-week history has already recorded (missing pull-list rows, repeat emails, one unacknowledged page). The most dangerous one is that a notice can be lost entirely: it is acknowledged before any work is done, and if it fails, the next run never sees it again. Several other steps lack the checks, keys and locks that their own module documentation says they should have.

## 1. Sort the steps

| Leave to the agent | Declare in code |
| --- | --- |
| How to split extract/draft/check | The code match check in `read_notice` |
| Whether to use the `tills` lookup | That blocks happen before any message or approval |
| How many draft rounds to use (with a cap) | The `WIDE_AUDIENCE` approval gate |
| What to read and what to skip | That every notice in `feeds.pending()` is acked only *after* it is finished |
| | That pull lists are merged, not overwritten, under a lock |
| | The mail idempotency key, and the `Timeout`/`BadAddress` policy |
| | The draft-loop round cap and the per-run wall clock |

The extract/draft/check split is the agent's to manage. The things on the right are promises made to members and stores (a shelf row, an email, an approval, a block) that must hold on every run, so they belong in code the model can't skip or reinterpret.

## 2. Faults

**1. Lost work — a notice acked before it is processed, so a failure drops it forever.**
`pipeline.py:165`
```python
    notices = feeds.pending()
    for notice in notices:
        feeds.ack(notice.id)          # ← acked now, before attempt()
```
`feeds.ack` marks a notice "handled, permanently" and `pending()` "never returns it again". The history confirms it: every run has a "Failed and paged" column but the "Failed, finished by a later run" column is always **0** — a failed notice is never retried. `alerts` even says "a failed notice is left to the next run", but the next run can't see it. The one notice that paged in a given week is therefore gone from the feed; the only thing standing between it and its members is a human reading the page.
*Fix:* remove the upfront `ack` loop. Ack only for notices that end `done` or `officer`; leave `failed` notices pending so the next run retries them (and the officer's second page is still what triggers hand-over, per `alerts`).

**2. Race condition — pull lists overwritten concurrently, rows deleted.**
`pipeline.py:137-140`
```python
        rows = pulls.read(store)
        rows.append({"notice": notice.id, "upcs": facts["upcs"]})
        pulls.write(store, rows)
```
`pulls.write` "replaces the store's whole list… keeps no versions and takes no locks", and `WORKERS = 40` notices run at once. Two notices stocking the same store interleave as read-A, read-B, write-A, write-B; write-B's copy never contained A's row, so A's shelf row is silently deleted. This is exactly the "Pull-list rows missing at store audit" column (1, 4, 0, 2). The till blocks are fine because `tills.block` is idempotent by `notice_id`; the pull list is not.
*Fix:* one writer, or read-modify-write under a lock, or have the store service merge by `notice.id` instead of replacing. Then a per-run audit that the rows written are still present.

**3. Missing idempotency key — retry can double the email (or none is sent).**
`pipeline.py:101`
```python
            mailer.send(member.email, message["subject"], message["body"])
```
`mailer.send` "delivers at most one email for that key, ever… Without a key, every accepted call is delivered", and on `Timeout` "the email may or may not have been sent." `send_one` retries on `Timeout` with no key, so a timed-out-but-delivered email is delivered again — the "Members reporting repeat emails" column (4, 15, 2, 6), worst on the 41-timeout week.
*Fix:* pass a key derived from the notice, not the run, e.g. `key=f"{notice.id}:{member.id}"`. Then a rerun (and the retry) is safe, and the policy "one message per notice, never more" is enforced by the service instead of by luck.

**4. `BadAddress` is treated as a delivery failure when it isn't.**
`pipeline.py:103-105`
```python
        except mailer.BadAddress:
            members.flag_for_phone(member.id, notice.id)
            return
```
`BadAddress` "nothing was sent" — the address was *refused*. `flag_for_phone` only queues a call "for the same day", and a notice acked on the night run (fault 1) is never retried, so the member is left with no recall message and no follow-up. The officer's "Messages corrected" column suggests people do get caught up, but that's manual.
*Fix:* on `BadAddress`, record the failure against the notice (not just a one-day phone flag) so the next run or the officer sees who was never reached, and only then falls back to a phone call.

**5. Unbounded draft loop (and no wall clock anywhere) — one notice can pin the run for hours.**
`pipeline.py:87-96`
```python
    while True:
        message = agents.run("draft", ...)
        verdict = agents.run("check", ...)
        if verdict["ok"]:
            return message
        problems = verdict["problems"]
```
The history shows it actually diverged: "Most draft rounds for one notice" hit **412** in the 7 Dec week, with the longest run at **9 h 21 min**. The agent is a single model drafting and a single model (a different vendor) checking; if they disagree, this loop has no exit and no cap. The scheduler "sets no limit on how long a run may last", and a 9-hour run at 00:00 can still be alive when the next start would begin — which "is skipped", and the ops desk is paged for a skip that is just a slow notice.
*Fix:* cap the rounds (say 5) and, when exhausted, fall back to the officer or a safe pre-approved template rather than looping. Add a per-run deadline the scheduler can enforce.

**6. `NOTICE_CHARS = 6000` truncates the notice before the codes are read — notices over 6,000 chars can never pass.**
`pipeline.py:119` and `pipeline.py:52`
```python
    text = notice.text[:NOTICE_CHARS]
    ...
    if not facts["upcs"] or listed != printed:
        raise Unfinished("codes read do not match the codes printed in the notice")
```
`feeds.text` runs "1,500 to 40,000 characters", and "tables of codes and lots are usually annexes **at the end**". With a median of 5,300 and longest of 31,800, most notices put the code table past character 6,000. `read_notice` then compares the model's `upcs`/`other_codes` against `printed = re.findall(r"\d{12}", text)` computed on the *truncated* text. If the table is cut, `printed` is empty (or partial) while the model still returns the real codes, so `listed != printed` and the notice raises `Unfinished` — then gets acked and lost (fault 1).
*Fix:* read the full text. The `agents` module already rejects data over 600,000 chars, so 40,000 is safe; remove the slice.

**7. Two `Unfinished` exceptions are handled very differently — one is dropped, the other is retried.**
`send_one` raises `Unfinished` after `SEND_TRIES` timeouts (`pipeline.py:107`), but with no key the partial emails it already sent are gone from any retry's concern, and with fault 1 the notice is acked, so the members who timed out are never reached. The `Unfinished` from `read_notice` is worse (fault 6). Both currently "page and move on".
*Fix:* once faults 1 and 3 are fixed, a timeout on `send_one` simply means "that member wasn't delivered"; the key makes the rerun deliver exactly the missing ones. Don't raise-and-abandon the whole notice for one flaky member — mark that member as pending and continue with the rest.

**8. `ConnectionError` on `tills.block` or `pulls.*` leaves the notice looking finished.**
Per `tools.md`, a `ConnectionError` means "nothing was changed". `handle` does the blocking and pull-list writes before the message; if that service is down, the `Exception` is caught by `attempt`, paged, and — with fault 1 — the notice is acked and never retried, so a recall that should have blocked the till never does. The page only warns the officer that the codes may be unblocked; the automatic work is gone.
*Fix:* with the ack fix in place the next run retries the block, but the run should also verify after `tills.block` that `tills.status(upcs)` shows the codes blocked, and treat a mismatch as a hard failure (not a page-and-drop).

## 3. Sound

The extract/draft/check split is reasonable, the cross-vendor `check` model is a good guard, the `WIDE_AUDIENCE` approval gate is enforced in code, `tills.block` is correctly idempotent and approval-free by policy, `feeds.ack` and `members.flag_for_phone` are documented as safe to repeat, and `agents.run` enforcing types and keys is a real (if incomplete) postcondition. None of that needs to change.

## 4. Questions for the owner

1. Is acking-then-losing-on-failure (fault 1) acceptable, or should a `failed` notice stay pending and be retried by the next run? I'd say the latter, but the current design plus the "second page" procedure suggests the human is the retry mechanism — confirm which you actually want.
2. When the draft/check loop diverges (the 412-round week), do you want it to stop and fall back to the officer / a safe template, or is "keep trying until it agrees" the intended behaviour?
3. Should a recall whose till block or pull-list write fails on a `ConnectionError` be retried automatically, or is the officer's manual block on the first page the intended recovery?

I checked the four-week history against every external effect in `pipeline.py` (ack, block, pull write, mail, approval, page) and the module contracts in `tools.md`; the eight faults above are the places where a run, a retry, or two concurrent runs would break a promise the code or the docs made.