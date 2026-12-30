"""Tests for factory_runs.py. The last one needs the private run records:

    AF_DATA=/path/to/agent-factory-data python3 -m unittest discover -s kit/dev
"""

import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

TOOL = Path(__file__).with_name("factory_runs.py")


def node(name, edge, tokens=10, calls=2, status="Finished"):
    return {"id": name, "edge": edge, "status": status,
            "tokens_output": tokens, "tool_calls": calls}


def record(nodes, run=1, line="b", day=1, part=1):
    return {"graph": {"name": line}, "nodes": nodes, "run": run, "day": day, "part": part}


def straight(**review):
    return [node("B1", "B2"), node("B2", "B3"), node("B3", "inspect", **review)]


class FactoryRuns(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.data = Path(folder.name)
        (self.data / "2026/records").mkdir(parents=True)

    def run_tool(self, data):
        return subprocess.run([sys.executable, str(TOOL), str(data)], stdout=subprocess.PIPE,
                              stderr=subprocess.PIPE, universal_newlines=True)

    def flagged(self, *records):
        text = "".join(json.dumps(r) + "\n" for r in records)
        (self.data / "2026/records/runs.jsonl").write_text(text, encoding="utf-8")
        result = self.run_tool(self.data)
        self.assertEqual(result.returncode, 0, result.stderr)
        return result.stdout.splitlines()

    def test_clean_run_and_rework_loop(self):
        loop = [node("B1", "B2"), node("B2", "B3"), node("B3", "B2"), node("B2", "inspect")]
        self.assertEqual(self.flagged(record(straight()), record(loop)),
                         ["2 graph runs, 0 flagged"])

    def test_reviewer_that_never_reached_its_model(self):
        self.assertEqual(self.flagged(record(straight(tokens=0, calls=0), day=10, part=2)),
                         ["line B day 10 part 2 run 1: no-work", "1 graph runs, 1 flagged"])

    def test_wall_clock_stop(self):
        nodes = [node("B1", "B2"), node("B2", None, status="WallClock")]
        self.assertEqual(self.flagged(record(nodes))[0], "line B day 1 part 1 run 1: incomplete")

    def test_later_run_may_restart_at_the_builder(self):
        self.assertEqual(self.flagged(record(straight()[1:], run=2)),
                         ["1 graph runs, 0 flagged"])

    def test_first_run_may_not(self):
        self.assertEqual(self.flagged(record(straight()[1:]))[0],
                         "line B day 1 part 1 run 1: illegal-route missing-step")

    def test_records_without_a_graph_are_left_out(self):
        self.assertEqual(self.flagged({"day": 1, "part": 1}), ["0 graph runs, 0 flagged"])

    def test_folder_without_records_is_an_error(self):
        result = self.run_tool(self.data / "nowhere")
        self.assertEqual(result.returncode, 2)
        self.assertIn("no run records", result.stderr)

    @unittest.skipUnless(os.environ.get("AF_DATA"), "AF_DATA is not set")
    def test_the_event(self):
        result = self.run_tool(os.environ["AF_DATA"])
        self.assertEqual(sorted(result.stdout.splitlines()), sorted([
            "line I day %d part %d run 1: no-work" % (day, part)
            for day in (6, 9, 10) for part in (1, 2)] + [
            "line B day 10 part 2 run 1: no-work",
            "line C day 7 part 1 run 1: incomplete",
            "line C day 9 part 2 run 1: incomplete",
            "line C day 11 part 2 run 1: incomplete",
            "108 graph runs, 10 flagged"]), result.stderr)


if __name__ == "__main__":
    unittest.main()
