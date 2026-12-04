# ADR-0012: Run no OpenAI models

- **Status:** Accepted
- **Date:** 2026-12-04
- **Deciders:** Scott Francis
- **Related ADRs:** ADR-0003 (amends), ADR-0010 (related)

## Context

ADR-0003 capped OpenAI spend at an $80 prepaid balance with auto-recharge off. The plan spent it on Codex and pi with one OpenAI model from night two, OpenAI seats in week 2 and metering checks, about $73 in all. The billing check on 2026-12-04 (AI-003) found a balance of $0, from a prepaid block more than a year old, and auto-recharge on, refilling to $50 up to $100 a month. Scott turned auto-recharge off.

## Decision

We will run no OpenAI models. dev.local holds no OpenAI key, the proxy routes to no OpenAI model, and the budget has no OpenAI line. Codex, and pi with an OpenAI model, leave the rig schedule.

## Consequences

- **Positive:** one cloud provider to meter, cap and reconcile, and no OpenAI charge can reach Scott's card.
- **Negative:** the series loses its second harness comparison, Codex against pi on one OpenAI model, and pi runs two model families instead of three. The validator seat (AI-017) has fewer families that differ from the solvers' to choose from: the local open models, and Ollama's cloud models if AI-012 approves them.
- **Neutral:** ADR-0003's Anthropic cap and its three levels of guardrails stand. Bringing OpenAI back takes a funded balance with auto-recharge off, and a new ADR.

## Alternatives considered

- Buy $80 of credits, as ADR-0003 planned: Scott chose to skip the OpenAI models.
- Keep auto-recharge on with its $100 monthly limit: that limit charges the card, so it is no hard stop.
