# ADR-0011: Have the factory build itself from a hand-built seed

- **Status:** Superseded by ADR-0013
- **Date:** 2026-11-29
- **Deciders:** Scott Francis
- **Related ADRs:** ADR-0002 (related), ADR-0005 (related), ADR-0009 (related), ADR-0010 (related)

## Context

The factory needs a controller, a gate, intake, publishing and their shared types before the first live night. The series studies software factories, and the guide it ends with tells readers how to start one. A factory that builds software from issues can build its own components, given a loop that runs them. Scott's direction: the very first instantiation of the factory builds the factory.

## Decision

We will build by hand only a seed: the LiteLLM proxy, the build image, the rig network, and two shell scripts that run the issue loop on dev and on hasami. Every factory component then arrives as a build issue in the public repo and goes through the same loop as a puzzle. The validator writes acceptance tests from the plan's spec section, and they must fail on the base commit. A solver rig makes the whole workspace pass, and hasami's gate repeats both checks before it merges. As the built controller and gate merge, they replace the seed scripts, and a final build issue deletes the seed.

The approach is compiler bootstrapping, with a hand-built stage 0 that the system replaces with its own output, and the seed retires piece by piece as in Martin Fowler's Strangler Fig.

## Consequences

- **Positive:** the issue loop runs a dozen times before the first puzzle. The posts get a measured account of a factory building itself, with time, tokens and cost per component. Test-first holds by construction, since the gate rejects acceptance tests that pass before the work.
- **Negative:** the build spends model budget before any puzzle (AI-018). The gate merges agent-written code without human review, and that code becomes the controller that holds Scott's gh login, so a case the validator missed is a gap in a component with that token. The whole build has one day, so night one may run later as a backfill. An ambiguous section of the plan produces an ambiguous component.
- **Neutral:** the seed is shell, an exception to Rust-first (ADR-0002) that lasts until B-11 deletes it. The factory's dependency set is fixed before the build and vendored offline (AI-006).

## Alternatives considered

- Build the components by hand in Claude Code sessions: quicker to start, and the factory's first run is a live puzzle on plumbing nothing has exercised.
- Use OpenRig or CodeAF as the first factory: another stack to learn before night one, and the series loses its own factory's record of building itself.
