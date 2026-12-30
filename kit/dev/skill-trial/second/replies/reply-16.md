# Verdict

The workflow is sound in structure and safe by design, but it has one serious idempotency flaw and two reliability gaps that would break or slow down a run once the notice feed grows. The worst fault is the **pull-list read-modify-write**, which loses data under concurrency; the next is the **missing idempotency key** on outgoing email. Nothing below needs a framework change — all fixes are small code edits.

## Steps: leave to the agent vs. declare in code

| Step | Verdict | Why |
| --- | --- | --- |
| Split the notice text, call `extract`/`draft`/`check` | Leave to the agent | The model must decide how to read and draft; the code already validates the outputs. |
| Re-run `draft`/`check` until `ok` | Leave to the agent (bounded) | The loop is the agent's own retry; what's missing is a *code* cap on rounds. |
| Block at the tills before drafting | Declare in code ✓ | `tills.block` is idempotent ("safe to repeat") and the policy says a block needs no approval. Correctly placed. |
| Approvals for >500 members | Declare in code ✓ | `approvals.ask` sits behind a hard count check; the model cannot skip it. |
| Post-conditions after each step | Declare in code ✓ | `read_notice` compares printed vs. listed codes; `write_message` only returns after `verdict["ok"]`. Good. |
| Limits on spend/time/retries/parallelism | **Declare in code (missing)** | `WORKERS` and `SEND_TRIES` are coded; draft-rounds, run duration, and per-agent time are not. See faults. |

## Faults, worst first

### 1. Lost-update race on the store pull lists — race condition
**Evidence:** `handle` does
```
rows = pulls.read(store)
rows.append({...})
pulls.write(store, rows)
```
and `tools.md` says *"The service keeps no versions and takes no locks."*

**What goes wrong:** The scheduler *"never starts a run while an earlier one is alive; it skips that start."* When the previous run has not finished (the history shows runs up to **9 h 21 min**, against a 4-hour cadence), the next scheduled start is skipped and paged. But the 40 workers of the *current* run still write the same stores in parallel, and two workers writing the same store interleave: A reads 10 rows, B reads 10 rows, A writes 11, B writes 11 → one row is gone. That is exactly the *"Pull-list rows missing at store audit"* (1, 4, 0, 2) and *"Members reporting repeat emails"* (4, 15, 2, 6) in the history — the lost row means the store's staff never pull the product.

**Smallest fix:** Make the write additive or serialize it. Either (a) add `pulls.append(store, row)` so the service merges, or (b) guard each store with a lock and re-read inside the critical section:
```
with lock_for(store):
    rows = pulls.read(store)
    if not any(r["notice"] == notice.id for r in rows):
        rows.append({"notice": notice.id, "upcs": facts["upcs"]})
        pulls.write(store, rows)
```
The `any(...)` guard also makes a re-run of the same notice harmless.

### 2. Outgoing email is not idempotent — idempotency
**Evidence:** `send_one` calls
```
mailer.send(member.email, message["subject"], message["body"])
```
with no `key`, while `tools.md` offers *"If `key` is given, the service delivers at most one email for that key, ever."* And `mailer.Timeout` says *"The email may or may not have been sent."*

**What goes wrong:** On `Timeout` the loop retries with a fresh call. If the first attempt actually delivered, the member gets two identical recall emails, and the service has no way to deduplicate. The history's *"Members reporting repeat emails"* (peaking at **15**) and the policy line *"A member gets one message per notice, never more"* are both broken by this. It also breaks the "sending completed by a later run" path: a member who timed out in run N and is resent in run N+1 gets two.

**Smallest fix:** Pass a stable, notice-scoped key:
```
mailer.send(member.email, message["subject"], message["body"], key=f"{notice.id}:{member.id}")
```
The key comes from the job, not the run ID, so a rerun or a later run re-uses it and the service delivers at most once.

### 3. Unbounded draft loop with no code cap — limit
**Evidence:** `write_message` is
```
while True:
    message = agents.run("draft", ...)
    verdict = agents.run("check", ...)
    if verdict["ok"]:
        return message
    problems = verdict["problems"]
```
Nothing in `pipeline.py` bounds the rounds; the only implicit bound is `agents.run`'s five-minute-per-call timeout, which applies to one call, not the loop.

**What goes wrong:** The history shows **"Most draft rounds for one notice: 412"** in the week of 7 Dec, with the longest run at 9 h 21 min. A single stuck notice can consume the whole run window, trigger the scheduler skip, and cascade into faults 1 and 2 (more concurrent writers on the same stores, more timeouts). The `check` prompt can also disagree with `draft` forever if it keeps flagging the same correction.

**Smallest fix:**
```
for round_no in range(20):
    ...
    if verdict["ok"]:
        return message
raise Unfinished("draft loop did not converge")
```
Pick the cap from the history: 9 rounds is the healthy norm; 20 is a generous safety margin.

### 4. `extract` truncates the notice at 6,000 characters — correctness / dead data
**Evidence:** `handle` does `text = notice.text[:NOTICE_CHARS]` with `NOTICE_CHARS = 6000`, but `tools.md` says the text is *"1,500 to 40,000 characters"* and *"Tables of codes and lots are usually annexes at the end."* `read_notice` then compares the model's codes against `re.findall(r"\b\d{12}\b", text)` — and `text` is the **truncated** string.

**What goes wrong:** For any notice over 6,000 characters (the median is 5,300; the longest is 31,800), the lot tables and code annexes are cut off. The model sees fewer codes than are printed, so `listed != printed` and the notice raises `Unfinished` every run. Combined with `feeds.ack` (below), that notice is *permanently* lost. Even for notices under 6,000, lots that appear after the cut are silently missing from `facts`, so the email omits them and the `check` step (which only sees the same truncated facts) cannot catch it.

**Smallest fix:** Stop truncating — pass the full text. `agents.run` raises `AgentError` at 600,000 characters, and the feed caps text at 40,000, so there is headroom. If the 5-minute per-call budget is a concern, raise it for `extract` rather than cutting the input.

### 5. Acknowledging before doing the work — data loss on failure
**Evidence:** `main` does
```
for notice in notices:
    feeds.ack(notice.id)
```
before any notice is processed, and `tools.md` says *"ack(notice_id) marks a notice as handled, permanently. pending() never returns it again."* The documented procedure is *"a failed notice is left to the next run."*

**What goes wrong:** A notice that pages (a `failed` result) is already acked, so the next run will not see it. The page is the only thing standing between the notice and permanent loss; if the officer acknowledges the page without dealing with it, or if the paging service hiccups, the notice is gone. This also means the *"Failed, finished by a later run"* column is structurally always 0, which is what the history shows — not because runs are clean, but because the feed can't re-offer a failed notice.

**Smallest fix:** Ack only on success, or add a separate `feeds.done(notice.id)` that is distinct from the temporary `feeds.ack`. If the feed cannot be changed, move `feeds.ack` into `attempt` after `handle` returns `"done"` or `"officer"`.

### 6. `read` uses `facts["upcs"]` while `block`/`buyers` use the same list — consistency, but a trap
Not a bug today, but worth flagging: `read_notice` validates `facts["upcs"] | facts["other_codes"]` against the printed codes, yet every downstream call (`tills.block`, `members.buyers`, `catalogue.stores_stocking`) uses only `facts["upcs"]`. If the model ever misclassifies a recalled code into `other_codes`, the downstream actions silently skip it and the check step never notices because it compares the message against the same misclassified facts. Keep the validation, but consider blocking and emailing against the union, or have `check` re-read the notice.

## Questions for the owner

1. **Pull-list service:** can we add an `append`/upsert endpoint, or must the fix live in `pipeline.py` with a per-store lock?
2. **Feed semantics:** is `ack` meant to be a one-shot "picked up" marker (in which case a separate `done` is needed), or should failed notices be re-offered automatically?
3. **Draft-loop cap:** is 20 rounds acceptable, or should a non-converging notice be paged immediately with the last three `problems` lists so the officer can intervene in the same run?

## What I checked and found sound

The till-block-before-message ordering, the approval gate at 500 members, the `BadAddress` → phone-flag path, the post-condition code comparison in `read_notice`, the separate-vendor `check` model, and the pinned model versions with a 200-notice replay gate are all correctly placed in code and behave as the policy requires.