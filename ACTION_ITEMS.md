# Action items

Open items for building and running the factory. Each id is stable and is the `item_id` announced to Beaufort under project `agent-factory`.

## Open / Active

#### AI-020 · open · since 2026-12-27
Owner: Scott.
Push the three runs that never reached the data repo, and decide on one controller commit. The factory stopped on 2026-12-27 until further notice. Dev's scratch folders were cleared that day, so the git bundles in `~/af/archive/scratch-keepsake-2026-12-27/bundles/` on dev are the only copy of these commits. GitHub has none of them:
- `work__day-03-part-2-i55-1796539665__data.bundle`: `feat(day-03): part 2 from rig-e`, branch `solve/day-03-part-2-rig-e-i55-r1`.
- `work__day-06-part-2-i102-1796547355__data.bundle`: `feat(day-06): part 2 from rig-e`, branch `solve/day-06-part-2-rig-e-i102-r1`.
- `work__day-12-part-1-i464-1797068832__data.bundle`: `feat(day-12): part 1 from rig-h`, branch `solve/day-12-part-1-rig-h-i464-r2`.

Each holds the run's record row, `PLAN.md`, `TRANSCRIPT.md`, run files and crate. To restore one, fetch it into a clone of the data repo (`git fetch BUNDLE 'refs/heads/*:refs/remotes/keep/*'`) and replay the commit onto `main`. The fourth bundle, `orch__sessions__cc-opus-1__work.bundle`, holds `test: kill the mutants left by B-25, B-34, B-35 and B-44` (branch `orch/cc-opus-1`), which `main` lacks; push it as a pull request or drop it.

## Done

#### AI-015 · dropped · since 2026-11-29
Owner: Scott. Closed 2026-12-12.
Decide whether CodeAF joins in week 4 or after the event as a local rig: `codeaf senior-dev` on `workhorse`, against pi on the same model. AoC 2026 ended at day 12 (ADR-0025), with no week 4, and Scott dropped the item: "we didn't get to them".

#### AI-019 · dropped · since 2026-12-04
Owner: Scott. Closed 2026-12-12.
Decide how the proxy's per-rig budgets renew. The LiteLLM keys kept lifetime caps with no `budget_duration` through the event, which ended at day 12 (ADR-0025), and Scott dropped the item: "we didn't get to them".

#### AI-012 · done · since 2026-11-26
Owner: Scott. Closed 2026-12-05.
Revive dev-ai's Ollama as a gateway to Ollama's cloud models, and choose the models and a spend cap. Scott set up the gateway on his Ollama subscription and chose two rigs: E, pi on Kimi K3, and F, Codex on GLM-5.4. Their proxy keys are capped at $15 and $10, and the subscription's monthly credits pay for the tokens. See the plan's Rigs section.

#### AI-013 · done · since 2026-11-26
Scott set Studio to never sleep and to restart after a power loss on 2026-12-04 (`pmset -a sleep 0 autorestart 1`). hasami's `seed/studio-watch.sh` checks oMLX every five minutes and posts to `#factory-talk` when it stops answering and when it recovers.

#### AI-014 · done · since 2026-11-26
Scott judged on 2026-12-04 that the project complies with the Qwen Community Licence: it offers no one else access to the model, so rig C's solutions can be published.

#### AI-011 · done · since 2026-11-26
Scott accepted ADR-0007 on 2026-12-04: synthetic AoC fixtures are committed to the public repo, and recorded pages stay in the private data repo's `fixtures/real/`.

#### AI-010 · done · since 2026-11-26
Scott chose `#factory-talk` in the ScooterSoft Slack on 2026-12-04 for the factory's alerts and morning note. hasami's OpenClaw Slack bot posts there once it is a member of the channel, and the channel ID is `FACTORY_SLACK_CHANNEL` in hasami's env file.

#### AI-008 · done · since 2026-11-26
Scott decided on 2026-12-04 to keep the history of the public `AdventOfCode` repo, so the 2023 inputs stay and nothing is force-pushed. The factory organizes its work by year: everything from this event lives under `2026/`, in the data repo and for the published solutions in the public repo.

#### AI-009 · dropped · since 2026-11-26
Scott may solve some days by hand or in parallel, and that is outside this project (2026-12-04). The factory has no human baseline.

#### AI-004 · done · since 2026-11-26
Scott chose the coded Rust controller on 2026-12-04, which accepts ADR-0005. The controller, gate and helpers are written in Rust, and OpenRig joins in week 2 as a comparison.

#### AI-017 · done · since 2026-11-29
Scott chose Claude Code on Sonnet 5.5 for the validator seat on 2026-12-04. No solver uses that model, it costs half of Opus 5.5 per token, and it shares rig A's harness and image. The cost is a second model family: an Anthropic validator may misread a puzzle the way the Opus solvers do, which AoC then catches as a wrong answer, and `workhorse` could join later as a second validator.

#### AI-006 · done · since 2026-11-26
Scott approved both crate sets on 2026-12-04. The puzzle rigs get `itertools`, `regex` and `rustc-hash`, eight crates in all. The factory gets `serde`, `serde_json`, `toml`, `jiff` with `tzdb-bundle-always`, `regex`, `sha2`, `anyhow`, `thiserror` and `tempfile`, about 50 crates with none compiling C. `ureq` was dropped: the AoC client calls hasami's `curl`, as GitHub calls use `gh`. See the plan's The dependency set.

#### AI-018 · done · since 2026-11-29
Scott decided on 2026-12-04 to run the bootstrap on the Anthropic credit, through the proxy with an API key from the `agent-factory` workspace, and to see where the charges land. B-00 is that check: once it merges, the workspace's spend in the Console is compared with the proxy's figure. `claude -p` signed in with the plan would draw on plan limits instead of the credit (Anthropic's monthly API credits article). The workspace's $200 limit caps the spend, and this cycle's credit expires at 16:00 Pacific on 2026-12-18.

#### AI-003 · done · since 2026-11-26
Scott ran the billing checks on 2026-12-04. Anthropic: the Ultra credit of $200 is unspent and expires 2026-12-18, auto-reload is off, $34.50 of purchased credit remains until 2027-04-20, and the new `agent-factory` workspace has a $200 monthly limit with an email alert at $160. OpenAI: the balance was $0 and auto-recharge was on; Scott turned it off and dropped the OpenAI models (ADR-0012). The readings are in the plan's Budget and credentials section.

#### AI-001 · done · since 2026-11-26
Scott created the factory's AoC account on 2026-12-04 by logging in as `hasami-scootersoft`, which sits on no private leaderboard (ADR-0004). Its session cookie is `AOC_SESSION` in `~/.config/agent-factory/env` on hasami (mode 600, outside every checkout), beside `AOC_USER_AGENT`, and AoC answered it as that account.

#### AI-007 · done · since 2026-11-26
The gate submits unattended (Scott, 2026-11-29), once its own rebuild prints the answer dev commented, and the factory comments only answers that pass its validator (ADR-0010).

#### AI-016 · done · since 2026-11-29
Scott decided on 2026-11-29 that hasami acts on GitHub as `hasami-scootersoft` and told hasami's session to swap its tokens. Scott's gh login belongs to the factory on dev.local, which pushes code work and nightly results as Scott (ADR-0009).

#### AI-002 · done · since 2026-11-26
Scott accepted ADR-0008 on 2026-11-29: both repos on GitHub under his personal account, `agent-factory` public and `agent-factory-data` private, with hasami's account as a collaborator on both. hasami's Claude session is creating them.

#### AI-005 · done · since 2026-11-26
The local rig uses Studio's oMLX (Qwen3.8-Flash-Next, alias `coder`) as its primary local model (Scott, 2026-11-26). dev-ai's `workhorse` joins as a second local rig in week 1.
