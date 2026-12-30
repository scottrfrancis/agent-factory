#!/usr/bin/env python3
"""Check a run's log against the graph it was meant to follow.

    check_run.py check GRAPH.json RUN.jsonl      fail if the run broke a rule
    check_run.py unused GRAPH.json RUN.jsonl...  list steps and routes no run used

A run that begins partway through on purpose needs "--from STEP", and the graph has
to list that step under "restarts" with the earlier steps it assumes were done.
The checker can't confirm that they were: the caller vouches for them.

Exit status: 0 the run is clean, 1 it broke a rule, 2 the input can't be used.
Needs Python 3.9 and nothing else. Makes no model or network calls.
"""

import argparse
import json
import sys
from collections import Counter

FINISHED, FAILED = "finished", "failed"

STEP_REQUIRED = {"next", "required", "max_visits", "min_model_calls"}
STEP_OPTIONAL = {"on_failure", "writes"}
ENTRY_FIELDS = ("step", "status", "model_calls", "files_written", "next")


class Unusable(Exception):
    """The graph or the log can't be read as one."""


def is_count(value):
    return isinstance(value, int) and not isinstance(value, bool) and value >= 0


def is_names(value):
    return isinstance(value, list) and all(isinstance(v, str) and v for v in value)


# Reading the graph

def no_repeats(pairs):
    seen = {}
    for key, value in pairs:
        if key in seen:
            raise Unusable("key %r appears twice" % key)
        seen[key] = value
    return seen


def read_text(path):
    try:
        with open(path, encoding="utf-8") as handle:
            return handle.read()
    except (OSError, UnicodeDecodeError) as error:
        raise Unusable("can't read %s: %s" % (path, error))


def check_keys(where, value, required, optional=frozenset()):
    if not isinstance(value, dict):
        raise Unusable("%s must be an object" % where)
    for key in sorted(required - set(value)):
        raise Unusable("%s doesn't state %r" % (where, key))
    for key in sorted(set(value) - required - optional):
        raise Unusable("%s has an unknown key %r" % (where, key))


def load_graph(path):
    try:
        graph = json.loads(read_text(path), object_pairs_hook=no_repeats)
    except ValueError as error:
        raise Unusable("%s is not JSON: %s" % (path, error))
    except Unusable as error:
        raise Unusable("%s: %s" % (path, error))

    check_keys("the graph", graph, {"name", "start", "steps", "ends"}, {"restarts"})
    steps, ends = graph["steps"], graph["ends"]
    if not isinstance(steps, dict) or not isinstance(ends, dict):
        raise Unusable("the graph's steps and ends must be objects")

    for name, end in ends.items():
        check_keys("end %r" % name, end, {"accepted"})
        if not isinstance(end["accepted"], bool):
            raise Unusable("end %r: accepted must be true or false" % name)
        if name in steps:
            raise Unusable("%r is both a step and an end" % name)
    if not any(end["accepted"] for end in ends.values()):
        raise Unusable("no end has accepted set to true")
    if not isinstance(graph["start"], str) or graph["start"] not in steps:
        raise Unusable("start names %r, which is not a step" % (graph["start"],))

    writers = {}
    for name, step in steps.items():
        where = "step %r" % name
        check_keys(where, step, STEP_REQUIRED, STEP_OPTIONAL)
        if not isinstance(step["required"], bool):
            raise Unusable("%s: required must be true or false" % where)
        for key in ("max_visits", "min_model_calls"):
            if not is_count(step[key]):
                raise Unusable("%s: %s must be a whole number" % (where, key))
        step.setdefault("on_failure", [])
        step.setdefault("writes", [])
        for key in ("next", "on_failure", "writes"):
            if not is_names(step[key]):
                raise Unusable("%s: %s must be a list of names" % (where, key))
        for target in step["next"] + step["on_failure"]:
            if target not in steps and target not in ends:
                raise Unusable("%s routes to %r, which is not in the graph" % (where, target))
        for file in step["writes"]:
            if file in writers:
                raise Unusable("%s and step %r both declare %s" % (where, writers[file], file))
            writers[file] = name

    restarts = graph.setdefault("restarts", {})
    if not isinstance(restarts, dict):
        raise Unusable("the graph's restarts must be an object")
    for name, restart in restarts.items():
        where = "restart %r" % name
        check_keys(where, restart, {"assumes"})
        if not is_names(restart["assumes"]):
            raise Unusable("%s: assumes must be a list of names" % where)
        for step in [name] + restart["assumes"]:
            if step not in steps:
                raise Unusable("%s names %r, which is not a step" % (where, step))
    return graph


def restarted(graph, step):
    """The graph as it applies to a run that begins at STEP on purpose."""
    if step not in graph["restarts"]:
        raise Unusable("the graph has no restart at %r" % step)
    assumed = graph["restarts"][step]["assumes"]
    steps = {name: dict(rules, required=rules["required"] and name not in assumed)
             for name, rules in graph["steps"].items()}
    return dict(graph, start=step, steps=steps)


# Reading the log

def load_log(path):
    entries = []
    for number, line in enumerate(read_text(path).split("\n"), 1):
        if not line.strip():
            continue
        where = "%s line %d" % (path, number)
        try:
            entry = json.loads(line, object_pairs_hook=no_repeats)
        except ValueError as error:
            raise Unusable("%s is not JSON: %s" % (where, error))
        except Unusable as error:
            raise Unusable("%s: %s" % (where, error))
        if not isinstance(entry, dict):
            raise Unusable("%s must be an object" % where)
        for field in ENTRY_FIELDS:
            if field not in entry:
                raise Unusable("%s has no %r" % (where, field))
        valid = {
            "step": isinstance(entry["step"], str),
            "status": entry["status"] in (FINISHED, FAILED),
            "model_calls": is_count(entry["model_calls"]),
            "files_written": is_names(entry["files_written"]),
            "next": entry["next"] is None or isinstance(entry["next"], str),
        }
        for field in ENTRY_FIELDS:
            if not valid[field]:
                raise Unusable("%s: %s can't be %r" % (where, field, entry[field]))
        entries.append(entry)
    return entries


# The rules. Each yields (rule, message) for every violation it finds.

def failure_routes(graph, step):
    refusals = [name for name, end in graph["ends"].items() if not end["accepted"]]
    return step["on_failure"] + refusals


def check_routes(graph, log):
    """Every step was reached, and left, by a declared route."""
    expected = graph["start"]
    for entry in log:
        name, target = entry["step"], entry["next"]
        if name != expected:
            yield "illegal-route", "%s ran where the route led to %s" % (name, expected)
        elif name not in graph["steps"]:
            yield "illegal-route", "%s is not a step in the graph" % name
        if (name in graph["steps"] and entry["status"] == FINISHED
                and target is not None and target not in graph["steps"][name]["next"]):
            yield "illegal-route", "%s may not go to %s" % (name, target)
        expected = target


def check_failed_steps(graph, log):
    """A failed step went to a failure route, never onward as if it had worked."""
    for entry in log:
        step = graph["steps"].get(entry["step"])
        if step and entry["status"] == FAILED and entry["next"] is not None:
            if entry["next"] not in failure_routes(graph, step):
                yield "failed-step", "%s failed and the run went on to %s" % (
                    entry["step"], entry["next"])


def check_work(graph, log):
    """A finished step called its model as often as it had to."""
    for entry in log:
        step = graph["steps"].get(entry["step"])
        if step and entry["status"] == FINISHED:
            if entry["model_calls"] < step["min_model_calls"]:
                yield "no-work", "%s is marked finished with %d model calls, and needs %d" % (
                    entry["step"], entry["model_calls"], step["min_model_calls"])


def check_postconditions(graph, log):
    """A finished step wrote every file it had to, on every visit."""
    for entry in log:
        step = graph["steps"].get(entry["step"])
        if step and entry["status"] == FINISHED:
            for file in step["writes"]:
                if file not in entry["files_written"]:
                    yield "postcondition", "%s finished without writing %s" % (
                        entry["step"], file)


def check_writers(graph, log):
    """No step wrote a file that belongs to another."""
    owners = {file: name for name, step in graph["steps"].items() for file in step["writes"]}
    for entry in log:
        for file in entry["files_written"]:
            if owners.get(file, entry["step"]) != entry["step"]:
                yield "wrong-writer", "%s wrote %s, which belongs to %s" % (
                    entry["step"], file, owners[file])


def check_limits(graph, log):
    """No step ran more often than its limit."""
    visits = Counter(entry["step"] for entry in log)
    for name, step in graph["steps"].items():
        if visits[name] > step["max_visits"]:
            yield "limit", "%s ran %d times, and its limit is %d" % (
                name, visits[name], step["max_visits"])


def check_required(graph, log):
    """An accepted run included every required step."""
    end = graph["ends"].get(log[-1]["next"]) if log else None
    if end and end["accepted"]:
        ran = {entry["step"] for entry in log}
        for name, step in graph["steps"].items():
            if step["required"] and name not in ran:
                yield "missing-step", "the run was accepted and %s never ran" % name


def check_complete(graph, log):
    """The run reached an end."""
    if not log:
        yield "incomplete", "the log is empty"
    elif log[-1]["next"] not in graph["ends"]:
        yield "incomplete", "the log stops after %s, before any end" % log[-1]["step"]


RULES = (check_routes, check_failed_steps, check_work, check_postconditions,
         check_writers, check_limits, check_required, check_complete)


def violations(graph, log):
    return [found for rule in RULES for found in rule(graph, log)]


# Commands

def run_check(graph, path):
    found = violations(graph, load_log(path))
    for rule, message in found:
        print("%s: %s" % (rule, message))
    if found:
        print("FAILED %s: %d violation%s" % (path, len(found), "s"[len(found) == 1:]))
        return 1
    print("ok %s" % path)
    return 0


def run_unused(graph, paths):
    ran, taken = set(), set()
    for path in paths:
        for entry in load_log(path):
            ran.add(entry["step"])
            taken.add((entry["step"], entry["status"], entry["next"]))
    print("%d run%s read" % (len(paths), "s"[len(paths) == 1:]))
    for name in graph["steps"]:
        if name not in ran:
            print("step never ran: %s" % name)
    for name, step in graph["steps"].items():
        for target in step["next"]:
            if (name, FINISHED, target) not in taken:
                print("route never taken: %s -> %s" % (name, target))
        for target in step["on_failure"]:
            if (name, FAILED, target) not in taken:
                print("failure route never taken: %s -> %s" % (name, target))
    return 0


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    commands = parser.add_subparsers(dest="command", required=True)
    check = commands.add_parser("check", help="fail if a run broke a rule")
    check.add_argument("graph")
    check.add_argument("log")
    check.add_argument("--from", dest="restart", metavar="STEP",
                       help="the run began at this step on purpose")
    unused = commands.add_parser("unused", help="list steps and routes no run used")
    unused.add_argument("graph")
    unused.add_argument("logs", nargs="+")
    args = parser.parse_args(argv)
    try:
        graph = load_graph(args.graph)
        if args.command == "check":
            if args.restart is not None:
                graph = restarted(graph, args.restart)
            return run_check(graph, args.log)
        return run_unused(graph, args.logs)
    except Unusable as error:
        print("check_run: %s" % error, file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
