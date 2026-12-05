---
tool: claude-code
model: claude-opus-5-5
date: 2026-12-05
started: 2026-12-04
branch: main
summary: The factory finished its dry run, earned its first AoC stars on day 1, and changed how rigs work and what they deliver.
---

# Session log: dry run to first stars

## What happened

The session ran from the bootstrap's last build issues through the dry run to the first real puzzles.

- The dry run proved the loop on 2024's day 1 (both parts) and day 4 part 1. Day 4 part 2 stalled: all three rigs printed the known answer, 1824, and all failed the validator's case 11, an inferred case whose expected output was wrong. Issue #8 was closed by hand with a note.
- Day 1 of 2026 ran as a backfill on 2026-12-05 and AoC accepted both parts (329571312 and 158870400). Every rig was right both times. Each part cost about $0.25 and took about a minute and a half. Day 2 part 1 ran (3582 from every rig) and waits for Scott's go to submit.

## Build issues

| Issue | What it built |
| --- | --- |
| B-27 (#83) | When no answer passes the suite, rigs that differ rerun with their own failing cases, and a stuck part is commented once |
| B-28 (#86) | `aoc-intake part2 DD` takes the part 1 issue's day; `aoc-intake backfill DD` opens a day that unlocked earlier; backfill rows say so |
| B-29 (#89) | The suite holds only the puzzle's examples; two or more rigs that agree go to the gate by consensus; red-green task contract; red-first mark |
| B-30 (#93) | The gate builds and scores puzzle crates in the puzzle toolchain image |
| B-24 (#95) | The puzzle pass reports to the Control Tower (building at the end of this log) |
| B-31, B-32 | Specified and queued: every rig's crate on main, dry-run crates under `dryrun/`, clean starts; plan first in `PLAN.md`, red-green, self-test, `README.md` narrative |

Hand changes that Scott approved: four B-27 tests removed when consensus replaced the validator recheck (#87); `RunRecord` derives `Default` so a new field no longer breaks the tests that build it (#91).

## Decisions (Scott, 2026-12-05)

- The puzzle's own examples are the only source of truth outside the rigs. The validator copies them and infers nothing.
- Consensus: two or more rigs that print the same answer go to the gate without the suite.
- Rigs work red-green, and each rig's line ends with a design narrative: `PLAN.md` first, construction, a self-test, then `README.md` explaining the design chosen and why.
- Every rig's code goes to the data repo's main, so the rigs can be compared side by side.
- Rig D, Claude Code on Studio's `coder`, completes a two-by-two of premium and open harness and model (PR #97, key restricted to `coder`).
- Start at day 1 as a backfill, and submit each part only on Scott's go.

## Bugs found by running

- The gate built puzzle crates in the factory's toolchain image, which lacks `rustc-hash`, and scored rig B wrong on day 1 part 1 (B-30).
- The controller filed dry-run crates under `2026/rigs/`, and a rig's workspace starts from its crate on main: rig C's day 1 part 1 started from the 2024 dry-run code, and only rig C started part 2 from its own part 1 (B-31). Data repo PR #14 removes the stray 2024 day 4 crate and waits for Scott.
- The puzzle pass never reported to the Control Tower, so rigs B and C never lit up (B-24).
- The controller checks no rig until every seat has finished, so a fast rig waits for the slowest (B-25, queued).
- A build issue names one plan section, and the agents read only that one, so a spec that spans sections lists every test in its anchor section.
- B-22's `a_failed_comment_writes_gh_standard_error_to_the_log_and_the_error` failed once and passed three times alone: flaky, needs an issue.
- Grafana on mini has no `GF_SERVER_ROOT_URL`; navigation trouble on bladerunner is deferred until Scott sends the error text.

## Next steps

1. Let the chain finish: B-24 deployed, B-31 and B-32 built and deployed, rig D's key created, #97 merged, the dashboard copied to mini.
2. Submit day 2 part 1 on Scott's go; rig D runs day 2 part 1 by itself on the next pass.
3. B-25 (first past the post) after Scott has watched a puzzle on the floor.
4. Hardening issues #43, #67, #80; the flaky B-22 test; AI-012, AI-015 and AI-019 for Scott.
