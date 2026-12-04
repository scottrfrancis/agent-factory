# ADR-0006: Contain rigs on a Docker internal network, and adopt Agent Substrate under AX if its spike passes

- **Status:** Proposed
- **Date:** 2026-11-26
- **Deciders:** Scott Francis (pending the Saturday spike)
- **Related ADRs:** ADR-0005 (related)

## Context

Rigs run agent-written code unattended overnight with access to model APIs. Fairness also requires that they cannot reach the web, where solutions appear soon after each unlock. Greg Herlein, agentdev's author, recommended dropping agentdev in favor of Agent Substrate and AX on 2026-11-06. Blogs note 05 found that Substrate (1.0) and AX (pre-1.0) provide gVisor or microVM sandboxes, egress policy and credentials injected outside the sandbox. It also found that AX gives no completion signal, ships no harness images, and needs Linux 6.8 or later, at least 4 GiB of RAM, and a kind cluster with Substrate.

## Decision

We will run night one with each rig in a Docker container on an internal network whose only other member is the LiteLLM proxy. A half-day spike on Saturday tests Substrate under AX against five conditions in the build plan. If it passes, AX runs on night one. If not, AX joins in week 2 as the containment comparison.

## Consequences

- **Positive:** night one depends only on Docker, which is already known. The runner trait lets the switch happen without touching the controller, gate or record.
- **Negative:** a plain container shares the host kernel, and the rig holds a proxy key.
- **Neutral:** the spike's result is recorded as a new ADR that accepts or rejects AX for night one.

## Alternatives considered

- agentdev: dropped on its author's advice.
- NVIDIA OpenShell and Docker Sandboxes (blogs note 04): kept as later comparisons.
- No containment: unacceptable for unattended runs and for fairness.
