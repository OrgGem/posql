"""Mutation tests of graph, SQL and linked-read acceptance. No live connections."""
from copy import deepcopy
import json
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent / "clients/orm"))
import g98


def matrix():
    commands = g98.command_map()
    cases = g98.inventory()
    data = {m: [] for m in g98.MODES}
    for mode, items in data.items():
        for key, case in cases.items():
            record = dict(id=key, metadata=g98.schema(key[:3]), rows=deepcopy(case["rows"]))
            if mode == "linq":
                record.update(command=commands[key], tracked=[0,0,0])
            else:
                record.update(flat=list(g98.LAB["flatten"](case)), command=dict(
                    sql=g98.independent_sql(mode, key), binds=g98.expected_binds(case, mode)))
            items.append(record)
    return data


class GraphAcceptance(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.data = matrix()

    def reject(self, mutate):
        bad = deepcopy(self.data)
        mutate(bad)
        with self.assertRaises((RuntimeError, ValueError)):
            g98.verify_reads(bad, 6)

    def test_accepted(self):
        g98.verify_reads(self.data, 6)
        for mode in g98.DRIVERS:
            for record in self.data[mode]:
                self.assertTrue(g98.same(record["rows"], g98.assemble(record["id"][:3], record["flat"])))

    def test_missing_duplicate_extra_and_fake_failure(self):
        self.reject(lambda m: m["linq"].pop())
        self.reject(lambda m: m["dapper"].append(m["dapper"][-1]))
        self.reject(lambda m: m["tedious"][1].update(m["tedious"][0]))
        self.reject(lambda m: m["linq"][4].update(error=50001))

    def test_lost_id_wrong_nullable_bit_coercion_and_bind_order(self):
        self.reject(lambda m: m["tedious"][20]["metadata"].pop(3))
        self.reject(lambda m: m["linq"][0]["metadata"][1].__setitem__(2, True))
        self.reject(lambda m: m["dapper"][23]["flat"][1].__setitem__(-1, 1))
        self.reject(lambda m: m["linq"][17]["command"]["binds"].reverse())

    def test_graph_not_only_flattened_rows(self):
        def split(m):
            graph = m["dapper"][5]["rows"]
            graph.append([1, None, [graph[0][2].pop()]])
            self.assertEqual(list(g98.LAB["flatten"](m["dapper"][5])), m["dapper"][5]["flat"])

        self.reject(split)
        self.reject(lambda m: m["linq"][21]["rows"][0][3].__setitem__(2, [None, None]))
        self.reject(lambda m: m["linq"][5]["rows"][0][2].pop())
        self.reject(lambda m: m["tedious"][13]["flat"].reverse())
        self.reject(lambda m: m["linq"][3].update(tracked=[4,6,0]))

    def test_tracking_entities(self):
        tracked = deepcopy(self.data["linq"][:24])
        for item in tracked:
            item["tracked"] = g98.entities(item["id"][:3], item["rows"])
        self.assertEqual([4,6,2], tracked[-1]["tracked"])
        self.assertEqual([6,0,0], tracked[19]["tracked"])
        g98.verify_reads({"linq": tracked}, 6, tracking=True)
        tracked[-1]["tracked"][0] += 1
        with self.assertRaises(RuntimeError):
            g98.verify_reads({"linq": tracked}, 6, tracking=True)

    def test_workflow_input_comes_from_response(self):
        flows = json.loads((g98.SPEC / "flows.json").read_text())
        observed = {}
        for mode, records in self.data.items():
            index = {r["id"]: r for r in records}
            observed[mode] = {f["id"]: [deepcopy(index[k]) for k in f["steps"]] for f in flows}
        g98.verify_flows(observed, self.data)
        observed["dapper"]["F05"][2]["command"]["binds"][0]["value"] = 101
        with self.assertRaises(RuntimeError):
            g98.verify_flows(observed, self.data)

    def test_failed_flow_does_not_skip_independent_flow(self):
        def execute(mode, flow, partial):
            if flow["id"] == "F05":
                raise RuntimeError("blocked")
            return [dict(id=k) for k in flow["steps"]]
        observed, failed = g98.workflows(execute)
        self.assertEqual(len(failed), 3)
        for runs in observed.values():
            self.assertEqual([r["status"] for r in runs["F05"]], ["failed"]+["blocked"]*3)
            self.assertEqual(runs["F06"][-1]["id"], "R56.02")

    def test_sql_null_order_ties_and_equal_value_slots(self):
        sql = {mode: [dict(id=c["id"], rows=c["rows"], metadata=g98.schema(c["id"][:6]),
                           command=dict(sql=c["sql"], binds=g98.int_binds(c["params"])))
                      for c in g98.sql_cases()] for mode in g98.DRIVERS}
        g98.verify_sql(sql, 6)
        for bad in (-1, -2, 6):
            trial = deepcopy(sql)
            item = trial["tedious"][bad]
            if bad == 6:
                item["command"]["binds"].pop()
            else:
                item["rows"][0][-1] = 0
            with self.assertRaises(RuntimeError):
                g98.verify_sql(trial, 6)

    def test_reject_mixed_revisions_and_unrun_steps(self):
        import verify_d98
        report = dict(revision="a"*40, dirty=False, format=8, stage=6,
                      sessions_after=0, image=None, postgres="17.12",
                      started="2026-12-31T00:00:00Z", finished="2026-12-31T00:00:02Z",
                      failed=[["linq","F05","blocked"]])
        with self.assertRaisesRegex(RuntimeError, "source"):
            verify_d98.verify(report, "b"*40, 6, 8)
        with self.assertRaisesRegex(RuntimeError, "incomplete"):
            verify_d98.verify(report, report["revision"], 6, 8)
