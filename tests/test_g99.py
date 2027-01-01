"""Mutation tests for the G9.9 application and workflow checks."""
from copy import deepcopy
import json
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent/"clients/orm"))
import g99
import verify_d99


def sample():
    commands = g99.command_map()
    cases = g99.inventory()
    data = {mode: [] for mode in g99.MODES}
    for mode, items in data.items():
        for key, case in cases.items():
            cmd = commands[key] if mode == "linq" else dict(
                sql=g99.independent_sql(mode,key), binds=g99.expected_binds(case,mode))
            items.append(dict(id=key, command=cmd, metadata=g99.schema(key[:3]), rows=deepcopy(case["rows"])))
    return data


class ScalarChecks(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.matrix = sample()

    def test_type_order_and_nullability(self):
        g99.verify_reads(self.matrix,6)
        for position, index, wrong in [(0,2,True),(26,3,23),(26,4,2),(35,2,False)]:
            data = deepcopy(self.matrix)
            data["dapper"][position]["metadata"][-2 if position == 35 else -1][index] = wrong
            with self.assertRaises(RuntimeError):
                g99.verify_reads(data,6)

    def test_typed_cells_and_original_binds(self):
        for change in (
            lambda items: items[26]["rows"][3].__setitem__(2,"0.30"),
            lambda items: items[26]["command"]["binds"][0].update(value=105),
            lambda items: items[35]["rows"][3].__setitem__(1,103),
            lambda items: items[3]["rows"].reverse(),
            lambda items: items.__setitem__(2,items[1]),
        ):
            data = deepcopy(self.matrix)
            change(data["tedious"])
            with self.assertRaises(RuntimeError):
                g99.verify_reads(data,6)

    def test_measure_delta_by_id(self):
        data = deepcopy(self.matrix)
        for items in data.values():
            for item in items[4:]:
                del item["rows"], item["metadata"]
                item["error"] = 50001
        g99.verify_reads(data,0)
        result = verify_d99.summarize(dict(matrix=self.matrix),dict(matrix=data))
        self.assertEqual(sum(len(g["opened"]) for g in result.values()),108)
        data["linq"][10]["command"]["binds"][0]["value"] = -1
        with self.assertRaises(RuntimeError):
            verify_d99.summarize(dict(matrix=self.matrix),dict(matrix=data))

    def test_flow_data_dependency(self):
        specs = json.loads((g99.SPEC/"flows.json").read_text())
        flows = {mode:{flow["id"]:[next(item for item in items if item["id"] == key)
                                   for key in flow["steps"]] for flow in specs}
                 for mode,items in deepcopy(self.matrix).items()}
        g99.verify_flows(flows,self.matrix)
        flows["linq"]["F08"][1]["rows"][1][0] += 1
        with self.assertRaises(RuntimeError):
            g99.verify_flows(flows,self.matrix)
        for value in (None, True, "103"):
            with self.assertRaises(RuntimeError):
                g99.pointer([[value]],"/0/0")

    def test_sql_batch_and_rpc_cannot_substitute(self):
        sql = {mode:[dict(id=c["id"], rows=c["rows"], metadata=g99.schema(c["id"][:6]),
                          command=dict(sql=c["sql"],binds=g99.int_binds(c["params"])))
                     for c in g99.sql_cases()] for mode in g99.DRIVERS}
        g99.verify_sql(sql,6)
        sql["dapper"][-1]["command"] = sql["dapper"][7]["command"]
        with self.assertRaises(RuntimeError):
            g99.verify_sql(sql,6)
