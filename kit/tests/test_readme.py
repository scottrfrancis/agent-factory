"""Runs every command in the README and compares what it prints."""

import json
import re
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

KIT = Path(__file__).parents[1]
README = KIT / "README.md"
EXAMPLE = KIT / "examples/plan-build-review"
CHECKER = "skills/graph-review/scripts/check_run.py"


def blocks(language):
    text = README.read_text(encoding="utf-8") if README.exists() else ""
    return re.findall(r"^```%s\n(.*?)^```$" % language, text, re.M | re.S)


def commands():
    """(command, expected output) for each "$ " line in a console block."""
    for block in blocks("console"):
        for part in re.split(r"^\$ ", block, flags=re.M)[1:]:
            command, _, output = part.partition("\n")
            yield command, output


def run(command):
    return subprocess.run(["bash", "-c", command], cwd=str(KIT), stdout=subprocess.PIPE,
                          stderr=subprocess.STDOUT, universal_newlines=True)


class Readme(unittest.TestCase):
    def test_every_command_prints_what_the_readme_says(self):
        found = list(commands())
        self.assertGreaterEqual(len(found), 4)
        for command, expected in found:
            with self.subTest(command=command):
                self.assertEqual(run(command).stdout, expected)

    def test_the_graph_it_shows_is_the_example(self):
        shown = [json.loads(block) for block in blocks("json")]
        self.assertIn(json.loads((EXAMPLE / "graph.json").read_text()), shown)

    def test_the_log_line_it_shows_is_from_the_example(self):
        shown = [line for block in blocks("jsonl") for line in block.splitlines()]
        self.assertTrue(shown)
        for line in shown:
            self.assertIn(line, (EXAMPLE / "logs/good.jsonl").read_text().splitlines())

    def test_the_logging_code_it_shows_writes_a_log_the_checker_reads(self):
        code = "".join(blocks("python"))
        self.assertIn("def log_step", code)
        script = code + (
            "\nimport sys\n"
            "log_step(sys.argv[1], 'plan', True, 2, ['PLAN.md'], 'build')\n"
            "log_step(sys.argv[1], 'build', False, 1, [], 'stopped')\n")
        with tempfile.TemporaryDirectory() as folder:
            log = str(Path(folder) / "run.jsonl")
            subprocess.run([sys.executable, "-c", script, log], check=True)
            result = subprocess.run(
                [sys.executable, str(KIT / CHECKER), "check", str(EXAMPLE / "graph.json"), log],
                stdout=subprocess.PIPE, stderr=subprocess.STDOUT, universal_newlines=True)
        self.assertEqual(result.returncode, 0, result.stdout)


class ExampleRuns(unittest.TestCase):
    EXPECTED = {
        "good": [],
        "reviewer-did-nothing": ["no-work", "postcondition"],
        "review-skipped": ["illegal-route", "missing-step"],
        "builder-wrote-the-review": ["postcondition", "wrong-writer"],
        "failure-ignored": ["failed-step"],
        "loop-too-long": ["limit", "limit"],
        "stopped-early": ["incomplete"],
        "rework": ["illegal-route", "missing-step"],
    }

    def check(self, name, *options):
        return run(" ".join(["python3", CHECKER, "check", str(EXAMPLE / "graph.json"),
                             str(EXAMPLE / "logs" / (name + ".jsonl")), *options]))

    def test_each_run_breaks_the_rules_it_is_meant_to(self):
        for name, rules in self.EXPECTED.items():
            with self.subTest(run=name):
                result = self.check(name)
                self.assertEqual([line.split(":")[0] for line in result.stdout.splitlines()[:-1]],
                                 rules, result.stdout)
                self.assertEqual(result.returncode, 1 if rules else 0)

    def test_no_run_is_left_out_of_this_test(self):
        self.assertEqual({p.stem for p in (EXAMPLE / "logs").glob("*")}, set(self.EXPECTED))

    def test_rework_passes_when_named(self):
        self.assertEqual(self.check("rework", "--from", "build").returncode, 0)


if __name__ == "__main__":
    unittest.main()
