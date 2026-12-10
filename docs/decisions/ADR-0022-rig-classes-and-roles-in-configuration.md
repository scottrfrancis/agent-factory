# ADR-0022: Rig classes, rigs and roles live in configuration

- Status: Proposed
- Date: 2026-12-10
- Deciders: Scott
- Related ADRs: ADR-0020 (extends: a line's shape is already configuration), ADR-0013 (related: the build pass it left idle), ADR-0014 (related: line G's host), ADR-0021 (related, proposed: stops in each line's control file)

## Context

A line's harness, model and graph are configuration since B-78, but the factory's other rigs are not. The validator's model is the constant `VALIDATOR_MODEL` and the explainer's is `explainer::MODEL`, both in the controller's Rust, so moving the explainer from Fable 5.2 to Sonnet 5.5 needed a build. Scott, 2026-12-10: "this is a change in Rig Class for the Explainer Rig and should NOT require a rebuild", and on the scope: "both roles. and any other rigs that are hard coded... we want it ALL in config".

An inventory of `main` at 4647028 found the rest. The image a harness runs in is chosen in code (omp always gets `af-puzzle:omp`). Wall-clock and token limits are environment variables with defaults in code. The models pi can call and Codex's provider are baked into the puzzle image, and pi's list is compiled into `af-remote` too, so a class on a new proxy model needs an image rebuild. Line G's host, model server image, alias and GPU service are constants. The control tower knows four model servers by name, and maps each model to one in code. The explainer builds its own Claude Code command line and takes its prompt from code. The build pass, idle since ADR-0013, hard-wires Claude Code on Opus and Sonnet.

The series' vocabulary, decided by Scott on 2026-12-09 (blogs research note 23, `docs/floor.md`), gives the names. An agent is a model in its harness. A rig class is an agent with its setup (harness adapter, model adapter and settings) and its container image; rigs of one class are interchangeable, so a class is the unit of statistics. A rig is a class placed at a position on a line, with the model server, proxy key, limits and allocation it uses. A role belongs to the recipe's operation. The identifier `rig-c` stays in the code until the event ends.

## Decision

The factory's equipment is data, in the Type Object pattern: one rig class type in code, each instance of it a class named in configuration, and a rig an instance that names its class.

- `config/classes.toml` names each rig class: its harness, its model, its model adapter (which defaults to the model's name, so two classes can run one model with different setups) and its image (which defaults to its harness's image, also named there).
- `config/rigs.toml` gives each line either a `class` or a `graph`, with the rig's own resources: provider, host, proxy key, limits and units. A graph node names a class in place of a harness and a model.
- The validator and the explainer are rigs in roles the factory fixes, under `[roles]` in `config/rigs.toml`, each naming its class, provider, key and limits. A role's runner may accept only some harnesses, and the configuration check says which.
- Every limit the controller enforces (wall time, tokens, runs per part, a solution's time and memory, the budget a seat needs left) has a default in `config/rigs.toml` and may be set per rig or role. The `AF_*` variables that set them now are retired. The environment keeps only secrets and addresses.
- Model servers and hosts become configuration in later builds, with the conditions that attach to them; each row records its rig's class.
- `controller check-config` checks the whole configuration, as `check-graphs` checks graphs, so a pull request can run it.

B-88 does the first four. B-89 to B-93 do the rest, as the plan's [Rigs in configuration](../plan.md#rigs-in-configuration) section lists.

## Consequences

- **Positive:** changing a role's or a line's rig class is a reviewed edit and a pull, with no build. A class is named once and statistics group by it. Line G's eval variants can sit side by side as classes instead of being swapped in and out of main. The floor diagrams can be drawn from the classes as well as the graphs.
- **Negative:** several builds, one per place a harness or server is wired in code. A reviewed configuration file carries more weight, so the configuration check has to catch a class with no adapter, a harness a role's runner cannot start, and a provider the class's model has no route through. `config/rigs.toml` changes shape, so `aoc-intake` on hasami, which reads it, deploys with the controller.
- **Neutral:** the harness implementations stay code, as Strategies behind the runner; a new harness still needs a build. Rows written before B-88 have no class, and an analysis derives it from their harness and model.

## Alternatives considered

- Swap the explainer's constant now and leave the rest: the next role or model change needs another build, which is what Scott asked to stop.
- Inline harness and model on every rig and node, as B-78 does: works, but gives a class no name, so statistics have nothing to group by, and two rigs that differ only in adapter can't both exist.
- Roles as lines with a graph of their own (the validator as line V, the explainer as line X, as `docs/floor.md` draws them): their operations are fixed by the factory and their runs start at points the controller chooses, so a graph adds nothing yet. The diagrams can still draw them as V1 and X1.
- Prototype, a rig copied from another and edited: the house stance avoids it, and a copy that names its class says the same thing.
