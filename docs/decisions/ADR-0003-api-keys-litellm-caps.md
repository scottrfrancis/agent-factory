# ADR-0003: Run every frontier rig on an API key through LiteLLM, within initial caps of $200 Anthropic and $80 OpenAI

- **Status:** Accepted; the OpenAI cap and the OpenAI rigs are withdrawn by ADR-0012
- **Date:** 2026-11-26
- **Deciders:** Scott Francis

## Context

The comparison needs token counts and cost from one place, whatever the harness. Anthropic's [legal and compliance page](https://code.claude.com/docs/en/legal-and-compliance.md) reserves subscription OAuth for Anthropic's own applications, which rules it out for pi, and ties plan limits to ordinary individual use. The author's Anthropic plan comes with a monthly API credit of $200 that expires at the end of each billing cycle and stops requests when spent, unless purchased credits or auto-reload exist ([monthly API credits](https://support.claude.com/en/articles/17154008-monthly-api-credits-for-max-ultra-and-team-plans)). The author holds an $80 prepaid OpenAI balance.

## Decision

We will run every frontier rig on an API key: Anthropic keys from a dedicated Console workspace, and the prepaid OpenAI balance. All model traffic, local included, goes through a LiteLLM proxy on dev.local. Guardrails sit at three levels: the provider (the credit and the balance, with auto-reload and auto-recharge off, and a workspace limit), the proxy (budgets per provider and per rig), and the controller (a token cap and a wall-clock limit per run). The initial caps are $200 per Anthropic billing cycle and $80 on OpenAI. Claude Code runs as `claude -p --bare` with `ANTHROPIC_API_KEY`.

## Consequences

- **Positive:** metering is uniform across harnesses. The terms question around subscription automation does not arise. The provider limits are hard stops.
- **Negative:** every frontier run spends credit, and the caps limit repeats. Cost figures from Claude Code and the proxy are list-price estimates that need reconciling with the billing pages.
- **Neutral:** after night two the controller re-projects the month, and if either cap's projection passes 80%, repeats go first. The billing checks are AI-003.

## Alternatives considered

- Claude Code on a subscription token: draws on plan usage instead of credit, but splits the metering and leaves the terms question open.
- Each harness reporting its own tokens: counts differ by harness and some hide reasoning tokens.
