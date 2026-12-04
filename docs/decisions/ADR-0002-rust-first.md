# ADR-0002: Require Rust solutions first, built offline against a vendored crate allowlist

- **Status:** Accepted
- **Date:** 2026-11-26
- **Deciders:** Scott Francis

## Context

The series compares harnesses and models on a fixed language, and adds languages later as a separate axis. The author's 2023 and 2024 AoC solutions are Rust (17 crates), and the author sees no value in Python or Java for this work. Rigs run on a network that reaches only the metering proxy, so cargo cannot fetch crates during a run. Frontier rigs may solve most parts in an easy language, which would bunch success rates near the top.

## Decision

We will require every rig to write its solution in Rust, as a cargo binary that reads `input.txt` and prints the answer, with tests from the puzzle's examples. The rig image vendors a short crate allowlist and cargo runs offline, so any dependency outside the list fails the build. Go and then C++ follow after the event, on one rig.

## Consequences

- **Positive:** the compile-and-fix loop should spread success rates, local models most of all. The dry runs reuse the author's Rust solutions for known answers. The allowlist is enforced by the build, not by a request in the prompt.
- **Negative:** Rust runs cost more tokens than Python would; the budget assumes about 50% more. The image has to carry the toolchain and the vendored crates. Build time adds to wall time, and gVisor may slow it further.
- **Neutral:** the allowlist needs approving (AI-006). The shared library becomes a `common` crate in each rig's cargo workspace.

## Alternatives considered

- Python: rejected by the author.
- A different language each day: confounds the puzzle's difficulty with the language.
- Network access to crates.io during runs: reopens egress that the containment design closes.
