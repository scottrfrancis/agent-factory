# ADR-0020: A line's shape is a graph in configuration, run by the controller

- Status: Accepted
- Date: 2026-12-09
- Deciders: Scott
- Related ADRs: ADR-0005 (related: the coded controller still owns control flow), ADR-0013 (related: builds), ADR-0017 (related: line G keeps B-71's units)

## Context

Every new shape of line has needed a spec and a build. B-71 gave line G two units in series, B-75 adds a follow-up session, and B-78 as first written gave lines on dev fixed plan, build and review positions. Each was a change to the controller's Rust, because the controller's code held the order of the sessions, what crossed between them and when the work looped back. Which harness and model a line used was already data, in `config/rigs.toml` and `prompts/`.

On 2026-12-09 Scott paused the live floor to run graph experiments, "graph variations and handoffs between rigs", as reruns of solved days, and asked why each one needed a build: "i want to be able to change the factory graph and have it run".

## Decision

We will describe a line's shape as a graph in a file under `config/graphs/` and have the controller run any graph built from a fixed set of parts (Scott, 2026-12-09: "yes, rewrite B-78 as the graph executor"):

- Nodes are sessions, each a rig with an op, a harness, a model and a provider, whose op names its recipe part and user prompt. One built-in node, `inspect`, checks the seat as the controller checks it now.
- Edges say which files cross, when the edge holds (a file's first line, a file's presence, a session with no tool call), how many times a loop may run, and what feedback the next node gets.
- The controller checks every graph when it reads it, and the same check runs on a pull request. A graph with an unbounded loop, a missing prompt or a node that can't reach `inspect` is refused.
- The floor's diagrams are generated from the same files, in the notation of `docs/floor.md`.

A change to a line's shape is then a reviewed change to its graph file, pulled to dev and used at the next pass. A new part, such as a new kind of condition or a node that fans out to two builders and joins them, still needs a build.

## Consequences

- **Positive:** graph experiments run without builds; the drawing comes from the configuration it describes; each run's record names the graph and its hash, so results group by graph.
- **Negative:** one build larger than any single shape it replaces; a reviewed graph file now carries weight that a reviewed code change carried, and the graph check has to catch what review misses; a graph can spend its budget in loops up to its bounds.
- **Neutral:** the controller still decides control flow in code from data, and no model chooses the next step, as ADR-0005 requires. The run is a state machine over the graph, each node a Command, and the runners stay Strategies.

## Alternatives considered

- Keep building each shape: B-78's positions, then the next variation. Every experiment would wait on a build.
- An agent framework's graph engine, such as LangGraph or an Agent Spec runtime: gives up the coded controller, its containment and its records (ADR-0005). Post 3 of the series compares frameworks with the controller.
- Mermaid as the source: it carries no typed conditions or bounds and can't be checked. The diagram is generated from the graph.
