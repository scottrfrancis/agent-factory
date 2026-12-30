# Helper modules

Any function may raise `ConnectionError` if its service cannot be reached; in that case nothing was changed. The one exception is `mailer.send`, described below.

## Scheduler
Starts `pipeline.py` at 00:00, 04:00, 08:00, 12:00, 16:00 and 20:00. It never starts a run while an earlier one is alive; it skips that start. It sets no limit on how long a run may last. It pages the operations desk when a run exits non-zero, dies, or is skipped. A run that has died holds no lock.

## feeds
- `pending()` returns up to 40 notices that have not been acknowledged, oldest first. Any others stay pending for the next run. Each has `id` and `text`.
- `ack(notice_id)` marks a notice as handled, permanently. `pending()` never returns it again. Repeating it is harmless.
- `text` is the full wording, 1,500 to 40,000 characters. Tables of codes and lots are usually annexes at the end. Product codes are normalised to 12 digits, and no other number in the text has 12 digits. A notice that cannot be converted in full goes to the recall officer and is not returned.
- Sources are the food regulator and the supplier portal, where any supplier with a login can type free text. The service checks that every product code in a supplier's notice is registered to that supplier, and sends the notice to the officer if one is not. It does not examine the rest of the wording.
- The same recall from both sources is merged into one notice. An amended recall arrives as a new notice with a new id. Ended recalls are not in the feed; the officer releases those blocks by hand.

## agents
- `run(step, data, tools)` runs the prompt of that name from `prompts.md` with `data` as JSON and returns a dict that matches the prompt's stated output. Types and required keys are enforced.
- It retries internally. It raises `AgentError` if there is no valid output within five minutes in all, or if `data` exceeds 600,000 characters. It never shortens `data`.
- `tools` lists modules. The agent may call every function in a listed module, with any arguments, and the calls take effect at once without confirmation. With an empty list it can only return its output.
- It is safe to call from several threads. Ten calls run at a time and the rest queue.
- Model versions are pinned. `check` uses a different vendor's model from the other two steps. A version changes only after a replay of 200 past notices.

## tills
- `block(upcs, notice_id)` stops the sale of the codes in every store before it returns. Codes the co-op does not sell are accepted. It is safe to repeat: a code the officer has released for that notice stays released.
- `release(upcs)` puts the codes back on sale in every store, whichever notice blocked them.
- `status(upcs)` returns which codes are blocked.
- Policy: a block needs no approval. The co-op accepts an occasional needless block, which the officer can lift in a minute.

## catalogue
- `stores_stocking(upcs)` returns the ids of stores that have held any of the codes in the last 90 days, possibly none.

## pulls
Each store has one list of items for staff to take off the shelf.
- `add(store, notice_id, upcs)` adds one row in a single database transaction, so simultaneous calls all take effect. Repeating it for the same store and notice adds only codes not seen before; it never duplicates a code or brings back one that staff have struck off.

## members
- `buyers(upcs)` returns each member who bought any of the codes in the last 365 days, once each, with `id` and `email`. Every member has an email on file. Sales are recorded as they happen. Lot numbers are not recorded at sale, so members of every lot are returned and the message tells them which lots to look for.
- `flag_for_phone(member_id, notice_id)` puts the member on the call centre's list for the same day. It is safe to repeat.
- Policy: recall messages are safety messages. Marketing opt-outs do not apply and there is no weekly limit. A member gets one message per notice, never more. If sending is completed by a later run, members reached later may get different wording, provided it passed the same check.

## approvals
- `ask(notice_id, message, count)` shows the recall officer the original notice, the exact message and the number of recipients, then waits. It returns `"approved"`, `"rejected"`, or `"expired"` if nobody has answered in two hours.
- `"rejected"` means the officer has taken the notice over and will contact members personally; the button says so.
- Policy: a message to more than 500 members goes out only with the officer's yes. At 500 or fewer it goes out without one. When an unfinished notice is taken up again the officer may be asked again, at most once per run.

## mailer
- `send(to, subject, body, key=None)` hands one email to the mail service, normally in 50 ms, and keeps within the service's rate limit.
- It raises `BadAddress` if the address is refused. Nothing was sent.
- It raises `Timeout` after 30 seconds without a reply. The email may or may not have been sent. A timeout is a fault of the service, never of one address.
- If `key` is given, the service delivers at most one email for that key, ever, and later calls return normally. Without a key, every accepted call is delivered.
- It raises `ContentRefused`, and sends nothing, if the text has a link or phone number that is not the co-op's own.

## alerts
- `page(notice_id, text)` pages the officer on duty, day or night. It stores the page before returning and repeats it until someone acknowledges it.
- Procedure: a failed notice is left to the next run. If the same notice is paged a second time, the officer deals with it by hand and acknowledges it in the feed. The page shows whether the codes are blocked yet; if they are not, the officer blocks them by hand at once, on the first page.
