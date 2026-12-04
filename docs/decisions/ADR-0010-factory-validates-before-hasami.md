# ADR-0010: Validate every answer in the factory before hasami submits it

- **Status:** Accepted
- **Date:** 2026-11-29
- **Deciders:** Scott Francis
- **Related ADRs:** ADR-0009 (related), ADR-0001 (related)

## Context

Several rigs solve each part. An AoC puzzle embeds one or two worked examples, and a wrong submission costs a cooldown and counts against the factory. When AoC rejects a numeric answer it often says the answer is too high or too low. Scott wants the factory to be self-contained and to hand hasami an answer only when it is confident in it. hasami is the final validator, and the factory carries its own.

## Decision

We will add a validator to the factory on dev. A validator rig, separate from the solver rigs, turns the puzzle's examples into formal tests and adds the tests it can infer from the text. The controller runs every solver's binary against that suite and comments on the issue only an answer that passes it.

Each piece of AoC feedback becomes a test the controller writes itself: below every answer called too high, above every answer called too low, and unequal to every rejected answer. Several rejections narrow the range the answer can lie in. After a rejection the validator re-reads the puzzle and revises its tests, and the solvers whose answers the suite now rules out rerun with the feedback in their prompt. hasami submits unattended once its own rebuild prints the same answer.

The arrangement is N-version programming with an acceptance test, as in Randell's recovery blocks: several independent versions, and a separate test that an output must pass before it is used.

## Consequences

- **Positive:** most wrong answers stop on dev, where they cost tokens and no submission. The feedback range narrows with each rejection. The record separates who wrote the tests from who wrote the solution.
- **Negative:** the validator is one more run per part, with its own cost. A validator that misreads the puzzle can pass a wrong answer or block a right one, so its suite is scored against the accepted answer like any rig's work. Reruns split success into first-attempt and later measures. Several submissions per part need a higher line-stop cap.
- **Neutral:** the harness and model in the validator seat are AI-017. Agreement between solvers is recorded beside the validator's verdict.

## Alternatives considered

- hasami submits when two rigs agree: agreement is the only check, and two rigs on one model fail together.
- Each solver's own tests only: a rig that misreads the puzzle writes tests that share the misreading.
- No reruns after feedback: the bound AoC gives goes unused.
