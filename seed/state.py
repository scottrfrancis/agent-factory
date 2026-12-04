#!/usr/bin/env python3
"""The seed's issue-thread parser (stage 0, deleted by B-11).

Reads `gh issue list --json number,title,body,state,author,comments` for the `build` label on
stdin and prints shell assignments naming the next action for `factory` or `gate`.

Data-diode list control: an issue body counts only from the factory's account, a result only
from the factory's account and a verdict only from the gate's, each in its exact format with
every required field once and no unknown field. Anything else is ignored.
"""
import json
import re
import shlex
import sys
from dataclasses import dataclass, field
from typing import Any

FACTORY = "scottrfrancis"
GATE = "hasami-scootersoft"
HEX40 = re.compile(r"^[0-9a-f]{40}$")
BUILD_ID = re.compile(r"^B-\d{2}$")
SPEC = re.compile(r"^(none|docs/plan\.md#[a-z0-9-]+)$")
BRANCH = re.compile(r"^build/B-\d{2}-\d{1,2}$")
TEST_PATH = re.compile(r"^crates/[a-z0-9-]+/tests/[A-Za-z0-9_-]+\.rs$")
RESULTS = {"accepted", "mismatch", "build-failed", "tests-failed", "not-red", "out-of-scope"}
FAILURES = RESULTS - {"accepted"}
MAX_ATTEMPTS = 4  # the first run and three reruns, then the line stops


@dataclass
class Build:
    number: int
    title: str
    open: bool
    id: str
    spec: str
    deps: list[str]
    events: list[tuple[str, dict[str, Any]]] = field(default_factory=list)

    def waiting_on_gate(self) -> bool:
        return bool(self.events) and self.events[-1][0] == "result"

    def last_verdict(self) -> str:
        return self.events[-1][1]["result"] if self.events and self.events[-1][0] == "verdict" else ""

    def failures(self) -> list[str]:
        return [v["result"] for kind, v in self.events if kind == "verdict" and v["result"] in FAILURES]


def fields(body: str | None, header: str, required: tuple[str, ...]) -> dict[str, str] | None:
    lines = [line.rstrip() for line in (body or "").strip().splitlines()]
    if not lines or lines[0] != header:
        return None
    out: dict[str, str] = {}
    for line in lines[1:]:
        key, sep, value = line.partition(": ")
        if not sep or key not in required or key in out or not value:
            return None
        out[key] = value
    return out if all(key in out for key in required) else None


def parse_result(body: str) -> dict[str, Any] | None:
    f = fields(body, "factory-result v1", ("kind", "rig", "branch", "base", "commit", "tests"))
    if not f or f["kind"] != "build" or f["rig"] != "rig-a" or not BRANCH.match(f["branch"]):
        return None
    if not (HEX40.match(f["base"]) and HEX40.match(f["commit"])):
        return None
    tests = [t.strip() for t in f["tests"].split(",")]
    if not all(TEST_PATH.match(t) for t in tests):
        return None
    return {**f, "tests": tests}


def parse_verdict(body: str) -> dict[str, str] | None:
    f = fields(body, "factory-verdict v1", ("commit", "result"))
    if not f or not HEX40.match(f["commit"]) or f["result"] not in RESULTS:
        return None
    return f


def thread(issue: dict[str, Any]) -> list[tuple[str, dict[str, Any]]]:
    """The factory's results, and the gate's verdicts on the result just before each, oldest first."""
    events: list[tuple[str, dict[str, Any]]] = []
    for c in sorted(issue.get("comments") or [], key=lambda c: c["createdAt"]):
        who = (c.get("author") or {}).get("login")
        if who == FACTORY and (r := parse_result(c["body"])):
            events.append(("result", r))
        elif who == GATE and (v := parse_verdict(c["body"])):
            if events and events[-1][0] == "result" and events[-1][1]["commit"] == v["commit"]:
                events.append(("verdict", v))
    return events


def parse_issue(issue: dict[str, Any]) -> Build | None:
    if (issue.get("author") or {}).get("login") != FACTORY:
        return None
    f = fields(issue.get("body"), "factory-build v1", ("id", "spec", "depends-on"))
    if not f or not BUILD_ID.match(f["id"]) or not SPEC.match(f["spec"]):
        return None
    deps = [] if f["depends-on"] == "none" else [d.strip() for d in f["depends-on"].split(",")]
    if not all(BUILD_ID.match(d) for d in deps):
        return None
    return Build(issue["number"], issue["title"], issue["state"] == "OPEN", f["id"], f["spec"], deps,
                 thread(issue))


def emit(**kv: object) -> None:
    for key, value in kv.items():
        print(f"{key}={shlex.quote(str(value))}")


def factory(builds: list[Build]) -> None:
    done = {b.id for b in builds if not b.open and b.last_verdict() == "accepted"}
    for b in builds:  # one build at a time: wait while the gate owes a verdict or a merge
        if b.open and (b.waiting_on_gate() or b.last_verdict() == "accepted"):
            return emit(action="wait", id=b.id)
    for b in builds:
        if not b.open or not all(d in done for d in b.deps):
            continue
        failures = b.failures()
        if len(failures) >= MAX_ATTEMPTS:
            return emit(action="stop", id=b.id, reason=f"{len(failures)} failed verdicts")
        return emit(action="run", issue=b.number, id=b.id, title=b.title, spec=b.spec,
                    attempt=len(failures) + 1, verdict=failures[-1] if failures else "")
    return emit(action="idle")


def gate(builds: list[Build]) -> None:
    for b in builds:
        if b.open and b.waiting_on_gate():
            r = b.events[-1][1]
            if r["branch"].startswith(f"build/{b.id}-"):
                return emit(action="check", issue=b.number, id=b.id, title=b.title, branch=r["branch"],
                            base=r["base"], commit=r["commit"], tests=" ".join(r["tests"]))
    return emit(action="idle")


def main() -> None:
    role = sys.argv[1] if len(sys.argv) == 2 else ""
    if role not in ("factory", "gate"):
        sys.exit("usage: state.py factory|gate < issues.json")
    builds = sorted(filter(None, map(parse_issue, json.load(sys.stdin))), key=lambda b: b.id)
    (factory if role == "factory" else gate)(builds)


if __name__ == "__main__":
    main()
