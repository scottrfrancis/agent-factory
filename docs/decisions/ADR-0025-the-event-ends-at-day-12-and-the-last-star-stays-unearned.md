# ADR-0025: The event ends at day 12, and the last star stays unearned

- Status: Accepted
- Date: 2026-12-12
- Deciders: Scott
- Related ADRs: ADR-0001 (related), ADR-0016 (related), ADR-0023 (related), ADR-0024 (related)

## Context

The factory was planned for 25 days, as Advent of Code ran from 2015 to 2024. The day driver, the intake and the publish clock (`due_day` and `last_day_over` in `crates/aoc-publish/src/clock.rs`) all count to 25. In October 2025 AoC moved to 12 puzzles a year with no global leaderboard. Its About page says puzzles come out every day, ending mid-December, and the 2026 event page links days 1 to 12 only.

Day 12 part 2 is AoC's final star. Its page holds no puzzle, only a button that grants the star to an account holding the other 23. The factory held them on 2026-12-11: AoC had accepted both parts of days 1 to 11 and day 12 part 1. Lines A, D and I ran part 2 that night and printed no answer, since there is none to compute, and the controller commented the part stuck. The gate submits only an answer a line printed, so the factory has no way to press the button.

Scott decided on 2026-12-12 that nobody presses it by hand. A person clicking it would put a human claim on the agents' work ("'Stolen valor' of having used AI and then taking human claim").

## Decision

We will leave day 12 part 2 unearned and close the floor after day 12.

- The factory finishes 2026 with 23 of 24 stars. No person submits or clicks anything on AoC for it, and no gate step is built to press the final button. The part's issue in the data repo is closed with this decision.
- Day 12 is the last live day. No day 13 runs, and the nightly publish job (`af-publish` in OpenClaw on hasami) is disabled once day 12 is published.
- Before day 12 is published, make-up runs fill the gaps that the infrastructure caused or that a comparison needs, run as reruns limited to one line each, which the gate answers from its ledger. Line C runs day 10, whose builds failed while the proxy refused requests on 2026-12-11. Line H runs day 4 part 2, which dropped out. Lines E and F run day 12 part 1 once dev-ai's Ollama gateway is signed in again. Line I runs days 1 to 11 and line B day 12 part 1, so B and I meet on every day (ADR-0024). Line G runs day 12 part 1 and days 6, 9 and 10, so G and H meet on more days (ADR-0023).
- Day 12 is published by `aoc-publish backfill 12` once those runs are in, so the scorecard (B-95) counts them.

## Consequences

- Positive: every star on the account came from the factory's helpers, so the record the blog reports on is the agents' alone.
- Negative: the scorecard shows 23 of 24 parts. The 25-day assumptions stay in the code, unexercised past day 12.
- Neutral: days 1 to 11 were published before line I ran them, so line I's code for those days stays in the private data repo. Its rows count on the scorecard. Line G reruns part 1 on days 6, 9 and 10, because a rerun's part 2 starts from the line's crate on the day's newest part 1 issue, which line H's catch-up made its own. Publishing counts each line's newest run, so G's part 1 result on those days is the rerun's.

## Alternatives considered

- Scott presses the button: rejected, as it puts a human claim on the agents' work.
- A gate step that presses the button once the ledger holds the other 23 stars: not chosen. It would be a build for one click a year, made only to claim the star.
- Rerun day 12 part 2: dropped once the page proved to hold no puzzle. No line can print an answer for it.
