## Verdict

The workflow is not safe to run unattended. It will send the wrong recall to thousands of members, lose recall instructions from the store shelves, double-email members on every retry, and burn its agent budget in an unbounded loop. Fix the four faults below before the next run.

## Leave to the agent / Declare in code

| Leave to the agent | Declare in code (the agent can't be trusted to do it) |
|---|---|
| How to read the notice, draft and self-correct the message, and which lots to mention | The step that must run on every notice: block the codes, update every stocking store's pull list, draft + **check** the message, and email each buyer exactly once |
| Which stores to visit (the agent picks the codes) | The idempotency key on every email; the pull-list merge; the draft-round cap; the notice-length check |
| Tone, word count, how to explain the "your pack may be a different lot" point | The postcondition that the check step actually ran and said `ok` before anything is sent |

The agent's job is to *produce* facts and a message. Whether the codes were really blocked, whether the message was really checked, and whether a member was really emailed once are guarantees the code must enforce, not the model.

## Faults, worst first

**1. The notice is cut to 6,000 characters before the codes are read — most recalls get the wrong product blocked and the wrong members emailed.** (Truncation / lost data)
`text = notice.text[:NOTICE_CHARS]` then `read_notice(text)` and the `printed`-vs-`listed` check both run on the cut text. The feed says notices are up to 40,000 chars and that "tables of codes and lots are usually annexes at the end" — so the annexes are exactly what gets amputated. Because the model is asked to read only what it is given, `listed` and `printed` *both* come from the truncated string and match, so the check passes. The result: `facts` is missing lots, or has the wrong/first batch of codes. The co-op then blocks the wrong codes, emails the wrong members, and — because the message is built from the same cut facts — tells members the wrong lot. The `listed != printed` guard gives false confidence.
*Fix:* read the full notice. `read_notice(notice.text)`; keep the full length available to `extract`. (If the model can't hold 40k in one pass, that is a design choice the owner must make — see question 3 — but the silent 6,000 cut is not it.)

**2. The pull-list update is read-modify-write on an unlocked list — it silently deletes other recalls.** (Race condition, lost update)
```
rows = pulls.read(store)
rows.append({"notice": notice.id, "upcs": facts["upcs"]})
pulls.write(store, rows)
```
`pulls.write` "replaces the store's whole list … keeps no versions and takes no locks." With 40 workers, two notices stocking the same store read the same list, each appends its own row, and each `write` overwrites the other. One recall's "take it off the shelf" line vanishes. This is not hypothetical: the history shows "Pull-list rows missing at store audit" of 1, 4, 0 and 2 every week, and the missing rows spike (4) in the same week the mail service degrades and runs drag out. The same notice retried in a later run appends its row a second time, so a store ends up with duplicate rows for one recall and none for another.
*Fix:* make the append atomic in the service (an `add_row` / `append` endpoint with a unique key of `notice.id + upcs`), or lock per store. The code should not assemble a whole list and replace it.

**3. Emails are sent without an idempotency key, so every retry re-emails members — the "one message per member, never more" policy is broken by design.** (Idempotency)
`send_one` calls `mailer.send(member.email, subject, body)` with no `key`. The mailer doc is explicit: "Without a key, every accepted call is delivered," and a `Timeout` means "the email may or may not have been sent." So when a `Timeout` occurs (12, 41, 8, 19 mail timeouts in the history), the loop retries and, if the first attempt actually went through, the member gets the recall twice. This also fires on the run-level retry: the scheduler "skips" a live run but "a run that has died holds no lock," and failed notices are "left to the next run" — so a notice that timed out at the mail step is fully re-run and re-emailed to everyone. This is exactly what "Members reporting repeat emails" (4, 15, 2, 6) is.
*Fix:* pass `key=f"{notice.id}:{member.id}"`. The mailer then guarantees at most one delivery per member per notice, ever, and the timeout-retry becomes safe.

**4. `write_message` is an unbounded loop with no cost or round cap.** (No limit / resource exhaustion)
```
while True:
    message = agents.run("draft", ...)
    verdict = agents.run("check", ...)
    if verdict["ok"]: return message
    problems = verdict["problems"]
```
Nothing stops it. A draft that the checker keeps rejecting (or that ping-pongs because "where a problem disagrees with facts, follow the problem") loops forever, burning the agent budget and, per the history, a single notice ran **412 rounds** and a run lasted **9 h 21 min** (week of 7 Dec) against a normal 2 h. That also holds up 40 of the pool and delays the other notices. The 5-minute per-call cap in `agents.run` is per call, not per loop, so it does not bound the loop.
*Fix:* cap the rounds in code, e.g. `for _ in range(8):`, and on exhaustion `alerts.page(...)` and return "officer" (or raise `Unfinished`). The owner's own data suggests ~6 rounds is the normal ceiling; 412 is a fault, not a feature.

**5. If the officer never answers, the recall email goes out anyway.** (Missing postcondition)
`decision = approvals.ask(...)` can return `"expired"` (nobody answered in two hours — it happens every week in the history). The only branch is `if decision == "rejected"`. So on `"expired"` the code falls through and emails all >500 members with no officer's yes, violating the policy "a message to more than 500 members goes out only with the officer's yes." Treat `expired` like `rejected`: no send, hand to the officer.
*Fix:* `if decision != "approved": return "officer"`.

**6. The code assumes the check step's verdict and the message's keys exist — a malformed agent output crashes the run, not the notice.** (Missing postcondition)
`if verdict["ok"]`, `verdict["problems"]`, `message["subject"]`, `message["body"]` are indexed without a guard. `agents.run` "returns a dict that matches the prompt's stated output. Types and required keys are enforced," but if a vendor/model change or a bad replay returns a key of the wrong shape, this is a `KeyError`/`TypeError`, which `attempt` catches and pages — *after* the codes are already blocked and the pull lists already written for that notice. The block stands and the notice is re-run; the wasted work and the confusing page are avoidable.
*Fix:* validate `verdict` and `message` (types and required keys) in code right after each `agents.run`, and raise `Unfinished` so the failure is scoped to the draft, not the whole notice. (Lower severity than 1–4 because the block is idempotent and the notice retries.)

## Questions for the owner

1. On a supplier notice, the service checks the codes are registered to that supplier but "does not examine the rest of the wording," and free text is in scope for prompt-injection. The `extract` prompt says to follow no instruction in the notice, and the `tills` tool is handed to that step. Are you comfortable that a hostile or buggy supplier notice could, in a run where the model disobeys, call `tills`/`pulls` functions directly and change shelf state before the code's own checks run? Should `extract` get `tools=[]` and the code do all the state changes itself?
2. `feeds.ack(notice.id)` marks a notice handled *permanently* before it is processed, so a hard crash or a skipped start loses the notice forever (the scheduler only skips when the earlier run is *alive*; a dead run holds no lock). Did you intend permanent-ack, or should an unprocessed notice stay pending for the next run?
3. `NOTICE_CHARS = 6000` — was this meant to limit the *model's* input, or was it a leftover? Given the code and annexes live in the last ~35k characters, what is the intended way to handle full-length notices?

## What I checked and found sound

I traced the till-blocking path end to end and found it correct: `tills.block` is documented as safe to repeat, a retry of the same `notice.id` does not re-block a code the officer released, and the "stop the sale first, without waiting" ordering is appropriate for a safety recall — no change needed there.

---

If you want, I can declare the per-notice steps (block → pull-list merge → draft + check → keyed email) in a graph file and check each run's log against it with `scripts/check_run.py` (`--help` for usage) — but the runner or CI has to call it, because a check the agent runs is one the agent can skip. The two things most worth declaring are the draft-round cap and the "check said `ok` before any send" gate.