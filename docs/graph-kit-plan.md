# Graph kit plan

Status: accepted by Scott, 2026-12-29. Steps 1 to 4 are built (B-105 to B-108). The skill failed its trial, so the checker ships alone (Scott, 2026-12-30). Step 5, the fresh install, is next.

## Purpose

The kit helps someone who already runs an agent workflow decide which steps to declare in code, then check that each run took those steps. It packages the ideas in the review of Ken Huang's *Graph Engineering for Agentic AI Systems* (draft in the blogs repo, `agent-factory/drafts/graph-engineering-review.md`) so that a reader can install them and try them the same day.

A skill is advice that a model can skip. Any check that must always happen is therefore a script, called by a runner or by CI.

## What ships

| Part | Job |
| --- | --- |
| `check_run` script | Compares one run's log with the declared graph and exits non-zero on a violation. No model, no network |
| Worked example | A three-step graph (plan, build, review) with one good log and several bad ones |
| README | How to decide which steps to declare, by asking of each, "Would you accept a run in which the model skipped this?" Then how to declare them, log a run and check it |

A design-review skill was built and tried, and doesn't ship. On a workflow it hadn't been written for, it found 28 of 40 planted faults, against 29 for the same local model without it. The skill, both trials and the scores are in `kit/dev/skill-trial/`.

## The checker

It reads two JSON files. The graph lists its steps, the allowed next steps, a visit limit per step, which steps every accepted run must include, and the evidence each step must leave. The log has one line per step taken, with its status, model calls, files written and next step.

| Violation | Example |
| --- | --- |
| Illegal route | Build goes straight to accept |
| Required step missing | The run was accepted and review never ran |
| Step did no work | Review is marked finished with zero model calls |
| Postcondition failed | `REVIEW.md` is missing, or an earlier step wrote it |
| Limit exceeded | A third trip round a loop capped at two |
| Incomplete run | The log stops before an end step |

A second mode reads many logs and lists the steps and routes that never fired. It is a report and never fails a build, because an unused error handler may be doing its job.

## Layout

```text
kit/
  check_run.py
  examples/plan-build-review/
  tests/
  dev/            (stays in this repo)
  README.md
```

## Build order

Each step is a small PR, tests first. The next free build number is B-105.

1. **Checker.** Write a failing test for each violation above, then the script. Each rule gets a mutation check: remove the rule and its test must fail.
2. **Factory adapter.** Convert the 108 graph-run records in `agent-factory-data` to the log format and run the checker over them. The adapter, `kit/dev/factory_runs.py`, is a test tool and does not ship. It flags ten runs, all true alarms: the seven missing reviews and three wall-clock stops.
3. **Example and README.** Every command in the README runs in a test.
4. **Skill.** Try it on a workflow with planted faults and on a sound one, with and without the skill. It failed the second trial.
5. **Fresh install.** Install on a machine with no factory files and follow only the README.

## Ready to publish when

- The checker flags all seven factory runs in which the reviewer never reached its model: line I on days 6, 9 and 10, both parts, and line B on day 10 part 2.
- Someone has read every other run it flags among the remaining 101 and marked it a true or false alarm. The README reports both counts.
- The three line C runs that hit the wall limit are reported as incomplete.
- A new user gets from download to a caught violation in ten minutes.

The records hold token counts, tool calls, status and route, but no list of files written. The factory runs can therefore test every rule except the file postcondition, which relies on the example.

## Limits

- **Out of scope:** running graphs, drawing them, retries, checkpoints, a framework, and fixing the factory's own runner.
- **Private data:** records, logs, puzzle text, inputs and answers stay in `agent-factory-data`. The kit's examples are invented, and only counts from the factory runs are published.
- **Credit:** the README credits Huang for path tests on recorded runs and for the retirement report. The code and wording are ours.
- **Spend:** the checker needs no model. The skill trials ran on `dev-ai.local`.

## Decisions (Scott, 2026-12-29)

1. **Language.** Python 3.9 with only the standard library, so readers have nothing to compile.
2. **Home.** Build in `kit/` here, then copy it to its own small repo at release, so a reader's download is free of the factory.
3. **Name.** `graph-kit`.

## Runs that restart partway

A factory rework run starts at the builder on purpose, with the plan kept from the run before. A graph lists such a step under `restarts`, with the earlier steps it assumes were done, and the caller names it with `--from`. Without `--from` the run fails, because a run that skipped its planner by accident produces the same log. The checker takes the caller's word that the assumed steps were done.

## Release

Publish the book review first. The kit follows with a short post of its own, and the review can link to it then.
