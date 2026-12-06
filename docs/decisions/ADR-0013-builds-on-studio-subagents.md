# ADR-0013: Build the factory's components with Claude Code subagents on Studio

- **Status:** Accepted
- **Date:** 2026-12-06
- **Deciders:** Scott Francis
- **Related ADRs:** ADR-0011 (supersedes), ADR-0003 (related), ADR-0010 (related)

## Context

B-00 to B-47 ran through the factory's own build loop (ADR-0011). The validator, Claude Code on Sonnet 5.5, wrote the acceptance tests, rig A, Claude Code on Opus 5.5, wrote the code, and hasami's gate merged the branch. Both seats ran through the LiteLLM proxy on the API credit. By 2026-12-06 rig A's key had spent $83.94 of its $90, against $1.37 for the nine puzzle parts rig A solved on days 2 to 6. The validator's key had spent $25.54 of its $40, of which those days took $0.15. The keys pay for what the factory produces: puzzle runs, suites and explainer chapters. Every dollar a build spends comes out of that.

Scott holds a Claude subscription, which the Claude Code sessions on Studio use, and development already happens on Studio. The factory's tests need Linux: 48 of the workspace's 1,053 tests fail on macOS, and all of them pass on dev in the toolchain container the controller's build check uses.

Scott's direction, 2026-12-06: build the factory with subagents under a subscription session, so the API tokens go to the factory's use. "Ok to build the factory on studio, yet run it on dev."

## Decision

We will build each component from B-48 on in a Claude Code session on Studio under Scott's subscription, with a subagent in each of the build loop's two roles. A validator subagent on Sonnet writes the acceptance tests from the plan's spec section on a branch in a worktree, and they must fail on the base commit. A solver subagent on Opus writes the code until the whole workspace passes, without changing those tests. Both run the tests on dev in the controller's toolchain container (`af-toolchain:stage0`, no network, the vendored crates). The session then checks the branch as hasami's gate would: no existing test file and no out-of-scope path changed, and the whole workspace passing. It runs cargo-mutants on the diff and reads the survivors. It then opens a PR, merges it under Scott's standing approval, and deploys the controller to dev and the gate to hasami. The proxy's keys serve the puzzle rigs, the puzzle validator and the explainer.

## Consequences

- **Positive:** a build spends nothing from the keys, so rig A's and the validator's budgets go to puzzles. The validator and solver stay separate models, the acceptance tests still fail before the work, and the out-of-scope rule still holds. A build does not wait for the controller's pass, so builds on different crates run in parallel.
- **Negative:** components from B-48 on have no factory run record, so their time, tokens and cost are missing from the records the posts draw on. Each PR body gives the subagents' token counts in their place. Hasami's gate does not rebuild the branch in its own clean container: the session that wrote the prompts also runs the checks. Code merges after those checks under a standing approval, with no review by Scott of each PR. Builds draw on the subscription's usage limits, which Scott's other sessions share.
- **Neutral:** the controller's build pass and the gate's build path stay in the code, idle while no build issue is open. The plan's spec sections and the B-NN numbering remain the unit of work.

## Alternatives considered

- Keep building with rig A on the credit: it spends the keys the puzzles need, and rig A had $6 left.
- Run a Claude Code session on dev under the subscription: dev holds a Claude Code login, but a headless agent there runs with full permissions on the host that runs the controller and the proxy, outside the containers the rigs run in.
- Give the factory's build seat a subscription token: the factory would keep building itself and recording each build, but it takes a build of its own, and the build container would reach api.anthropic.com directly, against the rule that a rig reaches only the proxy.
