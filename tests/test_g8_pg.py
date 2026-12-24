"""Synthetic PLAN-08 controls. Real measurements only come from g7_pg.py."""
import json
from pathlib import Path
import tempfile
import unittest

import g6_pg
import g7_pg as pg


def node(operation, *children, rows=256, loops=1):
    return {"Node Type": operation, "Actual Rows": rows, "Actual Loops": loops,
            "Shared Hit Blocks": 20, "Shared Read Blocks": 3, "Plans": list(children),
            "Filter": "private", "Relation Name": "private"}


class Plans(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.folder = Path(temp.name)
        for label, (size, _) in pg.MILLION_PAGES.items():
            self.write(label, node("Limit", node("Index Scan"), rows=size))

    def write(self, label, plan):
        (self.folder / (label + ".json")).write_text(json.dumps([{"Plan": plan}]))

    def records(self, side):
        result = []
        for label, (size, after) in pg.MILLION_PAGES.items():
            counters = "1 0 2 0" if size == 256 else "3 0 4 0"
            result.append(f"G8PLAN {label} {pg.SQL_SHA256[side][after]} "
                          f"{pg.MILLION_SHA256[label]} {counters}")
        return "\n".join(result)

    def test_all_branches_and_only_candidate_must_avoid_sort(self):
        after = self.records("after")
        self.assertTrue(pg.million_pages(self.folder, after, "after")["passed"])
        # One node per Sort, even when worker loops are repeated or zero.
        root = node("Limit", node("Nested Loop",
                    node("Index Scan"), node("Gather Merge",
                    node("Incremental Sort", node("Sort", loops=0), loops=4))))
        self.write("middle256", root)
        self.write("256-first", root)
        for side in ["before", "after"]:
            report = pg.million_pages(self.folder, self.records(side), side)
            self.assertEqual(report["passed"], side == "before")
            self.assertFalse(report["no_sort"])
            self.assertEqual([p["sort_nodes"] for p in report["explain"]], [0, 0, 2, 0])
            self.assertNotIn("private", json.dumps(report))
        small = g6_pg.summarize(self.folder, 256, "first")
        self.assertEqual(small["sort_nodes"], 2)
        self.assertEqual(small["hits"], 20)
        self.assertEqual(small["reads"], 3)
        self.assertEqual(small["nodes"], ["Limit", "Nested Loop", "Index Scan"])

    def test_missing_duplicate_or_mismatched_statement(self):
        rows = self.records("after")
        for bad in [rows.split("\n", 1)[1], rows.replace("first256", "first1000"),
                    self.records("before"), rows.replace(pg.MILLION_SHA256["middle256"], "bad"),
                    rows.replace("3 0 4 0", "1 0 2 0"), rows.replace("1 0 2 0", "1 0 3 0")]:
            with self.assertRaises(RuntimeError):
                pg.million_pages(self.folder, bad, "after")

    def test_missing_plan_or_counter_and_wrong_rows(self):
        (self.folder / "first256.json").unlink()
        output = self.records("after")
        with self.assertRaises(FileNotFoundError):
            pg.million_pages(self.folder, output, "after")
        bad = node("Index Scan")
        del bad["Shared Hit Blocks"]
        for plan in [node("Limit", bad), node("Limit"), node("Limit", node("Sort"), rows=0),
                     node("Limit", node("Index Scan"), loops=2),
                     node("Limit", node("Index Scan", loops=-1))]:
            self.write("first256", plan)
            with self.assertRaises((RuntimeError, KeyError)):
                pg.million_pages(self.folder, output, "after")


if __name__ == "__main__":
    unittest.main()
