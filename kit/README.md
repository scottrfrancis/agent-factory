# graph-kit

An agent can skip a step and still hand you a result that looks right. This kit checks the steps. You declare what a run must do, your runner logs what it did, and a short script fails the run if the two disagree.

It needs Python 3.9 or later and nothing else. It makes no model or network calls.

## Try it

The example is a small job, adding a CSV export, done by a planner, a builder and a reviewer. From this folder, check a good run:

```console
$ python3 check_run.py check examples/plan-build-review/graph.json examples/plan-build-review/logs/good.jsonl
ok examples/plan-build-review/logs/good.jsonl
```

In the next run the reviewer never reached its model, and the runner marked it finished anyway:

```console
$ python3 check_run.py check examples/plan-build-review/graph.json examples/plan-build-review/logs/reviewer-did-nothing.jsonl; echo "exit $?"
no-work: review is marked finished with 0 model calls, and needs 1
postcondition: review finished without writing REVIEW.md
FAILED examples/plan-build-review/logs/reviewer-did-nothing.jsonl: 2 violations
exit 1
```

In this one the builder wrote its own review:

```console
$ python3 check_run.py check examples/plan-build-review/graph.json examples/plan-build-review/logs/builder-wrote-the-review.jsonl
postcondition: review finished without writing REVIEW.md
wrong-writer: build wrote REVIEW.md, which belongs to review
FAILED examples/plan-build-review/logs/builder-wrote-the-review.jsonl: 2 violations
```

The other files in `logs/` cover the remaining rules, and a rework run described below.

The script exits 0 for a clean run, 1 for a run that broke a rule and 2 for a graph or log it can't use, so a runner or a CI job can stop on anything but 0.

## Decide what to declare

Ask of each step: would you accept a run in which the model skipped it?

- If you would, leave it to the agent. How to split the work, what to read and when to backtrack usually belong here.
- If you wouldn't, declare it. The check that accepts the result, approvals before anything that can't be undone, and the files a run must leave usually belong here.

If you're still working the problem out with the agent, you don't need a graph yet. When you do, keep it small.

## Declare the graph

This is the example's graph, in a file that the agent can't edit:

```json
{
  "name": "plan-build-review",
  "start": "plan",
  "steps": {
    "plan": {
      "next": ["build"],
      "required": true,
      "max_visits": 1,
      "min_model_calls": 1,
      "writes": ["PLAN.md"]
    },
    "build": {
      "next": ["review"],
      "required": true,
      "max_visits": 2,
      "min_model_calls": 1
    },
    "review": {
      "next": ["build", "accept"],
      "required": true,
      "max_visits": 2,
      "min_model_calls": 1,
      "writes": ["REVIEW.md"],
      "on_failure": ["alert"]
    },
    "alert": {
      "next": ["stopped"],
      "required": false,
      "max_visits": 1,
      "min_model_calls": 0
    }
  },
  "ends": {
    "accept": {"accepted": true},
    "stopped": {"accepted": false}
  },
  "restarts": {
    "build": {"assumes": ["plan"]}
  }
}
```

Each step states four things: where it may go `next`, whether an accepted run is `required` to include it, its `max_visits`, and its `min_model_calls`. There are no defaults for these, and a misspelled key is an error, so a rule can't be switched off by accident. Use 0 for `min_model_calls` when a step is plain code.

Two more are optional. `writes` lists the files the step must write on every visit, which no other step may write. `on_failure` lists where the step may go if it fails. A failed step may always go to an end that isn't `accepted`.


## Log the run

The log is one JSON object per line, one line per step taken, in order:

```jsonl
{"step": "build", "status": "finished", "model_calls": 19, "files_written": ["export.py", "test_export.py"], "next": "review"}
```

`status` is `finished` or `failed`. `next` is the step or end that the run went to, or `null` if it stopped there. If your runner is in Python, this will write it:

```python
import json

def log_step(path, step, ok, model_calls, files_written, next_step):
    entry = {"step": step, "status": "finished" if ok else "failed",
             "model_calls": model_calls, "files_written": files_written,
             "next": next_step}
    with open(path, "a", encoding="utf-8") as log:
        log.write(json.dumps(entry) + "\n")
```

Write the log from the runner, where the agent can't edit it. Take `model_calls` from the usage your harness or model proxy reports, and `files_written` from the files that changed while the step ran. A log that the agent writes only tells you what the agent says it did.

## What it checks

| Rule | The run fails when | Classical name |
| --- | --- | --- |
| `illegal-route` | a step ran out of turn, or went somewhere it may not go | [Path testing](https://nvlpubs.nist.gov/nistpubs/Legacy/SP/nistspecialpublication500-235.pdf) |
| `missing-step` | the run was accepted without a required step | [Invariant](https://lamport.azurewebsites.net/pubs/proving.pdf) |
| `no-work` | a step finished with too few model calls | [Postcondition](https://se.inf.ethz.ch/~meyer/publications/computer/contract.pdf) |
| `postcondition` | a step finished without writing its files | Postcondition |
| `wrong-writer` | a step wrote a file that belongs to another | [Least privilege](https://web.mit.edu/Saltzer/www/publications/protection/Basic.html) |
| `failed-step` | a step failed and the run carried on as if it had worked | |
| `limit` | a step ran more often than `max_visits` | |
| `incomplete` | the log stops before an end | |

It checks that the steps happened and left their files. It doesn't read the files, so a careless review with the right name passes. Keep your tests and your own review of the result.

## Runs that restart partway

A rework run may begin at the builder and keep the earlier plan. List that step under `restarts`, with the steps it assumes were done, and name it when you check the run:

```console
$ python3 check_run.py check examples/plan-build-review/graph.json examples/plan-build-review/logs/rework.jsonl --from build
ok examples/plan-build-review/logs/rework.jsonl
```

Without `--from` the run fails, because a run that skipped its planner by accident leaves the same log. The script takes your word that the earlier steps were done.

## Find steps nobody uses

Give it all your logs, and it lists the steps and routes that never fired:

```console
$ python3 check_run.py unused examples/plan-build-review/graph.json examples/plan-build-review/logs/good.jsonl
1 run read
step never ran: alert
failure route never taken: review -> alert
route never taken: alert -> stopped
```

Read the list before you delete anything. An error handler that never ran may be doing its job.

## Where it came from

The idea of testing the route a run took, and the report of unused steps, come from Ken Huang's book [*Graph Engineering for Agentic AI Systems*](https://kenhuangus.substack.com/p/inside-the-book-graph-engineering). The code and wording here are our own.

We tried the checker on 108 recorded runs of a small software factory. It flagged ten, and all ten were real: seven in which the reviewer never reached its model, and three that ran out of time. Those records don't list the files each step wrote, so only the example and the tests cover the two file rules.

Run the tests with `python3 -m unittest discover -s tests`.
