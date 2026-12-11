# ADR-0021: Each line drains its own backlog, under factory, line and rig controls

- Status: Accepted
- Date: 2026-12-11 (proposed 2026-12-09)
- Deciders: Scott
- Related ADRs: ADR-0005 (related), ADR-0017 (amends), ADR-0018 (related), ADR-0020 (amends)

## Context

The controller runs in lockstep. Each tick runs a build pass and then a puzzle pass. The puzzle pass takes the open parts one at a time, runs every seated line on a part in parallel, and waits for all of them before it starts the next part (`Part::round`). Only the explainer runs detached (B-51). The slowest line sets the pace for every line, and ADR-0017 records the cost for line G: "a G seat holds the controller's pass," so G's evals compete with the floor's reruns.

That coupling ended an eval campaign on 2026-12-09. The before-and-after campaign for line G planned 153 runs, 20 to 30 hours of the laptop. It needed a deploy freeze, because a controller deploy restarts the pass and changes the controller binary that each run's settings pinned, and the freeze held up B-78 and the graph experiments. Scott closed the campaign after six runs. ADR-0017 had rejected a second controller for G as "more moving parts for a few hours of seats a day".

B-78 makes a line a graph of sessions (ADR-0020), and the graph experiments rerun every part of days 1 to 9 three times on each line. Those runs queue in the same pass as everything else.

## Decision

We will give each line its own backlog and output queue, and each line will drain its backlog whenever it is running, independently of the controller's pass (Scott, 2026-12-09). We will build this into the coded controller, with one runner process per line, as `docs/line-backlogs.md` designs it, after a bake-off against Gas City, OpenRig, OpenAI Symphony, StrongDM Attractor and AX on Agent Substrate found that none offers the backlog, the containers and `af-remote`, the GitHub boundary and a pinned line together.

The controller fills and edits the backlogs and drains the output queues, and it does not synchronize with the lines. A line sees a change at its next item boundary. The controller can put live or other priority work at the front of a backlog, and it can reset a line, which aborts the item in progress so the line takes the next one.

Control has three levels: the factory, the line and the rig (Scott, 2026-12-09). A run starts only when its factory, its line and its rig are all running. Stopping at any level starts nothing new and lets running work finish, as `STOP` does today. The factory level is the existing `STOP` file, and a line's state takes over from the `HOLD` file. A rig is one position on a line, named by the line's letter and a number (B3, G1), as the series names positions. Hosts and model servers are not a control level, so ADR-0018's alternation of lines C and D on `coder` stands.

Five rules make the unsynced queues safe:

1. Each file has one writer. Only the controller writes a backlog and the controls, only the line writes its results and its output queue, and each consumer writes only its own verdicts.
2. Every write is atomic: a whole file is renamed into place, and a line appended to the backlog's log is written in one call.
3. An item is done when it has a result. The line takes the first item in its backlog with no result and never removes items, so a crash or a redeploy recovers by reading the files again. This is the backlog-query rule of the medallion-ingest-pipeline pattern in dot-patterns.
4. Items name their dependencies. A part 2 names its part 1 item, and the line passes over an item whose dependency has no result yet, so order in the file carries priority and nothing else.
5. A reset names the item it aborts, and a reset for an item that is not running does nothing. The aborted item gets a result marked `reset`, which is not a failure and is never checked. To run it again, the controller adds it back with a new run number.

Each backlog item is a GoF Command that carries everything its run needs, rendered when it is added: the issue, the day and part, the run number, the starting crate for a part 2, the line's graph resolved into its sessions with their prompt layers, and the factory commit those were rendered from, which pins an eval item's settings. The controller's operations then compose. Priority next is an insert at the front, priority now adds a reset, and preemption also adds the aborted item back behind the priority item.

The line's runner runs the sessions and hands over the crate. Building it and checking it against the suite, the input and the bounds move to a controller consumer, since the suite and the bounds change while lines run; this amends ADR-0020's `inspect`, which becomes the hand-off. The gate step, the consensus step (B-59, B-66, B-70) and the explainer consume the output queues. Each consumer's backlog is the finished runs that lack its verdict, so a consumer that was down catches up when it returns.

Each line's runner is a systemd user unit of its own, started by systemd and pinned to its own binary, so a controller deploy leaves every line's running item alone and an eval campaign's line stays on one version. Line G is the pilot. The puzzle pass retires only after lines B and C and then the floor have moved, and before the live floor resumes.

## Consequences

- **Positive:** a slow line no longer sets the floor's pace, and G's evals and the graph experiments run side by side. A line's runner stays pinned while the rest of the factory deploys, which an eval campaign needs. Consumers survive outages. Live parts, reruns and eval campaigns become one mechanism, items in a backlog, in place of `rig:` labels in the pass, the hold file and campaign scripts that move dev's checkout between settings.
- **Negative:** the factory gains per-line state on disk that can drift from the issues. Consensus becomes a consumer that waits for two lines' outputs on a part, where today it is a step inside the pass. Each runner, and no longer only the controller, starts containers on dev, so the rule that only the controller holds the GitHub login rests on the runner's code and tests, as it does for the controller today. The run record, the Control Tower and the controller's tests all assume the pass and move with it, over about seven builds.
- **Neutral:** the GitHub boundary holds, since only the controller reads issues, pushes crates and comments. The issue stays the job order and the part's record. ADR-0017's hold of line G off the floor stands, and its reason, that a G seat holds the pass, goes away.

## Alternatives considered

- A second controller for line G only, pinned to a commit and taking only G's issues by label, a Bulkhead. It isolates G with no new code and leaves the rest of the floor in lockstep. It is kept as an interim for the closed campaign, until G's runner lands.
- Run G's seats detached, as B-51 runs the explainer. G stops holding the pass, but a controller deploy still changes a campaign's runs partway through.
- Line runners as tasks inside a long-running controller: one process boundary, but every controller deploy restarts every line.
- Gas City for the queue and control layer: drained suspends at city, rig and agent level and code-owned formulas, but ordering only by priority and age, no reset verb, tmux and a supervisor beside the controller, and the containers, `af-remote` and records left to an `exec:` script of ours. A half-day spike can measure it for the series.
- OpenRig: per-seat queues, but its stops kill running work and its one-shot runs and workflow steps exclude omp, pi and remote hosts.
- OpenAI Symphony: one tracker-backed queue per instance and reset by issue state, but Codex's app-server only, no stages, and it holds the tracker's credential.
- StrongDM Attractor: a specification of the graph inside a line, close to ADR-0020's, with no queue, stop or reset. Its checkpoint after each node is worth taking later.
- AX on Agent Substrate: a sandbox launcher with no queue, no completion signal and no SSH execution, on Kubernetes. It stays a containment candidate under the runner Strategy (ADR-0006).
