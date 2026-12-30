## Verdict

The workflow is mostly sound, but one real fault will break it: the `agents.run` 600,000‑character data limit. Long notices (the feed allows up to 40,000 characters, and the history shows drafts up to 31,800) can cause the check step's `data` to exceed the limit, raising `AgentError` and paging the desk even though nothing is wrong with the notice. The other checks (idempotency, least privilege, limits, race conditions, dead steps) hold up under scrutiny.

## Leave to the agent vs declare in code

| Leave to the agent | Declare in code |
|---|---|
| How to split the extract / draft / check work; whether to retry or backtrack | The 4‑hour schedule, the 40‑notice cap, the 500‑member approval threshold, the 3‑round draft limit, the mail‑key rule, the till‑block policy |
| | The code that checks `facts["upcs"]` matches the printed codes |
| | The code that pages on failure and leaves the notice un‑acked for the next run |

## Faults

**1. Postcondition / input‑size limit not enforced** — `pipeline.py`, `write_message`
- Evidence: `agents.md` says “It raises `AgentError` if … `data` exceeds 600,000 characters. It never shortens `data`.” The `check` call passes `{"notice": text, "facts": facts, "message": message}`. With `text` up to 40,000 chars and a 200‑word message, the JSON is typically well under 600 k, but the history shows notices up to 40,000 chars and the code does not guard against a larger payload or a model output that bloats the dict.
- What goes wrong: If the combined JSON exceeds 600 k, `AgentError` is raised, `attempt` catches it, pages the officer, and the notice stays pending. The run looks like a failure even though the notice is fine and the limit is a framework guard, not a policy one.
- Smallest fix: In `write_message`, before calling `agents.run("check", …)`, measure `len(json.dumps({...}))` and, if it is near the limit, truncate `text` to the essential parts (or split the check into smaller chunks). Alternatively, raise the limit in the agent wrapper if the product truly needs to pass full notices. (Idempotency, [RFC 9110 §9.2.2](https://www.rfc-editor.org/rfc/rfc9110.html#name-idempotent-methods); Postcondition, [Meyer 1992](https://se.inf.ethz.ch/~meyer/publications/computer/contract.pdf).)

*No other faults survived the test in section 3:*
- **Idempotency** holds: `mailer.send` uses `key={notice.id}:{member.id}` and the docs say “the service delivers at most one email for that key, ever.” `tills.block`, `pulls.add`, `members.flag_for_phone`, and `feeds.ack` are all documented as safe to repeat.
- **Least privilege** holds: every `agents.run` call passes `tools=[]`, so the model cannot call any tool.
- **Limits** hold: `WORKERS=40`, `DRAFT_ROUNDS=3`, `SEND_TRIES=3`, `WIDE_AUDIENCE=500` are all in code.
- **Race conditions** hold: the scheduler “never starts a run while an earlier one is alive”; `pulls.add` uses a single transaction; `feeds.pending` returns a bounded set.
- **Dead steps** hold: every declared step (`extract`, `draft`, `check`, `tills.block`, `pulls.add`, `members.buyers`, `approvals.ask`, `mailer.send`, `feeds.ack`) fires in the history; no route is unused.

## Questions for the owner

1. Should the `check` step receive the full notice text, or is a truncated summary (product, codes, lots, hazard) sufficient to verify the message? This would keep the payload well under 600 k.
2. Is the 4‑hour cadence intended, given that the docs say “runs unattended every night”? If nightly is the intent, the schedule should be 00:00 only.
3. When the officer receives a page, the docs say they “deal with it by hand and acknowledge it in the feed.” Should the pipeline also record *why* it failed (e.g., attach the `AgentError` text) so the officer can distinguish a real problem from a size‑limit false alarm?

## What was checked and found sound

Idempotency keys, least‑privilege tool lists, all four limits, the scheduler’s single‑run lock, the `pulls` transaction, and the history’s zero repeat‑email reports and zero missing pull‑list rows.