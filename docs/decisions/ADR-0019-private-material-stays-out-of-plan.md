# ADR-0019: The recipe keeps tests and self-test output out of PLAN.md

- **Status:** Proposed
- **Date:** 2026-12-08
- **Deciders:** Scott Francis
- **Related ADRs:** ADR-0016 (amends), ADR-0008 (related)

## Context

ADR-0016 publishes each line's `PLAN.md` once its day is over, redacted, because the comparison the series wants sets each line's design beside its time and cost. The recipe asks for the plan's tests, the puzzle's examples with their inputs and expected answers, in a `Tests` section of `PLAN.md`, and for the self-test's run, the printed answer included, in a `Self-test` section. Redaction then removes what those sections hold, and the published plan reads with gaps.

A count over the 49 plans of days 1 to 7, on hasami, with counts and section names only:

| Section | Answers | Example blocks | Input lines |
|---|---|---|---|
| Self-test | 75 | 0 | 0 |
| Part 2 | 17 | 0 | 10 |
| Tests | 11 | 20 | 8 |
| All other sections | 6 | 0 | 8 |

With `Self-test` and `Tests` removed, 23 of the 49 plans hold nothing to redact.

## Decision

We will have the recipe keep private material out of `PLAN.md` (Scott, 2026-12-08: "agree on publish plan"). The plan step writes the tests in `TESTS.md`, the examples first, each with its input and expected answer, and the plan's `Tests` section says only what they cover and why. The build step writes what the self-test ran and what the binary printed in `SELFTEST.md`. `PLAN.md` keeps its `Self-test` section, with the number of tests, the run time and the departures from the plan, and leaves the answer out. `PLAN.md` describes the puzzle and its input in the line's own words and quotes no answer, example, input line or puzzle text.

`TESTS.md` and `SELFTEST.md` stay in the private data repo with the crate. The publisher's list of design files, `PLAN.md`, `DECISION.md` and `README.md` (B-67), leaves them out, so the publisher does not change.

## Consequences

- **Positive:** the published plans keep their tests' rationale and the build's departures, and lose fewer lines to redaction markers. The leak check has less to catch, so a paraphrase that slips past it is less likely.
- **Negative:** the recipe is the experiment's fixed contract, so days run before and after this change ran different recipes. Each record row holds the recipe's SHA-256, so the scoreboards and the blog can tell them apart. A line may still write an answer into `PLAN.md`; B-67's redaction and the independent leak scan stay in place for that.
- **Neutral:** the controller's plan check, which looks for the front matter and the `Self-test` section, and the explainer, which reads the departures from that section, work unchanged.

## Alternatives considered

- Leave the recipe alone and rely on redaction: the published plans keep losing their test and self-test sections to markers.
- Drop the tests from the plan altogether: the plan stops being a design another engineer could build from, which is the recipe's test of a plan.
