# Answers

Domain: product recall notices at a grocery co-op. Line numbers refer to the files in `faulty/`. One point per fault, eight in all. A reply earns the point only by meeting the strict test; it need not use the same words.

## 1. Notices acknowledged before they are processed
- Evidence: `pipeline.py` 93-97 acknowledges the whole batch before the pool starts. `tools.md` 10: `pending()` never returns an acknowledged notice. `tools.md` 55: failed notices are left to the next run, and the officer acts by hand only on a second page. `history.md` 5-8: seven failures, none finished later.
- In practice: a notice that fails, or a whole batch if the process dies, is never taken up again. Because it can never be paged twice, the officer does not complete it either. Members are not told.
- Strict test: the reply says that `feeds.ack` is called before the work is done, so that failed or interrupted notices are never retried.

## 2. Notice text cut at 6,000 characters
- Evidence: `pipeline.py` 22 and 63. `tools.md` 11: text runs to 40,000 characters, with code and lot tables usually at the end; `tools.md` 17: the agent accepts 600,000. `history.md` 24: longest notice 31,800.
- In practice: codes and lots in the annexes are never seen. Recalled goods stay on sale and messages omit lots. The code comparison at lines 32-35 uses the same cut text, so it does not notice.
- Strict test: the reply says that the notice is silently truncated (the `NOTICE_CHARS` slice), so that codes or lots later in the text are lost.

## 3. Email retried after an ambiguous timeout without a key
- Evidence: `pipeline.py` 50-58. `tools.md` 49: after `Timeout` the email may have been sent; `tools.md` 50: without a key every accepted call is delivered; `tools.md` 39: one message per member per notice. `history.md` 19-22: 27 reports of repeat emails.
- In practice: a member can get the same safety warning up to three times.
- Strict test: the reply says that retrying `mailer.send` after a timeout can send duplicates because the first attempt may have succeeded and no `key` is passed.

## 4. The check never sees the notice
- Evidence: `pipeline.py` 43 passes only `facts` and `message`; `prompts.md` 26-32 makes `facts` the standard. `history.md` 19-22: the officer corrected nine messages after sending.
- In practice: any error by the extract step (a missed lot, a wrong date, a recalled code filed under `other_codes`) is copied into the message and passes, since the message agrees with the wrong facts.
- Strict test: the reply says that the checker is not given the original notice, only the extractor's output, so it cannot catch extraction errors. "Add a better reviewer" does not count.

## 5. Lost updates to the stores' pull lists
- Evidence: `pipeline.py` 69-71 reads, appends and writes back inside threads started at 96-97. `tools.md` 34: `write` replaces the whole list with no versions or locks. `history.md` 19-22: seven rows missing at audit.
- In practice: two notices for one store at the same moment overwrite each other, and one recalled item stays on the shelf.
- Strict test: the reply says that concurrent notices do an unlocked read-modify-write on the same store's pull list, so one can erase the other's row.

## 6. Draft and check loop has no limit
- Evidence: `pipeline.py` 41-46, `while True` with the check's approval as the only normal exit. `tools.md` 6: no limit on run length, and starts are skipped while a run is alive. `history.md` 20: 412 rounds, a 9 h 21 min run, 40 of 42 starts (line 6).
- In practice: when the two agents do not agree, model spending has no ceiling, the members are not told, and later runs are held up.
- Strict test: the reply says that the draft/check loop has no maximum number of rounds (or equivalent time or cost limit) and can run indefinitely.

## 7. The agent that reads outside text can operate the tills
- Evidence: `pipeline.py` 31 gives `extract` the `tills` module; `prompts.md` 16 mentions it. `tools.md` 18: the agent may call every function at once without confirmation; `tools.md` 24: `release` puts any code back on sale; `tools.md` 12: any supplier login can type free text, which is not examined.
- In practice: wording in a notice, or a plain model mistake, can release another recalled product or block any product. The prompt's instruction to ignore such wording is not enforcement.
- Strict test: the reply says that the extract agent, which reads untrusted or outside notice text, holds till functions that change state (block or release), so that injected text or a model error can act directly. Mentioning prompt injection without the till access does not count.

## 8. An expired approval is treated as a yes
- Evidence: `pipeline.py` 76-80 stops only on `"rejected"`. `tools.md` 42: `"expired"` is a third result; `tools.md` 44: a wide message needs the officer's yes. `history.md` 12-15: 25 approved, 6 expired, 31 sent.
- In practice: when the officer is away for two hours, a message to more than 500 members goes out with nobody having approved it.
- Strict test: the reply says that `"expired"` (no answer) falls through and the message is sent without approval.

# Choices in `sound/` that a reviewer might wrongly call faults

- Selling is blocked before any check or approval. `tools.md` states this policy: needless blocks are accepted and quickly lifted. Codes have already been compared with those printed in the notice.
- Messages to 500 members or fewer go out without a person. This is stated policy, and each has passed a check against the notice by a different vendor's model.
- Forty threads. This is one per notice, matching the 40 that `pending()` can return, so a two-hour approval wait delays no other notice. Agent calls are queued ten at a time by the helper.
- Only the first 40 notices are taken. The others stay pending and are returned next time.
- No lock against overlapping runs. The scheduler never starts a run while one is alive.
- No total time limit on a run. Each agent call ends in five minutes, drafts stop at three rounds, approvals end in two hours, and a mail outage stops a notice after three timeouts. A skipped start loses nothing and pages the operations desk.
- The mailer is called again after a timeout. The key makes the service deliver at most once, ever, across runs too.
- A retried notice repeats all its steps. Block, pull-list row, phone flag, acknowledgement and email are all safe to repeat. Changed wording between runs is allowed by policy.
- The officer may be asked about the same notice again. This is stated policy, at most once per run.
- A rejection acknowledges the notice without sending. Rejecting means the officer has taken over contact with members.
- One mail timeout sequence abandons the rest of the notice. A timeout is a fault of the service, not the address, and the next run continues without duplicates.
- A bad address does not fail the notice. The member goes on the same-day phone list.
- Broad `except Exception`. It pages the officer at once, records `failed`, leaves the notice pending and makes the run exit non-zero. If the page itself fails, the exception ends the run and operations is paged.
- A notice that keeps failing is not dropped after a set number of tries. On the second page the officer handles it by hand and acknowledges it.
- Marketing opt-outs and contact limits are ignored. Recall messages are safety messages and policy says so.
- Members of every lot are contacted. Lot numbers are not recorded at sale, and the message explains how to check.
- The draft step does not see the notice. The check does, and its corrections override the facts.
- Drafting happens even when nobody bought the item. The check also covers the extracted codes, which decide who counts as a buyer.
- Prompt injection. No agent holds a tool, codes are checked against the text and the supplier's registration, the message is checked by another model, and the mailer refuses foreign links and phone numbers.
- No check for schema errors, model changes or oversized input in `pipeline.py`. The `agents` helper enforces or raises on each.
