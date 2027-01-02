"""Regression tests for the list/flow/evidence checkers, independent of PostgreSQL."""
from copy import deepcopy
import json
from pathlib import Path
import sys
import unittest

sys.path.insert(0,str(Path(__file__).resolve().parent/"clients/orm"))
import compose910
import g910


def sample():
    cases = g910.inventory()
    return {mode: [dict(id=key, command=cmd, metadata=g910.schema(key[:3]), rows=deepcopy(cases[key]["rows"]))
                   for key, cmd in g910.commands(mode).items()] for mode in g910.MODES}


class ListChecks(unittest.TestCase):
    def test_coverage_and_payload(self):
        matrix = sample()
        g910.verify_reads(matrix,6)
        for change in ("row","null","alias","payload","bind","missing","reorder","provider"):
            with self.subTest(change=change):
                data = deepcopy(matrix)
                reads = data["linq"]
                if change=="row":
                    reads[29]["rows"].pop()
                elif change=="null":
                    reads[3]["rows"][0][1] = 0
                elif change=="alias":
                    reads[0]["metadata"][1][0] = "Id"
                elif change=="payload":
                    reads[12]["command"]["binds"][0]["value"] = "[null]"
                elif change=="bind":
                    reads[10]["command"]["binds"].pop()
                elif change=="missing":
                    reads[7] = reads[6]
                elif change=="reorder":
                    reads[2]["rows"].reverse()
                else:
                    reads[20]["error"] = "InvalidCastException"
                with self.assertRaises(RuntimeError):
                    g910.verify_reads(data,6)

    def test_flow_value_and_order(self):
        matrix = sample()
        specs = json.loads((g910.SPEC/"flows.json").read_text())
        flows = {}
        for mode, reads in matrix.items():
            table = {r["id"]: r for r in reads}
            flows[mode] = {f["id"]:[deepcopy(table[k]) for k in f["steps"]] for f in specs}
        g910.verify_flows(flows,matrix)
        for mode in g910.MODES:
            wrong = deepcopy(flows)
            wrong[mode]["F09"][2]["command"]["binds"][0]["value"]="[102,103,103,106]"
            with self.assertRaises(RuntimeError):
                g910.verify_flows(wrong,matrix)
        # Even if both reports agree, the next request must use the actual prior results.
        matrix["linq"][17]["rows"][0][1] = 2
        flows["linq"]["F10"][0]["rows"][0][1] = 2
        with self.assertRaises(RuntimeError):
            g910.verify_flows(flows,matrix)

    def test_tsql_three_valued_logic(self):
        cmds = g910.controls()
        rows = {r["id"]:r["rows"] for r in json.loads((g910.SPEC/"tsql.json").read_text())}
        sql = {mode:[dict(id=k,command=v,metadata=g910.schema(k),rows=deepcopy(rows[k]))
                     for k,v in cmds.items()] for mode in g910.DRIVERS}
        g910.verify_sql(sql,6)
        sql["tedious"][4]["rows"] = sql["tedious"][7]["rows"]
        with self.assertRaises(RuntimeError):
            g910.verify_sql(sql,6)

    def test_remap_recovery(self):
        checks = list(compose910.records())
        self.assertGreater(len(checks),42)
        for i,(_,want) in enumerate(checks):
            if "error" in want:
                self.assertEqual(want["error"],50001)
                self.assertEqual(checks[i+1][1]["id"],want["id"]+"-recover")
                self.assertEqual(checks[i+1][1]["rows"],[[101]])
