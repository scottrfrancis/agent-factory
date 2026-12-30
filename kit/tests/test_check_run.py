"""Tests for check_run.py, run through its command line.

    python3 -m unittest discover -s kit/tests
"""

import copy
import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).parents[1] / "skills/graph-review/scripts/check_run.py"

GRAPH = {
    "name": "plan-build-review",
    "start": "plan",
    "steps": {
        "plan": {"next": ["build"], "required": True, "max_visits": 1,
                 "min_model_calls": 1, "writes": ["PLAN.md"]},
        "build": {"next": ["review"], "required": True, "max_visits": 2,
                  "min_model_calls": 1},
        "review": {"next": ["build", "accept"], "required": True, "max_visits": 2,
                   "min_model_calls": 1, "writes": ["REVIEW.md"],
                   "on_failure": ["alert"]},
        "alert": {"next": ["stopped"], "required": False, "max_visits": 1,
                  "min_model_calls": 0},
    },
    "ends": {"accept": {"accepted": True}, "stopped": {"accepted": False}},
}


def entry(step, next_step, files=(), calls=3, status="finished"):
    return {"step": step, "status": status, "model_calls": calls,
            "files_written": list(files), "next": next_step}


def good_log():
    return [entry("plan", "build", ["PLAN.md"]),
            entry("build", "review", ["main.py"]),
            entry("review", "accept", ["REVIEW.md"])]


class Case(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.dir = Path(folder.name)
        self.graph = copy.deepcopy(GRAPH)

    def write(self, name, content):
        path = self.dir / name
        path.write_text(content, encoding="utf-8")
        return str(path)

    def write_log(self, entries, name="run.jsonl"):
        return self.write(name, "".join(json.dumps(e) + "\n" for e in entries))

    def cli(self, *args):
        return subprocess.run([sys.executable, str(SCRIPT), *args],
                              stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                              universal_newlines=True)

    def check(self, entries, *options):
        return self.cli("check", self.write("graph.json", json.dumps(self.graph)),
                        self.write_log(entries), *options)

    def rules(self, result):
        return [line.split(":")[0] for line in result.stdout.splitlines()
                if not line.startswith(("ok", "FAILED"))]

    def assert_violates(self, entries, *expected):
        result = self.check(entries)
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertEqual(self.rules(result), list(expected), result.stdout)
        return result

    def assert_passes(self, entries):
        result = self.check(entries)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def assert_unusable(self, result, *words):
        self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
        self.assertNotIn("Traceback", result.stderr)
        for word in words:
            self.assertIn(word, result.stderr)


class LegalRuns(Case):
    def test_straight_run_passes(self):
        self.assert_passes(good_log())

    def test_one_rework_loop_passes(self):
        self.assert_passes(good_log()[:2] + [
            entry("review", "build", ["REVIEW.md"]),
            entry("build", "review", ["main.py"]),
            entry("review", "accept", ["REVIEW.md"])])

    def test_failed_step_may_take_its_failure_route(self):
        self.assert_passes(good_log()[:2] + [
            entry("review", "alert", calls=0, status="failed"),
            entry("alert", "stopped", calls=0)])

    def test_failed_step_may_stop_at_an_end_that_accepts_nothing(self):
        self.assert_passes([entry("plan", "stopped", calls=0, status="failed")])


class IllegalRoutes(Case):
    def test_undeclared_route(self):
        self.assert_violates(good_log()[:1] + [entry("build", "accept")],
                             "illegal-route", "missing-step")

    def test_wrong_first_step(self):
        self.assert_violates(good_log()[1:], "illegal-route", "missing-step")

    def test_step_that_ran_is_not_the_one_the_log_routed_to(self):
        log = good_log()
        del log[1]
        self.assert_violates(log, "illegal-route", "missing-step")

    def test_step_not_in_the_graph(self):
        log = good_log()
        log[1]["next"] = "deploy"
        log.insert(2, entry("deploy", "review"))
        self.assert_violates(log, "illegal-route", "illegal-route")

    def test_step_after_an_end(self):
        self.assert_violates(good_log() + [entry("alert", "stopped", calls=0)],
                             "illegal-route")

    def test_failure_route_is_closed_to_a_step_that_finished(self):
        log = good_log()[:2] + [entry("review", "alert", ["REVIEW.md"]),
                                entry("alert", "stopped", calls=0)]
        self.assert_violates(log, "illegal-route")


class MissingSteps(Case):
    def test_accepted_run_without_a_required_step(self):
        self.graph["steps"]["build"]["next"].append("accept")
        result = self.assert_violates(
            good_log()[:1] + [entry("build", "accept")], "missing-step")
        self.assertIn("review", result.stdout)

    def test_optional_step_may_be_absent(self):
        self.graph["steps"]["build"]["next"].append("accept")
        self.graph["steps"]["review"]["required"] = False
        self.assert_passes(good_log()[:1] + [entry("build", "accept")])


class Restarts(Case):
    def setUp(self):
        super().setUp()
        self.graph["restarts"] = {"build": {"assumes": ["plan"]}}

    def test_declared_restart_passes_when_the_caller_names_it(self):
        result = self.check(good_log()[1:], "--from", "build")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_same_log_fails_when_the_caller_does_not_name_it(self):
        self.assert_violates(good_log()[1:], "illegal-route", "missing-step")

    def test_restart_excuses_only_the_steps_it_assumes(self):
        self.graph["steps"]["build"]["next"].append("accept")
        result = self.check([entry("build", "accept")], "--from", "build")
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertEqual(self.rules(result), ["missing-step"])
        self.assertIn("review", result.stdout)

    def test_named_restart_must_be_where_the_run_began(self):
        result = self.check(good_log(), "--from", "build")
        self.assertEqual(self.rules(result), ["illegal-route"], result.stderr)

    def test_undeclared_restart_is_refused(self):
        self.assert_unusable(self.check(good_log()[2:], "--from", "review"), "review")

    def test_restart_declaration_is_checked(self):
        for words, restarts in ((["restarts"], ["build"]),
                                (["biuld"], {"biuld": {"assumes": []}}),
                                (["paln"], {"build": {"assumes": ["paln"]}}),
                                (["assumes"], {"build": {}}),
                                (["assumes"], {"build": {"assumes": "plan"}})):
            with self.subTest(words=words):
                self.graph["restarts"] = restarts
                self.assert_unusable(self.check(good_log()), *words)


class WorkAndEvidence(Case):
    def test_finished_step_that_made_no_model_calls(self):
        log = good_log()
        log[2]["model_calls"] = 0
        result = self.assert_violates(log, "no-work")
        self.assertIn("review", result.stdout)

    def test_failed_step_routed_onward_as_if_it_had_finished(self):
        log = good_log()
        log[2]["status"] = "failed"
        self.assert_violates(log, "failed-step")

    def test_expected_file_was_not_written(self):
        log = good_log()
        log[2]["files_written"] = []
        result = self.assert_violates(log, "postcondition")
        self.assertIn("REVIEW.md", result.stdout)

    def test_file_from_the_first_visit_does_not_cover_the_second(self):
        self.assert_violates(good_log()[:2] + [
            entry("review", "build", ["REVIEW.md"]),
            entry("build", "review"),
            entry("review", "accept")], "postcondition")

    def test_another_step_wrote_the_reviewers_file(self):
        log = good_log()
        log[1]["files_written"].append("REVIEW.md")
        result = self.assert_violates(log, "wrong-writer")
        self.assertIn("build", result.stdout)

    def test_wrong_writer_is_reported_even_when_that_step_failed(self):
        self.assert_violates(good_log()[:1] + [
            entry("build", "stopped", ["REVIEW.md"], status="failed")], "wrong-writer")


class Limits(Case):
    def test_one_visit_too_many(self):
        loop = [entry("review", "build", ["REVIEW.md"]), entry("build", "review")]
        log = good_log()[:2] + loop + loop + [entry("review", "accept", ["REVIEW.md"])]
        self.assert_violates(log, "limit", "limit")


class IncompleteRuns(Case):
    def test_log_stops_before_an_end(self):
        self.assert_violates(good_log()[:2], "incomplete")

    def test_last_step_has_no_next(self):
        self.assert_violates(good_log()[:1] + [entry("build", None, status="failed")],
                             "incomplete")

    def test_empty_log(self):
        self.assert_violates([], "incomplete")


class UnusableInput(Case):
    def test_log_that_is_not_json_names_the_line(self):
        graph = self.write("graph.json", json.dumps(self.graph))
        log = self.write("run.jsonl", json.dumps(good_log()[0]) + "\nnot json\n")
        self.assert_unusable(self.cli("check", graph, log), "line 2")

    def test_missing_file(self):
        graph = self.write("graph.json", json.dumps(self.graph))
        self.assert_unusable(self.cli("check", graph, str(self.dir / "gone")), "gone")

    def test_log_entry_must_carry_every_field(self):
        for field in ("step", "status", "model_calls", "files_written", "next"):
            with self.subTest(field=field):
                log = good_log()
                del log[1][field]
                self.assert_unusable(self.check(log), "line 2", field)

    def test_log_values_of_the_wrong_type(self):
        for field, value in (("step", 1), ("status", "done"), ("model_calls", "3"),
                             ("model_calls", True), ("model_calls", -1),
                             ("files_written", "REVIEW.md"), ("next", 7)):
            with self.subTest(field=field, value=value):
                log = good_log()
                log[1][field] = value
                self.assert_unusable(self.check(log), "line 2", field)

    def test_graph_step_must_state_every_rule(self):
        for field in ("next", "required", "max_visits", "min_model_calls"):
            with self.subTest(field=field):
                self.graph = copy.deepcopy(GRAPH)
                del self.graph["steps"]["review"][field]
                self.assert_unusable(self.check(good_log()), "review", field)

    def test_misspelled_rule_is_rejected(self):
        self.graph["steps"]["review"]["write"] = ["REVIEW.md"]
        self.assert_unusable(self.check(good_log()), "review", "write")

    def test_graph_values_of_the_wrong_type(self):
        for words, change in (
                (["the graph"], lambda g: g.update(steps=[])),
                (["the graph"], lambda g: g.update(ends=[])),
                (["step 'plan'"], lambda g: g["steps"].update(plan="first")),
                (["accept", "accepted"], lambda g: g["ends"]["accept"].update(accepted="yes")),
                (["review", "required"], lambda g: g["steps"]["review"].update(required="yes")),
                (["review", "max_visits"], lambda g: g["steps"]["review"].update(max_visits="2")),
                (["review", "min_model_calls"],
                 lambda g: g["steps"]["review"].update(min_model_calls=True)),
                (["review", "writes"], lambda g: g["steps"]["review"].update(writes="REVIEW.md")),
                (["review", "next"], lambda g: g["steps"]["review"].update(next="accept"))):
            with self.subTest(words=words):
                self.graph = copy.deepcopy(GRAPH)
                change(self.graph)
                self.assert_unusable(self.check(good_log()), *words)

    def test_graph_that_is_not_json(self):
        self.assert_unusable(self.cli("check", self.write("graph.json", "{"),
                                      self.write_log(good_log())), "graph.json", "not JSON")

    def test_graph_that_is_not_an_object(self):
        self.assert_unusable(self.cli("check", self.write("graph.json", "[]"),
                                      self.write_log(good_log())), "must be an object")

    def test_log_line_that_is_not_an_object(self):
        graph = self.write("graph.json", json.dumps(self.graph))
        self.assert_unusable(self.cli("check", graph, self.write("run.jsonl", "[]\n")),
                             "line 1", "object")

    def test_repeated_key_in_the_log_names_the_line(self):
        graph = self.write("graph.json", json.dumps(self.graph))
        line = json.dumps(good_log()[0]).replace(
            '"status": "finished"', '"status": "failed", "status": "finished"')
        self.assert_unusable(self.cli("check", graph, self.write("run.jsonl", line + "\n")),
                             "line 1", "status")

    def test_repeated_key_is_rejected(self):
        text = json.dumps(self.graph).replace(
            '"start": "plan"', '"start": "plan", "start": "build"')
        self.assert_unusable(self.cli("check", self.write("graph.json", text),
                                      self.write_log(good_log())), "start")

    def test_graph_that_names_an_unknown_step(self):
        for name, change in (
                ("paln", lambda g: g.update(start="paln")),
                ("revew", lambda g: g["steps"]["build"]["next"].append("revew")),
                ("alrt", lambda g: g["steps"]["review"]["on_failure"].append("alrt"))):
            with self.subTest(name=name):
                self.graph = copy.deepcopy(GRAPH)
                change(self.graph)
                self.assert_unusable(self.check(good_log()), name)

    def test_graph_needs_an_end_that_accepts(self):
        self.graph["ends"]["accept"]["accepted"] = False
        self.assert_unusable(self.check(good_log()), "accepted")

    def test_step_and_end_may_not_share_a_name(self):
        self.graph["ends"]["build"] = {"accepted": False}
        self.assert_unusable(self.check(good_log()), "build")

    def test_two_steps_may_not_declare_the_same_file(self):
        self.graph["steps"]["build"]["writes"] = ["REVIEW.md"]
        self.assert_unusable(self.check(good_log()), "REVIEW.md")


class UnusedReport(Case):
    def unused(self, *logs):
        paths = [self.write_log(log, "run%d.jsonl" % i) for i, log in enumerate(logs)]
        return self.cli("unused", self.write("graph.json", json.dumps(self.graph)), *paths)

    def test_lists_steps_and_routes_that_never_fired(self):
        result = self.unused(good_log(), good_log())
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stdout.splitlines(), [
            "2 runs read",
            "step never ran: alert",
            "route never taken: review -> build",
            "failure route never taken: review -> alert",
            "route never taken: alert -> stopped"])

    def test_a_route_taken_in_any_run_counts_as_used(self):
        rework = good_log()[:2] + [entry("review", "build", ["REVIEW.md"]),
                                   entry("build", "review"),
                                   entry("review", "accept", ["REVIEW.md"])]
        self.assertNotIn("review -> build", self.unused(good_log(), rework).stdout)


if __name__ == "__main__":
    unittest.main()
