# Example: a line for feature work

`graph.toml` is a line in the graph format of [ADR-0020](../../../docs/decisions/ADR-0020-lines-are-graphs-in-configuration.md) for building a feature request instead of solving a puzzle:

1. **F1, spec**: Claude Code on Opus writes `SPEC.md` from the request. A person approves it.
2. **F2, acceptance**: Claude Code on Sonnet writes acceptance tests from `SPEC.md` alone, each failing on the code as it stands, and lists them in `ACCEPTANCE.md`.
3. **F3, build**: Claude Code on a local coder model builds the change until those tests pass, without touching them.
4. **F4, review**: Claude Code on a local model reviews the change against `SPEC.md` and `ACCEPTANCE.md`, and can send it back to F3 once.
5. **inspect**: the factory's own check of the result.

The acceptance step follows the factory's build contract (`CLAUDE.md`, and ADR-0013's validator and solver): tests come from the spec alone, they must fail on the base commit, and the builder may not edit them.

## What runs today

- The graph parses and passes `controller check-graphs` and `controller check-config` when a line named `rig-f` points at it. Node ids carry the line's letter, so rename F1 to F4 for a line with another name.
- An op is a name. Each node's prompts are `prompts/recipe/<op>.md` and `prompts/user/<harness>-<op>.md`, so `spec` and `acceptance` need only the files under `prompts/` here, and no code. A graph has exactly one `build` node.
- To try the graph, copy it to `config/graphs/feature.toml`, copy `prompts/` here into the repository's `prompts/`, and point a line at it in `config/rigs.toml`. The `build.md` and `review.md` here replace the puzzle versions, so keep them apart from a factory that still solves puzzles.

## What needs code before it runs end to end

The controller around the graph is built for Advent of Code, so this line shows the shape and stops short of running on a real request:

- **Intake.** Work arrives as one issue per puzzle part, and a seat gets the puzzle and its input under `/puzzle`. A feature intake would open an issue per request and put the request at `/puzzle/request.md`, which the spec recipe reads.
- **Placeholders.** The user templates the controller fills take `{year}`, `{day}` and `{part}`. The templates here use only `{feedback}`.
- **Approval.** No node waits for a person. The acceptance recipe refuses a spec whose first line is not `status: approved`, which ends the run at F2 until someone approves the spec and starts it again.
- **Inspection and the gate.** `inspect` checks a single binary against the puzzle's examples, and the gate submits the answer to AoC. For features, inspection would run the whole test suite and confirm the acceptance tests are unchanged, and a person or a merge rule would take the gate's place.
