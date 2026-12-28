"""Mutation tests for the functional G9.7 gates, without a database or TDS client."""
from copy import deepcopy
import json
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent / "clients/orm"))
import g97


def matrix():
    cases = g97.inventory()
    commands = g97.command_map()
    return {mode: [
        dict(id=key, rows=deepcopy(case["rows"]), verifiedRows=len(case["rows"]), metadata=g97.schema(key[:3]),
             command=commands[key] if mode == "linq" else dict(
                 binds=g97.expected_binds(case, mode), sql=g97.independent_sql(mode, key)))
        for key, case in cases.items()
    ] for mode in g97.MODES}


class Workflows(unittest.TestCase):
    def setUp(self):
        self.data = matrix()
        flows = json.loads((g97.SPEC / "flows.json").read_text())["flows"]
        self.observed = {}
        for mode, items in self.data.items():
            lookup = {r["id"]: r for r in items}
            self.observed[mode] = {flow["id"]: [deepcopy(lookup[key]) for key in flow["steps"]]
                                   for flow in flows}

    def test_complete(self):
        g97.verify_reads(self.data, 6)
        g97.verify_flows(self.observed, self.data)

    def test_omitted_duplicate_and_reordered_requests_fail(self):
        for keys in ([0, 1, 2], [0, 1, 1, 3], [1, 0, 2, 3]):
            view = deepcopy(self.observed)
            view["dapper"]["F01"] = [view["dapper"]["F01"][i] for i in keys]
            with self.assertRaises(RuntimeError):
                g97.verify_flows(view, self.data)

    def test_inconsistent_link_even_if_matrix_changed(self):
        self.observed["tedious"]["F01"][0]["rows"][0][0] = 123
        self.data["tedious"][4]["rows"][0][0] = 123
        with self.assertRaisesRegex(RuntimeError, "bad link"):
            g97.verify_flows(self.observed, self.data)

    def test_independent_sql_drift(self):
        self.data["tedious"][2]["command"]["sql"] = "SELECT 1"
        with self.assertRaisesRegex(RuntimeError, "wrong SQL"):
            g97.verify_reads(self.data, 6)

    def test_failure_stops_one_session_and_records_blocked_steps(self):
        def execute(mode, flow, partial):
            steps = self.observed[mode][flow["id"]]
            if mode == "dapper" and flow["id"] == "F02":
                partial[steps[0]["id"]] = steps[0]
                raise RuntimeError("rejected")
            return steps

        runs, failures = g97.workflows(execute)
        self.assertEqual(failures, [["dapper", "F02", "RuntimeError"]])
        observed = runs["dapper"]["F02"]
        self.assertEqual([s.get("status") for s in observed], [None, "failed", "blocked", "blocked"])
        self.assertEqual(runs["dapper"]["F03"], self.observed["dapper"]["F03"])
        self.assertEqual(runs["tedious"], self.observed["tedious"])
        with self.assertRaises(RuntimeError):
            g97.verify_flows(runs, self.data)

    def test_scalar_types_and_wire_metadata(self):
        self.data["linq"][12]["rows"][0][0] = 1  # int is distinct from true
        with self.assertRaises(RuntimeError):
            g97.verify_reads(self.data, 6)
        self.data["linq"][12]["rows"][0][0] = True
        self.data["linq"][16]["metadata"][0][2] = False
        with self.assertRaises(RuntimeError):
            g97.verify_reads(self.data, 6)

    def test_missing_bind_and_misplaced_rejection(self):
        self.data["dapper"][3]["command"]["binds"].pop()
        with self.assertRaises(RuntimeError):
            g97.verify_reads(self.data, 6)
        self.data = matrix()
        item = self.data["tedious"][2]
        self.data["tedious"][2] = dict(id=item["id"], command=item["command"], error=50001)
        with self.assertRaises(RuntimeError):
            g97.verify_reads(self.data, 6)
