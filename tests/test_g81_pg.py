"""Independent controls for G8.1 PostgreSQL evidence."""
import json
from pathlib import Path
import tempfile
import unittest

import g7_pg
import g81_pg as pg


class Direct(unittest.TestCase):
    def setUp(self):
        self.binary = {"pg_load": "a"*64, "sales_load": "b"*64}
        self.revision = "c"*40
        self.samples = {k: dict(binary=b, bytes=n, sha256=h, bind_types=["int4"]*a)
                        for k, (b, a, n, h) in pg.DIRECT.items()}
        self.report = dict(revision=self.revision, sha256=self.binary, samples=self.samples)

    def test_bind_order_and_exact_byte_hash(self):
        output = b"K1\0count\0J1\0$1::integer\0J2\0$2::integer\n$1::integer\0"
        before = pg.direct_samples("sales_load", output)["J2"]
        after = pg.direct_samples("sales_load", output.replace(b"\n", b" "))["J2"]
        self.assertEqual(before["bind_types"], ["int4", "int4"])
        self.assertEqual(before["bytes"], after["bytes"])
        self.assertNotEqual(before["sha256"], after["sha256"])
        for bad in [output[:-1], output[9:], output.replace(b"J2", b"J1"),
                    output.replace(b"$1", b"$2")]:
            with self.assertRaises(RuntimeError):
                pg.direct_samples("sales_load", bad)

    def test_missing_sql_and_wrong_digest(self):
        self.assertTrue(pg.verify_direct(self.report, self.revision, self.binary))
        for bad in [dict(sha256=self.binary | {"pg_load": "f"*64}),
                    dict(revision="e"*40), dict(samples={})]:
            with self.assertRaises(RuntimeError):
                pg.verify_direct(self.report | bad, self.revision, self.binary)
        self.samples["K1"]["sha256"] = "e"*64
        with self.assertRaises(RuntimeError):
            pg.verify_direct(self.report, self.revision, self.binary)


class Limits(unittest.TestCase):
    def test_stored_plans_are_checked_below_the_root(self):
        # The unmodified G8 control is a useful known pair of real trees.
        path = pg.ROOT / "docs/evidence/g8/b5d0933/lab-20261224/plans"
        before = json.loads((path / "million-before.json").read_text())
        after = json.loads((path / "million-after.json").read_text())
        self.assertTrue(g7_pg.verify_million(before, after, pg.G8))
        with self.assertRaises(RuntimeError):
            g7_pg.verify_million(before, after, "a"*40)
        right = after["explain"][0]["plan"]["children"][0]["children"][1]
        right["operation"] = "Incremental Sort"
        with self.assertRaises(RuntimeError):
            g7_pg.verify_million(before, after, pg.G8)
        after["explain"][0]["sort_nodes"] = 1
        after["no_sort"] = False
        with self.assertRaises(RuntimeError):
            g7_pg.verify_million(before, after, pg.G8)

    def test_warmed_statement_counts_exclude_cold_session(self):
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)
            records = []
            for label, (size, after) in g7_pg.MILLION_PAGES.items():
                counters = "5 6 5 7" if size == 256 else "5 8 5 9"
                records.append(f'G81WARM {label} {g7_pg.SQL_SHA256["after"][after]} '
                               f'{g7_pg.MILLION_SHA256[label]} {counters}')
                leaf = {"Node Type": "Sort", "Actual Rows": size, "Actual Loops": 1,
                        "Shared Hit Blocks": 1, "Shared Read Blocks": 0}
                plan = leaf | {"Node Type": "Limit", "Plans": [leaf]}
                (folder / f"warm-{label}.json").write_text(json.dumps([{"Plan": plan}]))
            output = "\n".join(records)
            data = g7_pg.million_pages(folder, output, "after", warm=True)
            self.assertFalse(data["scored"])
            self.assertFalse(data["no_sort"])
            self.assertEqual(data["explain"][0]["generic_plans"], [6, 7])
            with self.assertRaises(RuntimeError):
                g7_pg.million_pages(folder, output.replace("5 6 5 7", "1 0 2 0"),
                                    "after", warm=True)

    def test_filter_cap_and_bind_oracle(self):
        for label, old, new in (("top0", 0, 0), ("top1000", 1000, 1000),
                                ("top1002", 1002, 1001), ("tail1000", 1000, 1000),
                                ("sort_key", 5000000, 1001), ("rpc", 1000, 1000)):
            before = pg.limit_expectation("before", label)
            after = pg.limit_expectation("after", label)
            self.assertEqual((before["expected_rows"], after["expected_rows"]), (old, new))
            self.assertEqual(before["sql_sha256"] == after["sql_sha256"],
                             label in ("top0", "top1000", "rpc"))

    def test_parallel_scan_and_output_are_separate(self):
        def node(op, rows, loops=1, **extra):
            return {"Node Type": op, "Actual Rows": rows, "Actual Loops": loops,
                    "Shared Hit Blocks": 1, "Shared Read Blocks": 2,
                    "Temp Read Blocks": 400, "Temp Written Blocks": 500, **extra}
        scan = node("Seq Scan", 1666667, 3, **{"Rows Removed by Filter": 7})
        gather = node("Gather Merge", 1001, **{"Workers Launched": 2, "Plans": [scan]})
        root = node("Limit", 1001, Plans=[gather])
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)
            (folder / "sort_key.json").write_text(json.dumps([{"Plan": root}]))
            plan = pg.summarize(folder, "sort_key", 1001, scan_costs=True)["plan"]
            self.assertEqual((plan["temp_written"], plan["rows"]), (500, 1001))
            child = plan["children"][0]
            self.assertEqual(child["workers"], 2)
            self.assertEqual(child["children"][0]["estimated_output"], 5000001)
            self.assertEqual(child["children"][0]["estimated_filtered"], 21)
            child["children"][0]["estimated_output"] = 1001
            with self.assertRaises(RuntimeError):
                pg.check_page(dict(plan=plan, sort_nodes=0), 1001, scan_costs=True)
            with self.assertRaises(RuntimeError):
                pg.summarize(folder, "sort_key", 1000, scan_costs=True)

    def test_overflow_does_not_commit_or_leak_an_extra_row(self):
        rows = [f'G81TX {e["profile"]} {e["label"]} {e["rows"]} {e["transaction"]}'
                for e in pg.expected_transactions()]
        output = "\n".join(rows)
        results = pg.transactions(output)
        self.assertEqual(len(results), 22)
        self.assertEqual(sum(tx["transaction"] == "ROLLBACK" for tx in results), 14)
        for bad in [output.replace("ROLLBACK", "COMMIT"), output.replace("1000 ROLLBACK", "1001 ROLLBACK"),
                    "\n".join(rows[:-1]), output + "\n" + rows[0]]:
            with self.assertRaises(RuntimeError):
                pg.transactions(bad)


if __name__ == "__main__":
    unittest.main()
