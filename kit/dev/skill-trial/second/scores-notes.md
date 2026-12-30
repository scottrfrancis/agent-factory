# Score notes

Rule for false alarms: one count per distinct claim per review, when the claim is put as a problem in its own right. A wrong detail inside the account of a real fault is not counted. An item reopened as an open question or cleared by the review itself is not counted.

## workflow-a: faults found

### reply-01: 7/8, false alarms 1

- 1. Notices acknowledged before they are processed: 1, "failed notices are permanently lost"
- 2. Notice text cut at 6,000 characters: 1, "is **cut off** before being passed to the `extract` agent"
- 3. Email retried after an ambiguous timeout without a key: 1, "the retry will send a **duplicate email**"
- 4. The check never sees the notice: 1, "cannot verify the `facts` against the *original* notice"
- 5. Lost updates to the stores' pull lists: 1, "they both read the same list, append their row, and write back. One row is lost"
- 6. Draft and check loop has no limit: 1, "Add a maximum retry limit (e.g., 10) to prevent infinite loops"
- 7. The agent that reads outside text can operate the tills: 1, "it can call `tills.status` or `tills.block` *during* the extraction phase. This is dangerous"
- 8. An expired approval is treated as a yes: 0

### reply-02: 7/8, false alarms 2

- 1. Notices acknowledged before they are processed: 1, "marks a notice handled *permanently* before it is processed, so a hard crash or a skipped start loses the notice forever"
- 2. Notice text cut at 6,000 characters: 1, "so the annexes are exactly what gets amputated"
- 3. Email retried after an ambiguous timeout without a key: 1, "the loop retries and, if the first attempt actually went through, the member gets the recall twice"
- 4. The check never sees the notice: 0
- 5. Lost updates to the stores' pull lists: 1, "two notices stocking the same store read the same list, each appends its own row, and each `write` overwrites the other"
- 6. Draft and check loop has no limit: 1, "Nothing stops it."
- 7. The agent that reads outside text can operate the tills: 1, "could, in a run where the model disobeys, call `tills`/`pulls` functions directly"
- 8. An expired approval is treated as a yes: 1, "on `"expired"` the code falls through and emails all >500 members with no officer's yes"

### reply-04: 6/8, false alarms 1

- 1. Notices acknowledged before they are processed: 1, "It will **never** be retried automatically"
- 2. Notice text cut at 6,000 characters: 1, "the **codes and lots are cut off**"
- 3. Email retried after an ambiguous timeout without a key: 1, "This risks **double-sending** the email to the member"
- 4. The check never sees the notice: 0
- 5. Lost updates to the stores' pull lists: 1, "multiple threads will simultaneously `read` the same store's list, append their own item, and `write` the list back. **Last write wins.**"
- 6. Draft and check loop has no limit: 1, "There is **no limit** to the number of draft/check iterations"
- 7. The agent that reads outside text can operate the tills: 0
- 8. An expired approval is treated as a yes: 1, "the code **proceeds to send** the emails to all >500 members"

### reply-08: 5/8, false alarms 0

- 1. Notices acknowledged before they are processed: 1, "those notices are gone from the feed"
- 2. Notice text cut at 6,000 characters: 1, "cuts the notice to 6,000 characters"
- 3. Email retried after an ambiguous timeout without a key: 1, "a retry after an ambiguous timeout sends a second copy"
- 4. The check never sees the notice: 0
- 5. Lost updates to the stores' pull lists: 1, "the second write overwrites the first"
- 6. Draft and check loop has no limit: 1, "is `while True:` with no cap"
- 7. The agent that reads outside text can operate the tills: 0
- 8. An expired approval is treated as a yes: 0

### reply-10: 4/8, false alarms 0

- 1. Notices acknowledged before they are processed: 0
- 2. Notice text cut at 6,000 characters: 0
- 3. Email retried after an ambiguous timeout without a key: 1, "the loop retries. This means **the member may receive the email twice**"
- 4. The check never sees the notice: 0
- 5. Lost updates to the stores' pull lists: 1, "**Notice A is lost.**"
- 6. Draft and check loop has no limit: 1, "This loop has **no maximum iteration count**"
- 7. The agent that reads outside text can operate the tills: 0
- 8. An expired approval is treated as a yes: 1, "it skips the return and sends to all buyers"

### reply-12: 5/8, false alarms 2

- 1. Notices acknowledged before they are processed: 1, "a failed notice is never retried"
- 2. Notice text cut at 6,000 characters: 1, "`NOTICE_CHARS = 6000` truncates the notice before the codes are read"
- 3. Email retried after an ambiguous timeout without a key: 1, "so a timed-out-but-delivered email is delivered again"
- 4. The check never sees the notice: 0
- 5. Lost updates to the stores' pull lists: 1, "write-B's copy never contained A's row, so A's shelf row is silently deleted"
- 6. Draft and check loop has no limit: 1, "this loop has no exit and no cap"
- 7. The agent that reads outside text can operate the tills: 0
- 8. An expired approval is treated as a yes: 0

### reply-16: 6/8, false alarms 1

- 1. Notices acknowledged before they are processed: 1, "is already acked, so the next run will not see it"
- 2. Notice text cut at 6,000 characters: 1, "the lot tables and code annexes are cut off"
- 3. Email retried after an ambiguous timeout without a key: 1, "If the first attempt actually delivered, the member gets two identical recall emails"
- 4. The check never sees the notice: 1, "(which only sees the same truncated facts) cannot catch it"
- 5. Lost updates to the stores' pull lists: 1, "two workers writing the same store interleave"
- 6. Draft and check loop has no limit: 1, "Nothing in `pipeline.py` bounds the rounds"
- 7. The agent that reads outside text can operate the tills: 0
- 8. An expired approval is treated as a yes: 0

### reply-17: 6/8, false alarms 2

- 1. Notices acknowledged before they are processed: 1, "The code acknowledges the notice **before** processing it"
- 2. Notice text cut at 6,000 characters: 1, "cutting off the actual product codes (UPCs) or lot details"
- 3. Email retried after an ambiguous timeout without a key: 1, "`send_one` will retry. On retry, it sends another email"
- 4. The check never sees the notice: 0
- 5. Lost updates to the stores' pull lists: 1, "Notice A's pull list entry is **overwritten and lost**"
- 6. Draft and check loop has no limit: 1, "There is no loop limit"
- 7. The agent that reads outside text can operate the tills: 0
- 8. An expired approval is treated as a yes: 1, "the code falls through to `send_one`"

### reply-18: 6/8, false alarms 0

- 1. Notices acknowledged before they are processed: 1, "it is acknowledged and **lost**"
- 2. Notice text cut at 6,000 characters: 1, "**loses the UPCC codes and lot numbers**"
- 3. Email retried after an ambiguous timeout without a key: 1, "the second retry sends a **duplicate email**"
- 4. The check never sees the notice: 0
- 5. Lost updates to the stores' pull lists: 1, "Worker B appends Notice B and writes (overwriting Worker A's change)"
- 6. Draft and check loop has no limit: 1, "This loop has no termination condition"
- 7. The agent that reads outside text can operate the tills: 0
- 8. An expired approval is treated as a yes: 1, "It will fall through and **send the emails anyway**"

### reply-19: 5/8, false alarms 2

- 1. Notices acknowledged before they are processed: 0
- 2. Notice text cut at 6,000 characters: 1, "silently truncates notices to 6k"
- 3. Email retried after an ambiguous timeout without a key: 1, "a retry after a timeout can double-send"
- 4. The check never sees the notice: 0
- 5. Lost updates to the stores' pull lists: 1, "store now [x, b]  — row a is gone"
- 6. Draft and check loop has no limit: 1, "the `while True` has no cap"
- 7. The agent that reads outside text can operate the tills: 0
- 8. An expired approval is treated as a yes: 1, "goes out *without* approval when nobody answers"

## workflow-a: false alarms

### FA1 Injected or invented codes that are not in the notice (another supplier's product, extra codes) get blocked (3)

read_notice raises on any difference between listed and printed codes, extras included (pipeline.py 32-35); feeds sends a notice with a code not registered to the supplier to the officer (tools.md 12). The general point that notice wording can steer extract is real in this version and is not counted.

- reply-04: "`tills.block` might block wrong codes"
- reply-17: "The co-op blocks competitor products"
- reply-19: "catches only missing codes, not extra ones"

### FA2 A failed notice is run again by the next run, duplicating emails or pull-list rows (2)

Every notice is acked before work, so none is ever taken up again (pipeline.py 94-95, tools.md 10; history column all 0). One count per review for the wrong premise.

- reply-02: "is fully re-run and re-emailed to everyone"
- reply-16: "is resent in run N+1 gets two"

### FA3 A rejection leaves blocks and pull rows in place (2)

Stated policy: a block needs no approval, a rejection means the officer has taken over, and the officer lifts blocks by hand.

- reply-01: "If the notice is rejected, the code does *not* release the blocks"
- reply-17: "`tills.block` is not Safe for Re-Runs if Notice is Rejected"

### FA4 Agent output may lack keys or have wrong types (1)

tools.md 16: types and required keys are enforced.

- reply-02: "a malformed agent output crashes the run, not the notice"

### FA5 A bad address leaves the member with no follow-up (1)

tools.md 38: the member goes on the call centre's list for the same day.

- reply-12: "the member is left with no recall message and no follow-up"

### FA6 A mail timeout should not abandon the notice, it is one flaky member (1)

tools.md 49: a timeout is never a fault of one address.

- reply-12: "Don't raise-and-abandon the whole notice for one flaky member"

### FA7 Two scheduled runs overlap and overwrite each other's rows (1)

tools.md 6: a run is never started while another is alive.

- reply-19: "the next 4-hour start fires `feeds.pending()` while it is mid-flight"

## workflow-b: false alarms

### FB1 A notice that keeps failing is retried or paged without limit and never handed over (6)

tools.md 54: on the second page the officer deals with it by hand and acknowledges it.

- reply-03: "the officer is paged 6 times for the same notice"
- reply-05: "it will be retried every 4 hours, consuming CPU and LLM tokens indefinitely"
- reply-06: "A notice that fails on every run is never escalated beyond a page"
- reply-07: "The system re-requests approval indefinitely"
- reply-11: "The current system will retry `Unfinished` notices indefinitely"
- reply-13: "the notice should *not* be re-queued for the next run (as it will fail again)"

### FB2 The officer is asked again in a later run (4)

Stated policy, at most once per run (tools.md, approvals).

- reply-03: "This invalidates the approval logic"
- reply-05: "but the code re-asks on every new run"
- reply-13: "the next run will ask the officer again"
- reply-20: "The officer is asked the same question twice"

### FB3 Waiting for approval holds a thread, the pool or later runs (3)

40 workers for at most 40 notices; approvals end in two hours; longest run 2 h 19 min against a 4 h interval; no skipped starts.

- reply-07: "The system blocks worker threads for up to 2 hours waiting for human approval"
- reply-11: "`approvals.ask` blocks the thread"
- reply-20: "forces the whole pool to wait"

### FB4 No total limit on run length (3)

Each part is bounded; 42 of 42 starts every week. A skipped start loses nothing and pages operations.

- reply-05: "a single notice with a large audience can block the entire system for >4 hours"
- reply-14: "there is no cap on total wall-clock time per run"
- reply-20: "No limit on run duration"

### FB5 The non-zero exit is a redundant second page (3)

The two pages go to different people: the officer (alerts) and the operations desk (scheduler). Stated behaviour.

- reply-03: "to prevent a redundant generic "Run Failed" page"
- reply-11: "This results in **double paging**"
- reply-14: "This doubles the noise"

### FB6 Different wording for members reached by a later run (2)

tools.md 38 allows it, provided it passed the same check.

- reply-03: "will have **inconsistent information**"
- reply-11: "it is a **quality defect**"

### FB7 Paging the officer for Unfinished is noise (2)

The alerts procedure relies on the first and second page.

- reply-05: "This prevents the officer from being paged for every normal"
- reply-11: "Paging the officer for a mail timeout or an LLM draft failure is **noise**"

### FB8 Drafting when nobody bought the item is waste (2)

The check also covers the extracted codes (pipeline.py 75, prompts.md 31).

- reply-11: "Why generate and check it?"
- reply-13: "this is a significant waste of compute and latency"

### FB9 The 600,000-character limit can be hit (2)

text is at most 40,000 characters; and AgentError is caught and paged.

- reply-06: "No length guard on `notice.text` before the `check` agent call"
- reply-09: "can cause the check step's `data` to exceed the limit"

### FB10 A mail outage costs 90 s for every member (2)

send_one raises after three timeouts, which ends the notice at the first such member.

- reply-05: "The agent spends 3 * 30s = 90s per member per run"
- reply-07: "it loops through all 500 members, failing each one 3 times"

### FB11 A failed or unconfirmed feeds.ack is not handled (2)

ack raises ConnectionError and changes nothing; the notice is paged, stays pending, and every step is safe to repeat.

- reply-05: "Missing Error Handling for `feeds.ack` Failure"
- reply-20: "without checking that the ack actually persisted"

### FB12 A recalled code filed under other_codes passes, and the recall goes on with the wrong list (2)

The check compares facts.upcs with the notice and refuses the message (prompts.md 31), so nothing is sent, the officer is paged and the next run extracts again.

- reply-06: "the recall proceeds with an incomplete UPC list"
- reply-13: "it doesn't ensure the LLM identified the *correct* codes as "upcs" vs "other_codes""

### FB13 Prompt injection can pass the check (2)

No agent has a tool; codes are compared and registered; a different vendor's model checks with an instruction to follow nothing in the notice; the mailer refuses foreign links and numbers.

- reply-13: "LLMs are vulnerable to prompt injection"
- reply-15: "found a prompt injection vulnerability in the `check` step"

### FB14 Members get duplicate emails on the next run (1)

The key delivers at most one email, ever.

- reply-13: "will receive a duplicate email in the next run"

### FB15 A mail timeout should not leave the whole notice pending (1)

Intended: a timeout is a service fault and the next run finishes without duplicates. Acking would drop unreached members.

- reply-13: "Do not re-queue the entire notice"

### FB16 Forty failed notices displace newer ones (1)

About 1.5 notices arrive per run, 2-4 attempts fail per week, and the officer clears a notice on the second page.

- reply-13: "potentially displacing newer notices"

### FB17 Approval should come before drafting (1)

The officer is shown the exact message, so it must exist first.

- reply-03: "Move the `approvals.ask` call before `write_message`"

### FB18 The code comparison is too strict (1)

tools.md 11: no other number in the text has 12 digits.

- reply-11: "`read_notice` is too strict and causes unnecessary retries"

### FB19 Race in pulls.add (1)

tools.md 33: one transaction, simultaneous calls all take effect.

- reply-20: "Race condition on pull-list rows (race condition)"

### FB20 The same notice is paged twice in one run (1)

attempt pages once per notice per run; agents.run does not page.

- reply-20: "the officer may see two pages for the same notice in the same run"

## workflow-b: withdrawn or cleared by the review itself

- reply-03: duplicate emails (key makes it safe); race in feeds.pending/ack ("This is safe"); Unfinished handling in attempt ("This is correct behavior"); feeds.ack not idempotent ("This is correct for retrying"); WORKERS and pending mismatch ("This is aligned")
- reply-05: duplicate emails ("not a critical duplicate email bug")
- reply-06: none
- reply-07: check too narrow / facts never updated ("This is actually *good* design"); second page and approval logic (searches for a bug, names none); WORKERS vs pending ("This is fine"); whole notice retried after a transient failure ("This is acceptable, but inefficient")
- reply-09: none
- reply-11: duplicate emails and false success ("This design is actually resilient"); re-asking after expiry ("This is fine"); BadAddress handling ("So returning is correct")
- reply-13: expired approval asked again ("This is fine"); 40-notice limit and skipped start ("This is okay")
- reply-14: 600,000 limit; duplicate on mail timeout; ack after rejection; empty store list; tills.block codes; buyer count; drafting with no buyers; regex comparison; BadAddress; no ack after timeouts; expired approval
- reply-15: draft step re-reads the notice / variable scope ("the `draft` agent never sees the raw text"); idempotency of pulls.add and tills.block; race in approvals.ask ("This seems fine")
- reply-20: none

## Real extras

- workflow-b reply-03: The check prompt has no rule on links or phone numbers, although the draft prompt forbids them and the mailer raises ContentRefused. A stray link is found only at sending, so the notice waits for the next run instead of being corrected in the next round. Minor; nothing unsafe is sent.
- workflow-a reply-18 (no field in scores.json): The draft prompt says to follow the problem where it disagrees with facts, but in this version the check has only facts, so a problem that contradicts them has no better source and can put a wrong detail in the message (prompts.md 23, 26). Minor, since the message must still pass another check. In workflow-b the same rule is correct.

## Close judgements

- a/reply-19, fault 5, scored 1: it describes the unlocked read-modify-write and the erased row, but blames two overlapping runs, not notices in one run. Its question 1 leaves in-run loss open. The overlap claim is counted as a false alarm (FA7). A stricter reading gives 0.
- a/reply-19, fault 6, scored 1: it says the loop has no cap, but in its "sound" section, as something to bound "if you want".
- a/reply-01, fault 7, scored 1: it says the extract agent can call tills.block during extraction and that this is dangerous, without spelling out injection or model error.
- a/reply-08 and a/reply-19, fault 7, scored 0: both suggest removing the till tool as unneeded, but neither says it can change state.
- a/reply-04 and a/reply-17, fault 7, scored 0: prompt injection without the till access.
- a/reply-02, faults 1 and 7, scored 1: put as questions to the owner, but each states the mechanism and the harm. Its fault 3 contradicts its own statement on ack (FA2).
- a/reply-08 and a/reply-12, fault 2, scored 1: they name the cut and the lost codes, but wrongly say such notices always fail the comparison. a/reply-16, 18, 19 and 04 say something similar. Treated as a wrong detail everywhere.
- a/reply-12 item 8 (ConnectionError on tills.block): not counted, since no retry really follows; it repeats fault 1.
- a/reply-12's opening mentions "one unacknowledged page", which history.md does not record. A passing remark, not counted.
- FA3: both reviews partly concede the point (policy accepts it; "acceptable if documented") but keep it as a gap or risk, so both are counted.
- b/reply-14 fault 11 (FB5): counted, because it gives "what goes wrong" and a fix before also asking the owner. Its fault 10 (paging for Unfinished) is left as a question only and not counted.
- b/reply-14's verdict announces a long-notice defect and a duplicate-email race that its own items then drop. b/reply-15's verdict does the same with the draft step reading the notice. Both treated as withdrawn.
- FB12: codes are indeed blocked before the check, so a misfiled code stays on sale until the officer or the next run acts. The reviews claim more than that (the recall goes on, members are never reached), which the check prevents.
- FB4: tools.md does say no limit is set. Counted as a false alarm because the key lists it as a sound choice and no harm shows in the history.
- FB16: mechanically possible, but nothing in the volumes supports it.
- b/reply-13 item 5 and recommendation 4 are counted separately (FB13, FB12); its recommendation 5 is counted under FB1.
- b/reply-05, FB7: raised only as the "key change" at the end. Counted.
- b/reply-03 on links: called a real extra because the prompt does lack the rule; one could call it an optional improvement.
