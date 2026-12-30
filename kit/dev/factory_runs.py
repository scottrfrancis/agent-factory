#!/usr/bin/env python3
"""Run the checker over the factory's own graph runs. Not part of the released kit.

    factory_runs.py /path/to/agent-factory-data

Prints a line for each run that broke a rule: its line, day, part and the rules. The
records don't list the files a step wrote, so the file rules aren't tested here. They
count tool calls and tokens instead of model calls, so a step with neither is taken
to have made none.
"""

import json
import sys
from pathlib import Path

KIT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(KIT / "skills/graph-review/scripts"))
import check_run  # noqa: E402


def graph_for(line):
    """Lines B, C and I share one graph: plan, build, review, at most one rework."""
    plan, build, review = (line + number for number in "123")

    def step(visits, *targets):
        return {"next": list(targets), "required": True, "max_visits": visits,
                "min_model_calls": 1, "on_failure": [], "writes": []}

    return {
        "name": line,
        "start": plan,
        "steps": {plan: step(1, build),
                  build: step(2, review, "inspect"),
                  review: step(1, build, "inspect")},
        "ends": {"inspect": {"accepted": True}},
        "restarts": {build: {"assumes": [plan]}},
    }


def log_for(record):
    return [{"step": node["id"],
             "status": check_run.FINISHED if node["status"] == "Finished" else check_run.FAILED,
             "model_calls": max(node["tool_calls"], int(node["tokens_output"] > 0)),
             "files_written": [],
             "next": node["edge"]} for node in record["nodes"]]


def broken_rules(record):
    line = record["graph"]["name"].upper()
    graph, log = graph_for(line), log_for(record)
    # A second or later run is a rework, which keeps the first run's plan.
    if record["run"] > 1 and log[0]["step"] in graph["restarts"]:
        graph = check_run.restarted(graph, log[0]["step"])
    return [rule for rule, _ in check_run.violations(graph, log)]


def main(data):
    files = sorted(Path(data).glob("*/records/*.jsonl"))
    if not files:
        print("factory_runs: no run records under %s" % data, file=sys.stderr)
        return 2
    total = flagged = 0
    for file in files:
        for text in file.read_text(encoding="utf-8").splitlines():
            record = json.loads(text)
            if not (record.get("graph") and record.get("nodes")):
                continue
            total += 1
            rules = broken_rules(record)
            if rules:
                flagged += 1
                print("line %s day %d part %d run %d: %s" % (
                    record["graph"]["name"].upper(), record["day"], record["part"],
                    record["run"], " ".join(rules)))
    print("%d graph runs, %d flagged" % (total, flagged))
    return 0


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("usage: factory_runs.py /path/to/agent-factory-data")
    sys.exit(main(sys.argv[1]))
