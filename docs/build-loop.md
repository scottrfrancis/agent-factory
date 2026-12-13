# The build loop

From B-48 on, the factory's components were built in a Claude Code session on Studio under Scott's Claude subscription, with one subagent in each of the build loop's two roles ([ADR-0013](decisions/ADR-0013-builds-on-studio-subagents.md)). This page describes that loop and the briefs the session wrote for its subagents. The folder [`build-loop/`](build-loop/) holds every validator and solver prompt the session sent, one file per build, exactly as sent apart from the redactions listed at the end of this page.

## The loop

A build starts from its spec section in [`docs/plan.md`](plan.md), which ends with a "Tests for B-NN cover" paragraph listing the cases. The validator subagent writes acceptance tests for those cases on a branch in a git worktree, and every test must fail on the base commit, since a test that passes before the work starts tests nothing new. The solver subagent then writes code until the whole workspace passes, without changing those tests. ADR-0013 puts the validator on Sonnet and the solver on Opus, so the two roles are separate models: N-version programming with an acceptance test.

Neither agent runs cargo on the Mac: 48 of the workspace's tests fail on macOS and pass on dev. A helper script copies the worktree to dev.local with rsync over ssh and runs `cargo test --offline` there in the controller's toolchain container, `af-toolchain:stage0`, which has no network and builds from the vendored crates. That is the same container the controller's own build check uses. Each agent gets its own name for its copy on dev, so builds running in parallel do not collide.

The session then checks the branch as hasami's gate would: no existing test file changed, no out-of-scope path touched (`docs/`, `seed/`, `images/`, `prompts/`, `.github/`, `CLAUDE.md`, `AGENTS.md`, `.gitignore`, `config/litellm.yaml`, `config/proxy-compose.yaml`), and the whole workspace passing on dev. It runs cargo-mutants on the diff and reads the survivors. Most solver briefs from B-49 to B-88 ask the solver to run it as well, and to kill each survivor with a test or say why it is an equivalent mutant. From B-81 the session ran it after the solver. B-81's survivors went to an agent of their own, and B-84's were killed in a later PR that had no subagent brief. The session then opens a PR, merges it under Scott's standing approval, and deploys the controller to dev and the gate to hasami.

A solver may not change, delete or rename a test file that exists, its own build's acceptance tests included. When a spec deliberately changes behaviour that an older test pins, that test is edited by hand in a separate, marked commit, `test(B-NN): ...`, whose body says why:

```text
Hand edits for B-67 (docs/plan.md#publish): the solver may not change an
existing test.
```

For a few edits the session made the change itself, in a commit on the solver's branch, and told the solver to carry on (B-48, B-51, B-52, B-57). For B-59, B-66 and B-67, where many older tests changed, a third agent on Sonnet made the edits from a brief of its own that lists the failing tests and what the build changed. The plan names such an edit beside the spec that causes it, as B-97 and B-102 do.

## The validator's brief

The validator briefs share one shape, though their headings vary:

- Role: "You are the validator for build B-NN." The tests come first, and a separate solver writes the code and may not change them, so the tests are the contract.
- Where: the worktree, its branch and base commit. Work only there, and do not push or open a PR. Read `CLAUDE.md` first: its build rule is the contract.
- The spec: the paragraphs of `docs/plan.md` that define the build, named by their opening words, through its "Tests for" paragraph. One test per case, each named for its behaviour as a sentence.
- What exists: the source files involved, with approximate line numbers, and the existing tests whose fakes, fixtures and worlds to reuse.
- How to test: the dev helper's commands for one test file and for the whole workspace, run outside the Bash sandbox because they use ssh.
- Rules: new test files only, with nothing under `src/` and no out-of-scope path. Drive the behaviour through public entry points that already exist, so the tests compile on the base and fail by assertion, and name any new API they assume. Assert exact values so a stub cannot pass. Use made-up data only, never real puzzle text, inputs or answers. Every test fails on the base for the reason it names.
- Commit: the exact commit message and its trailer lines.
- Report: the commit, each test with how it fails on the base, any API the solver must add, and anything in the spec that was ambiguous and how it was read.

## The solver's brief

The solver briefs mirror the validator's:

- Role: the acceptance tests are written; make them pass without changing them.
- Where: the same worktree and branch, and the commit that holds the acceptance tests.
- The code and the validator's readings: where the behaviour lives, and the interface and readings the tests encode, taken from the validator's report so the solver does not have to rediscover them.
- How to test: one test file, the whole workspace ("the bar"), and the cargo-mutants run on the diff.
- Rules: no existing test file changed and no out-of-scope path touched. A failing unit test first for any behaviour beyond the acceptance tests, the least code that passes, then a tidy-up with the tests green. If a test looks wrong, stop and report it instead of working around it. Stop when the whole workspace passes on dev.
- Commit and report: one commit with a given message, then the commit, the changes file by file, the whole-workspace counts, the mutation counts with each survivor's disposition, and anything the plan should say.

The briefs changed over the week. Those of 6 and 7 December (B-48 to B-68) are long and fully sectioned, place the worktrees in the session's scratchpad, and set a time limit on dev such as "Finish on dev before 20:30 Pacific." From 8 December (B-70 on) the worktrees sit beside the main checkout as `/Volumes/workspace/af-bNN`, mutation runs of up to 80 minutes run in the background, known flaky tests are named, and many briefs end by asking for no puzzle text, inputs or answers in the report. The briefs for B-81 to B-96, on 11 December, are shorter, with sections such as Where, What to write, Checks and Report back, and a word limit on the report. On 13 December (B-98 to B-103) the briefs cite ADR-0013 by path and point to the code to reuse.

## Follow-ups

The session resumed an agent with SendMessage 22 times, and each build file shows them in the order they were sent. Most report a hand edit the session made to a test, often in answer to a question the agent stopped to ask, and tell the agent to carry on. Others stop the agents while the session corrects a spec against the real records and then resume them (B-60), add cases after a spec changed (B-59, B-66), set a constraint or change the scope (B-51, B-55, B-100 to B-102), or report a fix to the dev helper (B-50) or a change to the push step (B-81).

## The builds

The session transcripts for 6 to 13 December hold 104 prompts for 42 builds: 82 briefs and 22 follow-ups. Dates are UTC. Every solver ran on Opus 5.5. Every validator ran on Sonnet 5.5 except those for B-78 and B-79, whose calls named no model and so ran on the session's Opus, and B-84's, whose call named Opus.

| Builds | What they built | Date | Prompts | Validator | PR |
| --- | --- | --- | --- | --- | --- |
| [B-48](build-loop/B-48.md) | Three corrections to the record | 2026-12-06 | 3 | Sonnet | [#165](https://github.com/scottrfrancis/agent-factory/pull/165) |
| [B-49](build-loop/B-49.md) | The submitted rig's crate comes from `main` | 2026-12-06 | 2 | Sonnet | [#167](https://github.com/scottrfrancis/agent-factory/pull/167) |
| [B-50](build-loop/B-50.md) | The gate finishes accepted parts and retries failed merges | 2026-12-06 | 3 | Sonnet | [#164](https://github.com/scottrfrancis/agent-factory/pull/164) |
| [B-51](build-loop/B-51.md) | The explainer runs alongside the next puzzle | 2026-12-06 | 4 | Sonnet | [#173](https://github.com/scottrfrancis/agent-factory/pull/173) |
| [B-52](build-loop/B-52.md) | The explainer runs on Fable 5.2 and asks for the design problem | 2026-12-06 | 4 | Sonnet | [#177](https://github.com/scottrfrancis/agent-factory/pull/177) |
| [B-53](build-loop/B-53.md) | Alarms on spend and run time | 2026-12-06 | 2 | Sonnet | [#186](https://github.com/scottrfrancis/agent-factory/pull/186) |
| [B-54](build-loop/B-54.md) | The omp harness | 2026-12-06 | 3 | Sonnet | [#178](https://github.com/scottrfrancis/agent-factory/pull/178) |
| [B-55](build-loop/B-55.md) | Line G runs on BladeRunner14 through `af-remote` | 2026-12-06 | 4 | Sonnet | [#192](https://github.com/scottrfrancis/agent-factory/pull/192) |
| [B-56](build-loop/B-56.md) | Reruns limited to named rigs | 2026-12-06 | 2 | Sonnet | [#183](https://github.com/scottrfrancis/agent-factory/pull/183) |
| [B-57](build-loop/B-57.md) | Floor lines fall to 0, and the controller shows the write time | 2026-12-06 | 3 | Sonnet | [#176](https://github.com/scottrfrancis/agent-factory/pull/176) |
| [B-59](build-loop/B-59.md) | Ship an answer only when two lines agree | 2026-12-07 | 5 | Sonnet | [#216](https://github.com/scottrfrancis/agent-factory/pull/216) |
| [B-60](build-loop/B-60.md) | Publishing from the records the factory keeps | 2026-12-06 | 6 | Sonnet | [#187](https://github.com/scottrfrancis/agent-factory/pull/187) |
| [B-61](build-loop/B-61.md) | `aoc-publish` reads the real run records | 2026-12-06 | 2 | Sonnet | [#189](https://github.com/scottrfrancis/agent-factory/pull/189) |
| [B-62](build-loop/B-62.md) | No examples or input in published code | 2026-12-06 | 2 | Sonnet | [#195](https://github.com/scottrfrancis/agent-factory/pull/195) |
| [B-63](build-loop/B-63.md) | A G rig that never started is a dropout | 2026-12-07 | 2 | Sonnet | [#218](https://github.com/scottrfrancis/agent-factory/pull/218) |
| [B-64](build-loop/B-64.md) | A closed publish PR no longer blocks the day | 2026-12-07 | 2 | Sonnet | [#198](https://github.com/scottrfrancis/agent-factory/pull/198) |
| [B-65](build-loop/B-65.md) | A hold file, and model server and omp settings as config | 2026-12-07 | 2 | Sonnet | [#221](https://github.com/scottrfrancis/agent-factory/pull/221) |
| [B-66](build-loop/B-66.md) | A rejection holds the part | 2026-12-07 and 08 | 7 | Sonnet | not merged |
| [B-67](build-loop/B-67.md) | Publish every line's code, design files and records | 2026-12-07 | 3 | Sonnet | [#214](https://github.com/scottrfrancis/agent-factory/pull/214) |
| [B-68](build-loop/B-68.md) | The remote runner starts pi and Claude Code as well as omp | 2026-12-07 | 2 | Sonnet | [#222](https://github.com/scottrfrancis/agent-factory/pull/222) |
| [B-70](build-loop/B-70.md) | An empty suite needs agreement across two models | 2026-12-08 | 2 | Sonnet | [#228](https://github.com/scottrfrancis/agent-factory/pull/228) |
| [B-71](build-loop/B-71.md) | A remote seat runs as a plan unit and a build unit | 2026-12-08 | 2 | Sonnet | [#231](https://github.com/scottrfrancis/agent-factory/pull/231) |
| [B-72 to B-74](build-loop/B-72-to-B-74.md) | Fixes from line G's error analysis | 2026-12-08 | 2 | Sonnet | [#238](https://github.com/scottrfrancis/agent-factory/pull/238) |
| [B-77](build-loop/B-77.md) | The publish checks read `\n` escapes | 2026-12-09 | 2 | Sonnet | [#294](https://github.com/scottrfrancis/agent-factory/pull/294) |
| [B-78](build-loop/B-78.md) | Each line's graph runs from `config/graphs` | 2026-12-09 | 3 | Opus | [#255](https://github.com/scottrfrancis/agent-factory/pull/255) |
| [B-79](build-loop/B-79.md) | omp on dev with the proxy as its only provider | 2026-12-09 | 2 | Opus | [#252](https://github.com/scottrfrancis/agent-factory/pull/252) |
| [B-81](build-loop/B-81.md) | A line's files, its two handles and the hold file's migration | 2026-12-11 | 4 | Sonnet | [#263](https://github.com/scottrfrancis/agent-factory/pull/263) |
| [B-82](build-loop/B-82.md) | The line runner `af-line` | 2026-12-11 | 2 | Sonnet | [#265](https://github.com/scottrfrancis/agent-factory/pull/265) |
| [B-83](build-loop/B-83.md) | The controller renders items, fills backlogs and controls lines | 2026-12-11 | 2 | Sonnet | [#266](https://github.com/scottrfrancis/agent-factory/pull/266) |
| [B-84](build-loop/B-84.md) | The rerun consumers, and line G on its own runner | 2026-12-11 | 2 | Opus | [#270](https://github.com/scottrfrancis/agent-factory/pull/270) |
| [B-88](build-loop/B-88.md) | Rig classes, roles and limits from config | 2026-12-11 | 2 | Sonnet | [#261](https://github.com/scottrfrancis/agent-factory/pull/261) |
| [B-95](build-loop/B-95.md) | A running scorecard in each publication and on the README | 2026-12-11 | 2 | Sonnet | [#271](https://github.com/scottrfrancis/agent-factory/pull/271) |
| [B-96](build-loop/B-96.md) | The puzzle gate holds its own lock for the whole run | 2026-12-11 | 2 | Sonnet | [#268](https://github.com/scottrfrancis/agent-factory/pull/268) |
| [B-97](build-loop/B-97.md) | Answers in `records.jsonl`'s text become `[answer]` | 2026-12-11 | 2 | Sonnet | [#273](https://github.com/scottrfrancis/agent-factory/pull/273) |
| [B-98 and B-99](build-loop/B-98-and-B-99.md) | A rig README's chapter link, and the publication log | 2026-12-13 | 2 | Sonnet | [#294](https://github.com/scottrfrancis/agent-factory/pull/294) |
| [B-100 to B-102](build-loop/B-100-to-B-102.md) | omp settings for the laptop test arms | 2026-12-13 | 6 | Sonnet | [#296](https://github.com/scottrfrancis/agent-factory/pull/296) |
| [B-103](build-loop/B-103.md) | `controller delegate` serves requests from a spool | 2026-12-13 | 2 | Sonnet | [#300](https://github.com/scottrfrancis/agent-factory/pull/300) |

The plan's build table runs on past B-68 with builds that were specified and never built: B-58, B-69, B-80, B-85 to B-87 and B-89 to B-93. B-75 and B-76 exist only in open docs PRs, and no build carries the number B-94.

## Redactions

The repo is public, so puzzle text, puzzle inputs and accepted answers stay out of it ([ADR-0008](decisions/ADR-0008-public-code-private-data.md)). Each prompt was checked for those, for secrets and for personal detail before it was published, and the few redactions are marked in place as `[redacted: reason]`:

- [B-62](build-loop/B-62.md): the validator's brief quoted the first lines of day 1's example input, which had leaked into a published test constant.
- [B-60](build-loop/B-60.md): a follow-up quoted a ledger line as an example, and the line held day 4 part 2's accepted answer.

The session's scratchpad path, which named a local temporary folder, appears as `<scratchpad>`.
