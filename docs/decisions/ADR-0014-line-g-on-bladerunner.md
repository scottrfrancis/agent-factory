# ADR-0014: Run line G's rig on BladeRunner14, driven from dev over SSH

- **Status:** Accepted
- **Date:** 2026-12-06
- **Deciders:** Scott Francis
- **Related ADRs:** ADR-0001 (related), ADR-0006 (related), ADR-0013 (related)

## Context

Scott wants a seventh line, G, for its time and accuracy against the other six: oh-my-pi (`omp` 19.1.1, a fork of pi) on BladeRunner14's local model, Qwen3.6-35B-A3B with multi-token prediction, served by llama.cpp across the laptop's 8 GB RTX 4070 and 64 GB of RAM. The laptop's runbook measured about 47 tokens a second of decode and 300 of prefill. Every other rig runs in a container on dev whose only reachable host is the LiteLLM proxy. The laptop is Scott's admin surface: it roams, sleeps, and serves its model on loopback only. Scott chose on 2026-12-06 to run the whole rig on the laptop: "i want it to run on bladerunner, but be controlled from dev."

## Decision

We will run line G's seats on BladeRunner14, started and collected by the controller on dev over SSH. Dev's key on the laptop is restricted to a forced command, `af-remote`, a helper that takes no free arguments, as ADR-0001 requires of hasami's helpers. It answers four requests: run a seat from a bundle on standard input and stream the harness's events back, return the run's workspace, stop the model, and report versions. On the laptop the rig's container and a llama.cpp server container share an internal Docker network and nothing else, so the model server is the only host the rig can reach, and the rig holds no key because the local model needs none. The helper holds the laptop awake while a run or the model is up and stops the model when no seat of line G remains. When the laptop does not answer, G's seat is recorded as a dropout and the other lines carry on.

## Consequences

- **Positive:** line G compares a laptop GPU with Studio's oMLX (rigs C and D) and adds a fourth harness, under the same recipe, records and gate. Its model calls cost nothing, and the laptop opens no listening port.
- **Negative:** the line depends on a roaming laptop that sleeps, so it drops out whenever the laptop is away or off. Its wall time on dev includes the transfer to and from the laptop, so the row also keeps the container's own times. Its model calls bypass the proxy, so no key meters them, and its tokens come from omp's stream. The forced command and the helper become part of the containment, on the machine Scott uses every day.
- **Neutral:** the runner gains a second Strategy beside the Docker runner, a first step toward the AX runner the plan names. CLAUDE.md's rule that a rig reaches only the proxy names line G's model server as its one exception.

## Alternatives considered

- Only the model on the laptop, reached through a tunnel from dev, with omp in a container on dev: simpler, but Scott wants the whole line on the laptop.
- llama-server on the LAN with an API key: opens a port on a laptop that joins other networks.
- A LiteLLM proxy on the laptop too: keeps the proxy-only rule, at the cost of a service whose keys and budgets meter a model that costs nothing.
