# ADR-0023: Line H runs Claude Code on line G's model on BladeRunner14

- Status: Accepted
- Date: 2026-12-11
- Deciders: Scott
- Related ADRs: ADR-0014 (related), ADR-0016 (related), ADR-0017 (related), ADR-0021 (related)

## Context

Line G runs omp on Qwen3.6-35B-A3B, served by llama.cpp on BladeRunner14 (`qwen3.6-35b-a3b-mtp`). Against lines C and D it changes the hardware, the model and the harness at once, so a difference in its results cannot be put down to any one of them. The floor's other pairs each change one thing: A and B differ only in harness on Opus, and C and D only in harness on Studio's `coder`. The laptop has no such pair.

The laptop side already runs Claude Code. B-68 gave `af-remote` the pi and Claude Code harnesses beside omp. A Claude Code seat points `ANTHROPIC_BASE_URL` at the laptop's model server on `af-g`, and the rig image on the laptop holds Claude Code 2.1.336, as G's run records show.

## Decision

We will add line H: line G with Claude Code in place of omp (Scott, 2026-12-11: "clone line G into a new line H, but substitute the Claude code harness for OMP"). Rig H is `rig-h = { class = "claude-code-qwen-mtp", provider = "llama", host = "bladerunner" }`, with the class `claude-code-qwen-mtp` holding G's model, so H and G share the model, its server, its settings and the host, and differ only in harness.

- H is off the floor, as G is (ADR-0017). It runs reruns limited to rig H, after the floor's day.
- H and G never run at the same time. They share one llama.cpp server, and `af-remote` restarts the model container when a seat's server settings differ from those of the running one, so two seats at once could end each other's runs.
- H is published like every line (ADR-0016): `config/publish.toml` names `rig-h`.
- H stays on the puzzle pass. Line G is ADR-0021's pilot on its own runner; H moves to a runner with the lines that follow it.
- H uses no proxy key, since its model is the laptop's.

## Consequences

- Positive: G against H measures the harness on one local model, as A against B does on Opus and D against C on `coder`.
- Negative: the laptop's time per day doubles, since H's parts run after G's and never beside them. The days before H joined have no H results until H reruns them.
- Neutral: the scorecard (B-95) and the tower show H from its first row. Days published before H's reruns show H only in the scorecard unless they are published again.

## Alternatives considered

- Run Claude Code as a variant of line G: G's history would then mix two harnesses, and its results would no longer compare with its earlier days.
- Run H on dev-ai's `workhorse`: that is a different model from G's, so the pair would change two things again.
