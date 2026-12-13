# B-98 and B-99

These builds share one set of prompts.

- B-98: A rig's `README.md` is published with its chapter link pointing at the day's `book.md`. Spec: [Publish](../plan.md#publish) in the plan.
- B-99: A publication that fails or leaks writes its reason to `logs/aoc-publish.log`. Spec: [Publish](../plan.md#publish) in the plan.

Merged in [#294](https://github.com/scottrfrancis/agent-factory/pull/294), with B-77.

The prompts below are in the order the session sent them. Times are UTC.

## Validator, 2026-12-13 17:28 UTC, Sonnet 5.5

````text
You are the validator in the agent factory's build loop (ADR-0013 in /Volumes/workspace/agent-factory/docs/decisions/ADR-0013-builds-on-studio-subagents.md). Write acceptance tests for two publisher builds, B-98 and B-99, from their spec sections, in the worktree /Volumes/workspace/af-pub (branch fix/publisher-b77-b98-b99). A solver will write the code afterwards and may not change your tests, so the tests are the contract.

## The specs
Read docs/plan.md in the worktree: the paragraphs starting "B-98 points a published rig's `README.md`" and "B-99 makes a failed publication say why", each with its "Tests for B-98/B-99" paragraph. Each "Tests for" paragraph lists the cases; write one test per case, named for the behaviour.

## Where and how
- Crate: crates/aoc-publish (the `aoc-publish` helper; main.rs and publication.rs hold the behaviour). Read the existing integration tests and reuse their fixtures and helpers instead of inventing new ones: tests/b67_every_line.rs (B-67's fixture data repo, ledger, fake `gh`, puzzle cache, published tree), tests/b60_publish_records.rs (failure paths that print `failed`, and how a run's stdout, stderr and exit code are captured), tests/b97_records_redaction.rs and tests/b95_common/ (a shared fixture module you can copy the pattern of). Running the helper binary as the existing tests do (env AF_HOME, AOC_DATA_DIR, AF_PUBLIC_DIR, AF_NOW, a fake gh on PATH) is the right level.
- New files only: tests/b98_readme_chapter_link.rs and tests/b99_failure_log.rs. You may add a shared module under tests/ if you need one. Do not change, delete or rename any existing file, and touch nothing outside crates/aoc-publish/tests/.
- For B-98, the crate README the explainer writes looks like: "# rig-a, day 5\n\n- [Decision record](DECISION.md): ...\n- [The day's chapter](../../../book/day-05.md): the principle, and this rig's design beside the others'.\n" (see crate_readme in crates/controller/src/explainer.rs). The data repo path is 2026/rigs/<rig>/day-DD/README.md; the public path is 2026/day-DD/<rig>/README.md and the chapter is 2026/day-DD/book.md.
- For B-99, the log is AF_HOME/logs/aoc-publish.log. Check the line's parts (an RFC 3339 UTC time to the second, the word, `backfill DD` or `nightly`, the message) without pinning the exact message text beyond what the spec says it contains. For the leak case, assert the line holds the path and does not hold the fixture's accepted answer.
- Fixture answers are fake; still never print a real AoC answer.

## Running tests
Tests run on dev.local in the toolchain container, never on this Mac:
  bash <scratchpad>/devtest4.sh /Volumes/workspace/af-pub val98 test -p aoc-publish --test b98_readme_chapter_link
(the NAME argument, here val98, picks the remote copy; use val98 for both builds, and only that name: another run uses `pub`). ssh to dev needs the Bash tool's dangerouslyDisableSandbox: true. The first build there takes several minutes.

Every new test must compile and must FAIL on the current branch head (the code for B-98 and B-99 does not exist yet), each for the reason the spec gives, not from a fixture mistake. A test that passes on the base is not a test of the build: fix or drop it, and say so. Also check the existing aoc-publish tests still pass (no fixture you added breaks them).

## Committing
Commit in the worktree, one commit per build: "test(B-98): acceptance tests for the README chapter link" and "test(B-99): acceptance tests for the publication log", each ending with these two lines:
Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>
Claude-Session: https://claude.ai/code/session_018L7q4g5vm5ZjXcogUapyde
git commit in that worktree needs dangerouslyDisableSandbox: true (its index lives under the main checkout's .git/worktrees). Do not push, and do not touch other worktrees or branches.

## Report
Reply with: the commits, the list of tests per build and for each the failure it shows on base (one line each), any case you could not test and why, and anything in the specs you found ambiguous.
````

## Solver, 2026-12-13 17:31 UTC, Opus 5.5

````text
You are the solver in the agent factory's build loop (ADR-0013, /Volumes/workspace/agent-factory/docs/decisions/ADR-0013-builds-on-studio-subagents.md). Write the code for two publisher builds, B-98 and B-99, in the worktree /Volumes/workspace/af-pub (branch fix/publisher-b77-b98-b99), until the whole workspace's tests pass.

## The contract
- Specs: docs/plan.md in the worktree, the paragraphs starting "B-98 points a published rig's `README.md`" and "B-99 makes a failed publication say why".
- Acceptance tests, already committed by the validator: crates/aoc-publish/tests/b98_readme_chapter_link.rs, b99_failure_log.rs and b98_common/mod.rs. They fail now and must pass. You may not change, delete or rename any test file, these or any existing one: a branch that does is rejected as out-of-scope.
- The project's CLAUDE.md (/Volumes/workspace/agent-factory/CLAUDE.md, "Builds" rule) is your contract too: stay in the workspace, build offline with the vendored dependencies, touch no path under docs/, seed/, images/, prompts/, .github/, config/litellm.yaml, config/proxy-compose.yaml, CLAUDE.md, AGENTS.md or .gitignore. Note anything the plan should say in your final message instead.

## Where the code goes
crates/aoc-publish. main.rs prints the one word and maps errors (it prints `failed` and the error on stderr today); publication.rs assembles what is published (DESIGN_FILES, including README.md, are copied per line, and the chapter goes to `{dir}/book.md`); redact.rs and blacklist.rs hold the redaction and checks (B-77 just landed there).
- B-98: when a rig's README.md is copied to the public tree, replace each link target `../../../book/day-DD.md` for the published day with `../book.md`, inside `](` and `)` only, every other byte unchanged, before redaction and the checks. The data repo's file is not touched.
- B-99: each run that prints `failed` or `leak` appends one line `<UTC RFC 3339 time to the second, Z suffix> <word> <request> <message>` to `$AF_HOME/logs/aoc-publish.log` (AF_HOME defaults to ~/af, as main.rs resolves it), request `nightly` or `backfill DD` with two digits, message as stderr shows it with line breaks replaced by spaces, line ending in a newline. Create the directory and file when missing, append, never truncate. Write nothing for any other word (including `usage`). A log that cannot be written changes nothing about stdout, the exit code or stderr. For the time, use the same clock the helper already uses (AF_NOW when set, else the system clock), unless the tests demand otherwise. Keep it small: a function in main.rs or a small module, with unit tests where they help.
- The helper's output must stay one validated word (ADR-0001). Never print an answer.
Write the least code that passes, then tidy it with the tests green. Follow the crate's existing style (doc comments that say what is, the error enum, no new dependencies unless already vendored).

## Running tests
On dev.local in the toolchain container, never on this Mac:
  bash <scratchpad>/devtest4.sh /Volumes/workspace/af-pub sol98 test -p aoc-publish --test b98_readme_chapter_link
  bash <scratchpad>/devtest4.sh /Volumes/workspace/af-pub sol98
(the second form runs the whole workspace, `cargo test --offline --workspace`, which is the build's pass condition; use only the NAME sol98). ssh to dev needs the Bash tool's dangerouslyDisableSandbox: true. Whole-workspace runs take several minutes; run focused tests while iterating and the whole workspace at the end. Also run `cargo clippy` there if the image has it (`devtest4.sh ... test` passes its arguments to cargo test only; for clippy use ssh dev.local and the same docker run line as devtest4.sh with `cargo clippy --offline -p aoc-publish --all-targets`), and fix warnings in code you wrote.

## Committing
In the worktree, one commit per build, code only: "feat(B-98): publish a rig README's chapter link as ../book.md" and "feat(B-99): log why a publication failed or leaked" (adjust wording if needed, Conventional Commits, under 72 characters), each ending with:
Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
Claude-Session: https://claude.ai/code/session_018L7q4g5vm5ZjXcogUapyde
git commit there needs dangerouslyDisableSandbox: true. Do not push, and do not touch other worktrees or branches.

## Report
Reply with the commits, the whole-workspace result on dev (passed and failed counts), the files you changed, and anything the plan should say.
````
