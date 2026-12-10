# Line backlogs: design and bake-off

- Status: proposed, for Scott's review. Nothing in this document is built, run or deployed.
- Date: 2026-12-09
- Decision record: [ADR-0021](decisions/ADR-0021-each-line-drains-its-own-backlog.md), Proposed
- Asked for by: the blogs session, for Scott, 2026-12-09 (blogs repo `agent-factory/plans/design-request-line-backlogs.md`)

Each line gets its own backlog of work items and drains it whenever it is running, without waiting for the controller's pass or for the other lines. The controller fills and edits the backlogs and drains each line's results. Stop controls exist at the factory, line and rig levels, and a line reset aborts the item in progress. This document takes stock of today's controller (section 1), designs the change in the coded controller (section 2), scores that design against five orchestration frameworks (section 3), recommends a path (section 4) and lists the builds it needs (section 5).

The short answer: extend the controller, with one runner process per line that drains a backlog of fully rendered items, and pilot it on line G. Section 4 states the trade-off.

## 1. Today's controller

The references are to `crates/controller/src/` on `main` at `ae5e219`, whose code is the same as dev's deployed controller (`b5942d41`, built from `7ca3cd2`). B-66 is specified in the plan but not in the code.

### The tick

`systemd/af-controller.service` is a oneshot, and its timer starts it a minute after the last tick ends (`OnUnitInactiveSec=1min`). `main()` takes `controller.lock` with `try_lock` and exits at once if another tick holds it. `pass()` runs `build_pass`, then `puzzle_pass::pass` when `may_start_run` finds no `STOP`, then `tower_pass`. With `STOP` set, `main` runs only `explainers_pass` and `tower_pass`.

### Where the pass starts runs and waits for them

- `puzzle_pass::pass` walks the open puzzle issues one at a time and, for each, calls `Part::go`, `Part::explain` and `Part::to_main`. Its comment says "every seat of this pass has ended, since a pass waits for its runs". Parts run one after another.
- `Part::go` plans the part's seats and calls `Part::round`. `round` opens a `thread::scope` and spawns one thread per seat, each calling `DockerRunner::run_observed` or `RemoteRunner::run_observed`, so a part's seats run in parallel.
- `Part::round` is the function that waits: its `for (i, r) in rx` loop ends when every seat's thread has ended, and the scope joins them. Inside a thread, the blocking calls are `runner.rs` `run_argv_observed` (a `recv_timeout` loop, then `child.wait()`) and `remote.rs` `stream`.
- Only after every seat has ended does `round` push unsent crates, write the stage times and write every solver's record row.

The slowest seat of a part therefore holds the next part and every later issue, which is ADR-0017's "a G seat holds the controller's pass".

### How the factory's features flow through the pass

| Feature | Where | Lockstep it relies on |
| --- | --- | --- |
| Reruns (B-56) | `rerun_rigs` reads `rig:` labels; `Part::plan` turns the validator off for a named rerun; `skip_held` returns early; `explain.rs` starts no explainer; `newest_earlier_suite` and `take_earlier_suite` copy the suite | The suite is taken once per part, before the round |
| Hold (B-65) | `HOLD_FILE` and `held_lines` in `part.rs`; `skip_held` in `puzzle_pass.rs`, called from `go` | Read when a part's seats are planned, never during a round |
| `STOP` | `may_start_run` in `build.rs`, checked in `main`, in `pass` and before each issue; written by `stop_line` | Read between parts only; a running seat is never stopped |
| Consensus (B-59, B-70) | `seat_ended` calls `check_seat` and then `vote`, which reads the thread and calls `part.rs` `to_comment_under`, `consensus` and `Quorum` | `running(&names, &checked)` is "this round's seats not yet checked" |
| Rework with failing cases | `nothing_passed` calls `plan_failure_under` and `rerun`, then `round` | Runs on a later pass whose plan is empty, which `go` reads as "every seat has finished" |
| Part state | `state/puzzle-<slug>.json`: `PartState` and each seat's `RunState` (`runs`, `handled`, `answer`, `failed`, `budget_out`, `dropout`) | Runs are counted before they start (`started`) |
| The gate | `push` commits the crate, run directory and record to the `solve/` branch; `post_result_with_retry` comments; the gate's `pending_result` on hasami takes the oldest unanswered result; `PartThread::read` reads the verdicts back | None: the gate already works from the thread, first past the post |
| Merge to `main` (B-47, B-49) | `closed_pass` and `to_main` | `to_main` treats an empty plan as "no seat running" |
| Explainer (B-51) | `Part::explain`, `start_explainer` (`docker run -d`), `advance_explainer` via `detached::look` on later passes; markers in `state/explainer-<slug>.json` | Starts only when `lines_ended`, which rebuilds "every line ended" from the plan |
| Part 2 seeding | `branch_base`, `part1_branch`, `part1_crate`, `part.rs` `part1_base`: the rig's last branch on the day's newest part 1 issue, else `main` | Assumes the newest part 1 issue is the one this run belongs to |
| Line G (B-55, B-71) | `placement` and `solver_seat`; `RemoteRunner::run_observed` runs `versions`, `run` and `collect`; one `stop_remote` per pass | `floor_pass`: "No seat of line G runs between passes" |
| Record | `Part::record` appends to `records/puzzle.jsonl`; `push` writes the row to the data repo; `row` and `run_record` fill it; `seat()` writes `layers.json` | Rows are written after the round, for every seat together |
| Control Tower | `tower_pass`: `idle_pass`, `explainer_pass`, `rig_wall_pass`, `floor_pass`, `budget_out_pass`, `backends_pass`, `items_pass`; `round` sets the part's item state | `idle_pass_at` clears every live metric on each pass |
| Budgets (B-41) | `budget.rs`; `key_info` calls the proxy's `/key/info`; checked in `skip_budget_out`, `check_seat`, `take_suite`, `start_explainer` and `build_pass` | Checked before a seat starts |

Other per-pass state: `PassVersions` (the harness versions read once a pass), `prepare`'s run and work directories for "a pass whose seats all end at once", and `last_workspace`, the newest round directory with a build.

### What can abort a run today

- On dev, `DockerRunner::stop_command` is `docker kill <name>` with a deterministic container name (`seat()`), but it fires only at a limit.
- On the laptop, killing the `ssh` client of `af-remote run` ends the seat: `af_remote.rs` `ended` sees the session gone and `rig` kills the container and returns `FAILED`. In a two-unit seat `two_units` returns before the build unit on any status but `DONE`. `collect NAME` kills and removes a container that is still running.
- The explainer's `Detached::kill` and `remove`.
- Nothing aborts one seat on request, `af-remote stop` stops only the model container, and the controller installs no signal handler, so a `SIGTERM` from systemd would leave its `docker run --rm` children running.

### The B-78 graph executor in progress

On the `feat/b78-graph-executor` branch, `graph_run.rs` runs a graph's nodes in series inside the same per-seat thread (`run_graph` and `graph_run::walk`, one container per node, named `<seat>-<visit><id>`). A remote seat never runs a graph. The `thread::scope` in `round` is unchanged, so a graph line holds the pass for its whole seat, and the row gains `graph` and `nodes`.

## 2. The design

### 2.1 Names

The controls name a line by its letter and a rig by its position, as Scott decided for the series on 2026-12-09: line C's first rig is C1, written `Rig-C1` in prose. `config/rigs.toml` keeps its identifiers until after 25 December, so its key `rig-c` names line C, and a graph's node ids (B1, B2, B3 under B-78) are its rigs. A line without a graph has one rig, numbered 1: line G's rig is G1, and B-71's plan and build units are operations G1 runs. The rig level in the ADR means one position.

| Level | Name in the controls | Today's mechanism | After |
| --- | --- | --- | --- |
| Factory | `factory` | `~/af/STOP` | `~/af/STOP`, unchanged |
| Line | `B`, `G` | a name in `~/af/HOLD` | the line's `control.json` |
| Rig | `B1`, `G1` | none | the line's `control.json` |

Hosts and model servers are not a control level, so ADR-0018's alternation of lines C and D on `coder` stays a matter of which line is running.

### 2.2 The item

Each backlog item is a GoF Command: it carries everything its run needs, so the runner reads no issue, no `rigs.toml`, no graph file and no prompt from a checkout. The controller renders the item when it adds it.

| Field | Meaning |
| --- | --- |
| `id` | The line's letter and a sequence number, such as `G-0007`, never reused |
| `issue` | The data repo issue the run answers: the job order and the part's record, as now |
| `year`, `day`, `part` | From the issue's field block |
| `mode` | `live`, `backfill`, `dry-run` or `rerun`, for the record only |
| `run`, `round` | The run number on this issue for this line, and B-66's feedback round |
| `after` | For a part 2, the id of the part 1 item whose crate it starts from; empty for a part 1 |
| `start` | The starting crate: `after`'s crate, `empty`, or `main` (live parts only, by B-78's rule) |
| `pin` | The settings pin: the factory commit the item was rendered from, and the layer hashes it produced (recipe, harness adapter, model adapter, user template, graph) |
| `limits` | Wall seconds and token budget for the whole item, shared by its nodes as B-78 says |
| `feedback` | The rendered `{feedback}`: failing cases, bounds after a rejection, or empty |
| `bundle` | The item's directory of rendered materials: `puzzle/` (B-73's cleaned `puzzle.md` and the input), and for each node its layers, its user prompt, its harness, model and provider, and for a laptop node its `seat.json` |
| `added_by`, `added_at` | The fill policy, campaign or person that added it, and when |

The graph is resolved into the bundle at render time. A change to a graph file, a prompt or a model's `.toml` reaches the items added after it, never an item already in a backlog. An eval campaign pins each item to its setting's commit by rendering it from that commit (`git show <commit>:prompts/...`), so dev's checkout no longer moves between settings, as it had to for the campaign of 2026-12-09.

The runner hashes each layer again before it starts a node and compares the hashes with the item's `pin`. A mismatch ends the item as `pin mismatch` without running it. This puts the campaign's rule, that each seat's hashes must match its setting, into code.

### 2.3 Files per line

Each line keeps its state under `~/af/lines/<L>/` on dev. Every file has one writer, and every write is atomic: a whole file is written to a temporary name and renamed into place, and a line appended to a log is written with one `write` call and a trailing newline, and a reader ignores a last line without one.

```
~/af/lines/G/
  control.json          controller  line and rig state (run or stop), fill mode, the runner's pinned version
  backlog.jsonl         controller  append-only log of operations: add, move, remove, reset
  items/<id>/           controller  the item's bundle, written in full before its add is appended
  current.json          runner      the item in progress: id, node, container or SSH session, start
  runs/<id>/            runner      the run directory: streams, times, layers.json, crate/
  results/<id>.json     runner      one per ended item, written after runs/<id>/ is complete
  verdicts/<consumer>/  consumer    one file per result that consumer has handled
  status.json           runner      the line's state for the Control Tower
```

The backlog is a log of Commands, which the GoF index pairs with an append-only log, and its current order is a fold over the log. An `add` names an item and a position (`front`, `back`, or `before` another id), `move` changes an item's position, `remove` takes a pending item out, and `reset` names the item it aborts. The fold is cheap at the factory's sizes (the campaign was 153 items), and the log records who changed the backlog and when, which the record and the blog can read.

An item is pending when it is in the folded order, not removed, and has no file in `results/`. That is the backlog query of the medallion-ingest-pipeline pattern: done-ness is derived from results, never stored as a flag that can disagree with them. The results directory is the line's output queue, and each consumer's own backlog is the results that lack its verdict file.

### 2.4 The line runner

One runner process per line drains that line's backlog. It runs the item's nodes in order with the existing runner Strategies (the Docker runner on dev, the remote runner over SSH to BladeRunner14), follows B-78's edges, `keep` and `feedback`, and ends at `inspect`'s hand-off: it builds nothing and checks nothing, and leaves the crate in `runs/<id>/crate/`. Building, the suite, the input and the bounds move to the controller's check consumer (2.8), because the suite and the bounds change while a line runs: the validator's suite can arrive after a fast line finishes, and a rejection tightens the bounds.

```
on start:
  if current.json names an item with no result:
    stop what it names (docker kill the labelled container; the SSH session is already gone)
    write that item's result: interrupted
loop:
  if control.json pins another runner version: exit 0, and systemd starts the pinned one
  if STOP exists, or the line is stopped, or any rig of the line is stopped:
    state stopped; wait
  fold backlog.jsonl; take the first pending item whose `after` has a result
    a part 2 whose part 1 result left no crate: result `no part 1` on a rerun (B-78)
  none: state idle (or waiting, when pending items wait on `after`); wait
  write current.json; run the item's nodes, watching backlog.jsonl for a reset of this item
  write runs/<id>/, then results/<id>.json; remove current.json
```

"Wait" is an inotify watch on `backlog.jsonl` and `control.json`, with a five-second poll as the fallback, so an added item starts within seconds. The runner's states are data, as the house stance on GoF State prefers for a small fixed set: `stopped`, `idle`, `waiting`, `working` (with the item and node), `resetting`.

A result's `end` is one of `done`, `reset`, `interrupted`, `pin mismatch`, `no part 1`, `no plan`, `no route`, `wall`, `budget-out`, or a dropout reason from B-55 (`host unavailable`, `session lost`, `remote refused`, `model failed`, `gpu busy`, `collect failed`, `rig not started`). `wall` keeps B-74's rule: the crate is still handed over and checked.

### 2.5 Controls

Every control is a subcommand of the controller binary, so the controller stays the one writer of `STOP`, `control.json` and `backlog.jsonl` even when Scott types the command.

| Command | Effect |
| --- | --- |
| `controller stop`, `controller start` | Writes or deletes `~/af/STOP`: no line starts an item, running items finish |
| `controller line G stop`, `start` | Line G starts no item; its running item finishes |
| `controller rig B3 stop`, `start` | Line B starts no item while B3 is stopped; an item already running runs B3 when its graph reaches it |
| `controller line G reset [ID]` | Appends a reset for the item in progress, or for `ID`; a reset of an item that is not running does nothing |
| `controller backlog G add ...` | Renders an item and adds it at the `front`, the `back` or `before` an id |
| `controller backlog G move ID`, `remove ID`, `show` | Reorders, removes a pending item, or prints the folded backlog with each item's state |
| `controller line G fill auto`, `fill manual` | Whether the controller's fill policies add items to G (2.7) |
| `controller line G pin SHA` | Installs the runner built at `SHA` for line G; it takes over at the next item boundary |

A stopped rig stops its whole line because a seat needs every position its graph can reach. The rig level still earns its place: it names the cause (the reviewer on line B is failing, or the laptop is needed for something else), and the Control Tower shows it on the rig's box.

The HOLD file retires. On its first pass the new controller moves each name in `HOLD` into that line's `control.json` as `stop` and renames the file `HOLD.migrated`, so the stops of rig-g and rig-d carry over. B-65's rule that a rerun naming a held line still seats it becomes a fill policy: a stopped line still gets the rerun's item in its backlog, and runs it when started.

### 2.6 Reset

`controller line G reset` appends `{"op":"reset","item":"G-0007"}`. The runner watches the log while an item runs, and acts only on a reset appended after the item started, so an old reset in the log never aborts a later run of the same item.

- On dev, each node's container is named `af-<line>-<id>-<node>` and labelled with the line and item. The runner sends `docker kill` to it, records the node it stopped in, and takes no edge.
- On the laptop, the runner holds the `ssh -T` session that carries `af-remote run`. It ends that session, and `af-remote` kills the rig's container, as B-55 already does when a session drops. The runner then calls `af-remote collect NAME`, which returns what the workspace holds and deletes the run's directory on the laptop.

The aborted item's result is `reset`. Its row is written with the tokens and time it spent, it is never checked or pushed, and it counts as neither a failure nor a run toward the seat's three. To run it again the controller adds it with a new run number.

Reset on the laptop stops only the rig's container. The model server keeps running, because `af-remote` already restarts it at the start of a seat whose `[server]` settings differ (B-65). Today the controller sends `af-remote stop` once per pass when no G seat is pending; with a backlog that is the runner's own query, and the runner sends `stop` when its line goes idle. A reset during B-71's plan unit never starts the build unit: `rig` returns `FAILED` when the session ends, and `two_units` returns before the build unit on anything but `DONE`. That path has no test of its own yet, and B-82 adds one. One thing needs proving in the pilot: that llama.cpp abandons the request when omp's connection closes, so the next item does not wait behind a generation nobody reads.

The runner also handles `SIGTERM`, which today's controller does not: on a stop from systemd it kills its line's labelled containers or ends its SSH session, writes `interrupted` for the item, and exits.

### 2.7 Filling the backlogs

The controller fills backlogs from the issue thread on its pass, as it reads issues now.

| Source | Lines | Position | Notes |
| --- | --- | --- | --- |
| A live, backfill or dry-run puzzle issue | every line with `fill = auto` | front | Live work preempts an item of a lower class in progress (see below) |
| A validator run for that part | line V, the validator | front | The validator becomes a line with one rig, V1 |
| `aoc-intake rerun DD P rig-x ...` | each named line | back | A stopped line still gets the item and runs it when started (B-65's rule) |
| A rework run with failing cases, or a feedback round after a rejection | the line concerned | front | Added by the consensus consumer (2.8), starting at the graph's `rework_from` |
| An interrupted item | the line concerned | front | Re-added once with a new run number |
| An eval campaign | the campaign's line, with `fill = manual` | back, in the campaign's order | Each item pinned to its setting's commit |

An eval campaign is a file listing its items (day, part, setting, round) and each setting's commit. `controller campaign add FILE` renders every item from its commit and appends them in order; part 2 items name their part 1 item in `after`, so "each part 2 starts from the same setting's part 1 crate from the same round" is the dependency rule, with no seeding from `main`. The campaign still asks intake for one rerun issue per item, as `gc.sh` did, so the gate scores every run from its ledger. While a campaign runs, its line is `fill = manual`, so the controller does not also add an unpinned item for the rerun issues the campaign opens.

Ordering is the controller's policy, and the backlog's order is the only priority. Items carry `mode` for the record, and nothing reads it to order work. One mechanism for priority leaves no second one to disagree with it. The default policy:

- live, backfill and dry-run items go to the front, behind any live item already there;
- when a live item arrives while the line runs a rerun or eval item, the controller adds a reset for it and re-adds the aborted item behind the live one: priority now;
- everything else goes to the back.

So live parts always go ahead of eval items, as a policy Scott can change in one place. Since line G is off the floor (ADR-0017), its campaigns are never preempted unless G rejoins the floor.

### 2.8 Consumers

The controller drains every line's results on each pass. Each consumer is a step with its own verdict directory, so a consumer that was down catches up when it returns.

| Consumer | Takes | Does | Writes |
| --- | --- | --- | --- |
| Record | every result | fills the run's row from its stream and `layers.json`, as now | the row in `records/puzzle.jsonl` |
| Check | `done` and `wall` results whose part has a suite | builds the crate, runs it on the suite and the input in the acceptance container, checks the bounds (today's `inspect`) | the answer, the failed cases, `gate_path` |
| Push | checked results | pushes the crate and record to the line's branch of the data repo | the branch and commit |
| Gate and consensus | checked results, by part | applies B-59, B-66 and B-70 across lines; comments results; adds rework and feedback items | result comments; items |
| Explainer | accepted parts | starts the explainer detached, as B-51 does | the explanation |
| Merge | closed, accepted parts | merges each line's last branch for the part into `main` (B-47, B-49) | the merge |

On a rerun the gate step comments each line's suite-passing answer on its own, as now, so lines B, C and G need no consensus at all. On a live part the consensus step waits as B-59 does, and has no timer of its own:

- two lines agree inside the bounds (two models on an empty suite, B-70): comment at once;
- every line seated on the part has no run left on it, or is stopped: comment stuck once, as now.

The wait is bounded by the fill policy. A live item goes to the front and preempts rerun and eval work, so a seated line starts it within seconds, or within one item's wall limit (45 minutes) when another live item is ahead of it. A stopped line counts as out of runs for the stuck decision. When a part is commented stuck, the controller removes the part's pending items from every backlog.

### 2.9 Store

The backlog is a file, with done-ness derived by query. A backlog derived entirely from the issues and the run records, as medallion-ingest-pipeline would prefer, cannot hold three things the design needs: the order Scott or a fill policy chose, the settings pin of an eval item, and the edits made while a line runs. The issues also live on GitHub, and a line runner must not read them (R9). So the controller writes the order and the pins, and everything else is a query: an item is pending while it has no result, and a result awaits a consumer while it has no verdict. The issue stays the job order and the part's record, and the controller can rebuild any line's issue-filled items from the open issues if a backlog is lost.

### 2.10 Process model

Two models were weighed.

| | Runner processes, one per line | Tasks inside the controller |
| --- | --- | --- |
| Controller deploy | Lines keep running | Every line restarts, aborting its item or holding the deploy for up to 45 minutes |
| Pinning a line (R7) | Each line runs its own pinned binary | Every line runs the controller's version |
| Who starts containers on dev | Each runner, for its own line | The controller alone, as now |
| Who holds the GitHub login | The controller alone | The controller alone |
| Failure isolation | A crashed runner stops one line (a Bulkhead) | A panic or deadlock can stop every line |
| New moving parts | A systemd template unit and a runner binary | None, but the oneshot controller becomes a daemon |

The design takes runner processes. The campaign closed on 2026-12-09 needed 20 to 30 hours on a pinned runner while the controller was being rebuilt several times a day, and only separate processes give that. Each line runs as `af-line@<L>.service`, a systemd user template unit started by systemd, never by the controller, with `ExecStart=%h/af/lines/%i/bin/af-line %i` and `Restart=always`. `controller line G pin SHA` installs `~/af/bin/af-line-<SHA>`, points line G's link at it and writes the pin into `control.json`; the runner sees the new pin at its next item boundary and exits, and systemd starts the pinned binary. A controller deploy changes `~/af/bin/controller` and touches no runner.

The cost is the ADR's negative consequence: something other than the controller starts containers on dev. The containers are built by the same runner Strategies, from the same container specs, under the same tests (no `GH_TOKEN`, no gh config mount, no Docker socket mount). The runner reads from dev's env file only its own line's proxy key and, for line G, `AF_REMOTE_KEY` and `AF_REMOTE_HOST`. A runner never runs `gh`: its tests put a `gh` on `PATH` that fails the test if called. The boundary stays what it is today on dev, enforced by code and tests: any process running as `scott` with Docker access could read the gh login, the controller included.

### 2.11 Control Tower

Each runner rewrites `lines/<L>/status.json` on every state change and at most every five seconds while an item runs, as the controller does now. The controller's tower pass merges them into `~/af/status/status.json` under `lines`, and adds metrics:

- `af_line_state{line}`, using the station codes 0 idle, 1 working, 2 waiting, 3 failed, 4 stopped;
- `af_line_backlog{line}`, the number of pending items, and `af_line_oldest_seconds{line}`, the age of the oldest;
- `af_line_resets_total{line}` and `af_line_interrupted_total{line}`;
- `af_rig_state{rig}`, for B1 to B3 and the other positions.

On the floor each line's box shows its state and a label from a fixed template, `Line G · working · d03p2 r1 · 4 queued`, or `Line B · stopped at B3`. A swimlane per line draws `af_line_state` over time, and a reset shows as an event on it. Every value comes from `factory-core`'s patterns, as the Control Tower's rule requires, so no file holds an answer or puzzle text. The mock-up gains these boxes by hand in the build's PR.

### 2.12 Records and boundaries

The run record keeps its row and gains:

- `item`, the item's id, and `queued_at`, so a row's queue wait is `started_at` less `queued_at`;
- `runner_version`, the line's pinned runner, beside `controller_version`;
- `end` values `reset`, `interrupted` and `pin mismatch`;
- `pin`, the commit the item was rendered from.

`layers.json` keeps its four hashes and adds the graph's. Budgets stay with the proxy: each line keeps its key, and the runner's budget check before an item is the same call to the proxy that the controller makes now (B-41). The gate, intake and the hasami side are untouched: results still reach the gate as result comments written by the controller.

### 2.13 Migration

0. Optional, now: a second controller for line G (a Bulkhead with no new code), pinned to the binary deployed on 2026-12-09 (`b5942d41`), with its own home, unit and timer, and a `gh` wrapper that lets it list only `rig:rig-g` issues. It resumes the closed campaign at seat 7 while B-78 and B-79 deploy. Step 1 retires it.
1. Line G as the pilot. G runs off the floor, its reruns go to the gate one line at a time, so it needs no consensus, and it has the workload waiting: the rest of the campaign. G leaves the pass, `rig-g` gets `runner = "line"` in `config/rigs.toml`, and the pass skips any rig with it. The pilot passes when:
   1. the campaign's remaining items run through G's backlog while the controller is deployed at least twice, with no item disturbed;
   2. every item's hashes match its setting, and a deliberately mismatched item ends `pin mismatch` without running;
   3. a reset during the plan unit and one during the build unit each end the item as `reset` within 30 seconds, with no rig container left on the laptop and the next item started;
   4. killing the runner mid-item records `interrupted`, re-adds the item once, and leaves no container behind;
   5. a priority item added at the front runs next, and `controller line G stop` lets the running item finish and starts nothing more.
2. Lines B and C. Their graphs run inside the runner (B-78's executor moves into the shared library), and their reruns of days 1 to 9, three runs a line and part, become items. Still no consensus, since reruns go to the gate one line at a time.
3. The floor. The validator becomes line V, the consensus consumer takes over B-59, B-66 and B-70, live parts fill with preemption, and the puzzle pass retires. This step is last because it changes how answers reach AoC, and it has to land before the live floor resumes, or the floor resumes on today's pass.

## 3. Bake-off

Six candidates, scored against the request's R1 to R10. The verdicts for Gas City, OpenRig, Symphony and Attractor on R1 to R8 are the blogs session's desk check of 2026-12-09 (blogs research note 23), whose Gas City claims on ordering and suspension I checked against the CLI reference. AX, and R9 and R10 for every framework, come from the projects' repos, docs and release feeds read on 2026-12-09. Nothing was installed or run. "Designed" means the coded design in section 2 meets the requirement on paper. Its pieces exist in today's code, but the design has not run.

Only free and open-source software is a candidate. All six qualify: Gas City and its Beads store are MIT, and OpenRig, Symphony, Attractor, AX and Substrate are Apache-2.0. Gas City is open core, the only candidate that is: its steward sells a commercial edition alongside it, which the Gas City column does not use (see its evidence).

| | 1. Extend the controller | 2. Gas City | 3. OpenRig | 4. Symphony | 5. Attractor | 6. AX on Substrate |
| --- | --- | --- | --- | --- | --- | --- |
| R1 editable backlog | Designed | Partly | Partly | Partly | No | No |
| R2 unsynced drain, recovery from files | Designed | Yes | Partly | No | No | Partly |
| R3 stop at three levels | Designed | Yes | Partly | No | No | No |
| R4 targeted reset | Designed | Partly | Partly | Yes | No | Partly |
| R5 output queue with catch-up | Designed | Yes | Yes | Partly | No | No |
| R6 one-shot harnesses, Docker and SSH, pin per item | Yes, today | Partly | Partly | No | Left to us | Partly |
| R7 a line pinned while the rest deploys | Designed | Partly | Partly | No | Left to us | Partly |
| R8 positions in series | Yes, B-78 | Yes | Yes | No | Yes | No |
| R9 boundaries and records hold | Yes | Partly | Partly | No | Yes | Partly |
| R10 cost of adoption | Low: no new service | Medium | High | High | High | Very high |

### Evidence

Extend the controller. R6 and R8 exist today: the Docker and remote runners behind one Strategy, B-68's three harnesses over SSH and Codex on dev, B-65's settings in `seat.json`, and B-78's graph executor on its branch. R4's pieces exist (`docker kill` by deterministic name, `af-remote`'s session-end kill). R9 is the code that holds the boundaries now. R10: no new service beyond a systemd template unit, no license, and the cost is the builds in section 5.

Gas City (v1.5.1 of 2026-10-24, MIT, 1,644 stars, 203 contributors).
- Licence: gc and bd are MIT ([LICENSE](https://github.com/gastownhall/gascity/blob/main/LICENSE), [beads](https://github.com/gastownhall/beads)). Gas City, Inc. stewards both and sells Beads Team Server, "a commercial product for teams" offered as managed SaaS or self-hosted ([gascity.com](https://gascity.com)), and gc also runs a pinned Enterprise build of bd ([installation](https://github.com/gastownhall/gascity/blob/main/docs/getting-started/installation.md)). The column scores the MIT gc with open-source bd 1.3.2 to 1.3.4, or `GC_BEADS=file`.
- R1: ready work comes out "in canonical ready order (priority, created_at, id)" ([CLI reference](https://docs.gascity.com/reference/cli)), so a P0 bead goes first, but there is no arbitrary reorder.
- R3: `gc suspend`, `gc rig suspend` and `gc agent suspend`; a suspended agent's session is drained "unless it still holds open assigned work" (CLI reference), which matches "let running work finish". Gas City's rig is a project scope, not one of our positions, so the names would clash.
- R4: no reset verb; closing a bead as abandoned and killing its session would do it, a combination its docs do not describe (note 23).
- R6: a fresh container per item, and `af-remote` per item, would be an `exec:` script of ours; "done" is the bead closing.
- R8: "The orchestrator executes every control bead ... No agent participates in control execution" ([formula spec v2](https://docs.gascity.com/reference/specs/formula-spec-v2.md)).
- R9 and R10: the `gc` supervisor with its dashboard, tmux "required even if you run agents on another backend", and a Dolt server unless `GC_BEADS=file` ([README](https://github.com/gastownhall/gascity/blob/main/README.md)); GitHub is touched only through optional gates, so the login can stay with the controller; no spend cap, so budgets stay with the proxy.

OpenRig (v0.7.30 of 2026-12-06, Apache-2.0, 9,066 stars).
- R1: each seat has a SQLite queue that outside commands can change, with priority limited to routine, urgent and critical, and no reorder.
- R3 and R4: `rig down` and `rig seat stop` kill running work; cancel is unavailable for omp and pi.
- R6: one-shot runs cover Claude Code, Codex and ACP agents, pi and omp run only as persistent tmux seats, and workflow steps refuse remote hosts.
- R10: a daemon with SQLite under `~/.openrig`, tmux and herdr, on Node.js 22.14 or later ([README](https://github.com/mvschwarz/openrig/blob/main/README.md)), with releases almost daily, which works against a pinned line.

Symphony (v0.0.3 of 2026-09-15, Apache-2.0, no commits since).
- R1 and R2: one tracker-backed queue per instance, sorted by priority then age, which a central orchestrator "owns the poll tick" over ([SPEC](https://github.com/openai/symphony/blob/main/SPEC.md) §8.1).
- R4: "If tracker state is terminal: terminate worker and clean workspace" (§8.5).
- R6: Codex `app-server` is the only agent protocol, with SSH workers in an appendix.
- R8: stages are a stated non-goal.
- R9: it holds the tracker's credential, so with GitHub Issues it would hold a GitHub token (§11.5).
- R10: the Elixir reference is "prototype software intended for evaluation only" ([elixir/README](https://github.com/openai/symphony/blob/main/elixir/README.md)).

Attractor (specifications only, last commit 2026-03-17, Apache-2.0).
- R8 is its core: a DOT graph whose "nodes are tasks, edges are transitions", run one node at a time with "a serializable checkpoint" after each ([attractor-spec](https://github.com/strongdm/attractor) §1.1, §1.3, §3.8).
- No queue, stop or reset; cancel exists for one pipeline in the optional HTTP mode (§9.5).
- R10: there is no code, so adopting it means building it.

AX on Agent Substrate (AX v0.4.0 of 2026-12-07, Apache-2.0, 15,176 stars, 31 contributors).
- R1: no queue, priority or ordering, and "tasks are immutable once created" ([DESIGN.md](https://github.com/google/ax/blob/main/DESIGN.md)).
- R2 and R5: AX cannot say when an item is done, since the state "stays `Running` after the commands exit" ([quickstart](https://github.com/google/ax/blob/main/docs/quickstart.md)), and v0.4.0 removed `TASK_STATE_COMPLETED` and `TaskOutcome`, because "an external orchestrator will be used for task status management" ([PR #756](https://github.com/google/ax/pull/756)).
- R4: one task can be stopped ("Stop and suspend both deliver `SIGTERM` to PID 1", [runner.md](https://github.com/google/ax/blob/main/docs/runner.md)), but recording it and taking the next item are left to the caller.
- R6: images pinned by digest, but "plain Linux containers are not supported" ([Substrate README](https://github.com/agent-substrate/substrate/blob/main/README.md)), and nothing runs over SSH, so line G cannot run under it.
- R8: none; a Task is "the smallest unit of isolated execution ... AX does not try to model that shape" ([concepts.md](https://github.com/google/ax/blob/main/docs/concepts.md)).
- R10: Kubernetes 1.36 or later, Substrate with a gVisor worker pool, PostgreSQL and ax-server ([installation.md](https://github.com/google/ax/blob/main/docs/installation.md)), on a v1alpha1 API with no versioned migrations.

AX stays what ADR-0006 made it: a containment backend that could sit under the runner Strategy, which needs an outer orchestrator. It does not compete for the line layer.

### Spike plans

The two strongest are extending the controller and Gas City under it. No spike runs without Scott's approval, and neither calls a paid model.

Extending the controller needs no separate spike: its pilot on line G (section 2.13, step 1) is the spike, with the pass criteria listed there, and its first two builds come before it.

Gas City is the one framework that could take the queue and control layer. A half-day spike on dev decides whether it should, and Attractor's graph is out of scope for it, since B-78 already runs a line's graph. It passes if:

1. One city comes up on dev with the file bead store (`GC_BEADS=file`), with no Dolt server, and holds no GitHub credential.
2. Line G runs as a pool of one agent whose `exec:` script starts one `af-remote run` per bead and closes the bead when the run's record lands in the run directory.
3. A P0 bead added while a run is going runs next.
4. `gc rig suspend` lets the current run finish and starts nothing after it.
5. Closing a bead as abandoned and killing its session ends the run within 30 seconds, leaves a record marked `reset`, and the line takes the next bead.
6. Replacing `~/af/bin/controller` and restarting the controller's timer leaves the city and its running bead untouched.
7. The record row of a bead's run carries the same fields and layer hashes as a pass's row.

Criteria 2 and 7 are where Gas City would earn its place: the `exec:` script would have to hold all the runner's work, the containers, `af-remote` and the record, while Gas City holds only the queue, so the spike measures how much of the line layer it replaces.

## 4. Recommendation

Extend the controller, with one runner process per line draining a backlog of rendered items, and pilot it on line G.

The trade-off: the factory writes and keeps the queue and control layer itself, about seven builds with the floor's step the largest, where Gas City would supply drained suspends, priority queues and code-owned formulas. In return the factory keeps its own containers and `af-remote`, the controller as the only holder of the GitHub login, its records and hashes, its budgets through the proxy, and a pin per line, which no framework offers together. The frameworks' strengths sit in the cheap part of the design: the backlog fold and the controls are perhaps a few hundred lines, while the expensive parts (the runners, the checks, consensus and the records) would stay ours under any framework. Gas City also orders work only by priority and age, has no reset verb, and needs tmux and a supervisor beside the controller.

Two ideas are worth taking from the frameworks. Attractor checkpoints after each node, so a runner killed mid-graph could resume at the next node instead of recording `interrupted` and starting the item again; that can follow once B-85 runs graphs in the runner. Gas City's drained suspend is the semantics section 2.5 gives `stop`.

If Scott wants the comparison measured for the series' post on frameworks against the controller, the Gas City spike above measures it. Its value is for the blog more than for the factory.

[ADR-0021](decisions/ADR-0021-each-line-drains-its-own-backlog.md) records the operating model and this recommendation as Proposed, for Scott to accept or revise.

## 5. Build items

Each build follows ADR-0013: a validator subagent writes the acceptance tests first, and they must fail on the base commit. The numbers follow B-80, which spec PR #251 holds. B-81 and B-82 come first, B-83 and B-84 make the pilot, B-87 can join the pilot, and B-85 and B-86 follow in order.

B-81, a line's files. A `line` module in `factory-core` holds the item type, the backlog's operations and their fold, results, verdicts and `control.json`, with two handles: one for the controller, which can append to the backlog and write controls, and one for the runner, which can write only `current.json`, runs, results and status. Every write is atomic. On its first read the controller moves the names in `HOLD` into the lines' `control.json` as `stop`. Tests cover a fold of add, move, remove and reset operations to the expected order; an item pending until its result exists, and a removed item never pending; an item whose `after` has no result passed over and the next one taken; a last log line without a newline ignored; a result file never seen half written; the runner's handle offering no way to write the backlog or controls; and `HOLD` naming rig-g and rig-d migrated to two stopped lines, with the file renamed.

B-82, the line runner. `af-line <L>` runs the loop of section 2.4 with the existing Docker and remote runners, writes results, status and `current.json`, acts on resets, stops and pins, and handles `SIGTERM`. Tests run it against a fake `docker` and B-55's fake `ssh` and cover: an item run and its result written after its run directory; a reset during a dev node ending the item as `reset` within five seconds, its container killed and the next item started; a reset during a laptop seat's plan unit ending the session, with no build unit started and `collect` called; a reset appended before the item started ignored; a stopped line or rig finishing the running item and starting nothing more, and `STOP` doing the same; a new pin making the runner exit only between items; a runner killed mid-item recording `interrupted` on restart, with its labelled containers killed; `SIGTERM` doing the same before exit; an item whose layer hashes differ from its pin ending `pin mismatch` with no container started; a `gh` on `PATH` that fails the test if run; only the line's own keys read from the env file; and `af-remote stop` sent when the line goes idle.

B-83, the controller's side. The controller renders items from a commit, resolving the graph and hashing the layers; fills backlogs by the policies of section 2.7; and gains the control and backlog subcommands of section 2.5 and `controller campaign add`. Tests cover an item rendered from a commit other than the checkout's, with that commit's layers and hashes; a live issue's items added at the front of every line with `fill = auto`, behind a live item already there; a live item arriving while a rerun item runs, adding a reset and re-adding the aborted item behind it; a rerun's items added at the back of each named line, a stopped line included; a line with `fill = manual` getting no item from an issue; a campaign file's items appended in order, each part 2 naming its part 1 item in `after`; and every subcommand writing only through the controller's handle.

B-84, the consumers for reruns, and the pilot. The record, check, push and gate consumers of section 2.8 drain every line's results, rerun parts only, and the pass skips a rig with `runner = "line"`. `systemd/af-line@.service` is added, and rig G moves to a runner. Tests cover a result's row written once across two passes; a `done` result checked against the part's suite and pushed, and its rerun answer commented when it passes; a `wall` result checked, as B-74 says; a `reset` or `interrupted` result recorded and neither checked nor pushed; an interrupted item re-added once; a consumer that missed three results catching up on its next pass; a part 2 whose part 1 result has no crate recorded `no part 1`; and a rig with `runner = "line"` given no seat by the pass.

B-85, graphs in the runner. B-78's executor moves into the shared library, and the runner runs an item's nodes by its graph. Lines B and C move to runners. Tests cover B-78's own graph tests passing through the runner; a reset during the second node ending the item as `reset` with no edge taken; and the row's `graph` and `nodes` unchanged from the pass's.

B-86, the floor. The validator becomes line V, the consensus consumer takes over B-59, B-66 and B-70 across the lines' results, the merge and explainer consumers take over from `to_main` and `Part::explain`, and the puzzle pass retires. Tests carry over every existing test of B-59, B-66 and B-70, driven through results in place of a round; cover a fast line's result checked once the validator's suite arrives; a stuck part removing its pending items from every backlog; a stopped line counted as out of runs; the explainer started only when every line's items for the part have results; and the merge to `main` after the gate's acceptance with no item for the part pending or running.

B-87, the Control Tower's lines. The tower pass merges each line's `status.json` and writes the metrics and floor labels of section 2.11, and drops `floor_pass`'s assumption that no G seat runs between passes. Tests cover each line state's code and label; backlog depth and the oldest item's age; a reset counted; a line stopped at B3 labelled so; and no field holding an answer or a line of `puzzle.md` from the fixtures.

## What I could not check

- Whether llama.cpp abandons a generation when its client disconnects, which bounds how fast a reset on the laptop frees the model.
- Gas City's `exec:` runtime in practice, and how its GitHub gates scope `gh`'s login.
- OpenRig's contributor count, which looks high for a project with one maintainer.
- Whether dev's kernel meets AX's local mode (6.8 or later); it matters only if AX is reconsidered as a containment backend.
- The cost estimate for the builds, which is a judgment from the size of today's pass and B-78's executor, not a measurement.

## Patterns

- GoF Command: each backlog item, with the backlog as its append-only log.
- Bulkhead (Nygard, Release It!): one runner process per line, so a slow or failed line holds up no other. Not yet in the dot-patterns library; flagged for capture.
- The backlog query of medallion-ingest-pipeline: pending items and each consumer's work are queries over results, never stored flags.
- GoF Strategy: the Docker and remote runners, unchanged.
- GoF State, as data: the runner's states.
- Single writer: every file under a line has one writer.
- In the series' production frame: pull, with each backlog the buffer before a line and each output queue the buffer after it, and the andon cord at three levels, the factory's `STOP`, a line's stop and a rig's stop.
