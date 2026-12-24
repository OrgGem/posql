"""Use synthetic records to verify G7 scheduling and scoring. Never use them as evidence."""
import json
import math
from pathlib import Path
import tempfile
import unittest

import g6_load
import g7_load as g7


def samples(row, n, elapsed):
    for key in g7.kinds(row):
        row[key] = dict(n=n, p50_ms=8, p95_ms=10, p99_ms=20)
    requests, rows = g7.per_walk(row)
    row.update(requests=requests*n, verified_rows=n*rows, business_rows=n*g7.ROWS,
               elapsed_s=elapsed, walks_per_s=n/elapsed, rows_per_s=n*g7.ROWS/elapsed,
               cpu_s=n*g7.ROWS/1000, cpu_s_per_1k_rows=1, p99_diagnostic=n < 1000)


def series(mode):
    records = []
    for step in g7.schedule(mode):
        row = dict(step, peak_sessions=step["clients"], sessions_after=0, locks_after=0,
                   setup_ms=1, cleanup_s=.1, errors=0, rejections=0, rss_kib=1000)
        samples(row, 1000, g7.PROFILES[mode][1])
        if mode == "probe":
            row.update(select_prepares=3000, select_hits=row["requests"]-3000)
        records.append(row)
    return records


class G7Scoring(unittest.TestCase):
    def test_order_windows_and_complete_schedule(self):
        legacy = [(len(list(g6_load.schedule(mode))), sum(g6_load.PROFILES[mode][:2]))
                  for mode in ("calibrate", "reg", "pages")]
        added = [(len(list(g7.schedule(mode))), sum(g7.PROFILES[mode])) for mode in g7.SCORED]
        self.assertEqual(added, [(6, 75), (6, 75), (24, 75)])
        self.assertEqual(sum(n for n, _ in legacy+added), 93)
        self.assertEqual(sum(n*duration for n, duration in legacy+added), 244*60+30)
        for mode in g7.PROFILES:
            with self.subTest(mode=mode):
                rows = series(mode)
                report = g7.evaluate(mode, rows)
                self.assertTrue(report["passed"])
                self.assertEqual(report["scored"], mode in ("compat", "calibrate", "sales"))
                if mode == "sales":
                    self.assertEqual([r["path"] for r in rows[::2]], ["direct", "g7"]*6)
                    self.assertEqual([r["path"] for r in rows[1::2]], ["g7", "direct"]*6)
                    self.assertEqual(len(report["comparisons"]), 12)
                elif mode in ("calibrate", "compat"):
                    self.assertEqual([r["clients"] for r in rows], [10]*6)
                    a, b = ("g6_a", "g6_b") if mode == "calibrate" else ("g6", "g7")
                    self.assertEqual([r["path"] for r in rows], [a, b, b, a, a, b])

    def test_walk_shape_and_requests_include_k1_and_empty_page(self):
        for mode in ("sales", "compat"):
            for row in series(mode):
                size = row["rows"]
                empty = 10 if size == 256 else 3
                extra = int(mode == "sales")
                self.assertEqual(row["requests"], (empty+1+extra)*1000)
                self.assertEqual(row["verified_rows"], (2501+extra)*1000)
                self.assertEqual(row["business_rows"], 2501000)
                self.assertEqual("count" in row, mode == "sales")
                self.assertIn(f"page{empty}", row)
                self.assertNotIn(f"first{empty}", row)

    def test_exact_sales_latency_budget(self):
        for size, budget in ((256, 120), (1000, 50)):
            rows = series("sales")
            row = next(r for r in rows if r["path"] == "g7" and r["rows"] == size)
            row["walk"].update(p95_ms=10 + budget, p99_ms=200)
            self.assertTrue(g7.evaluate("sales", rows)["passed"])
            row["walk"]["p95_ms"] += .001
            report = g7.evaluate("sales", rows)
            self.assertFalse(report["passed"])
            self.assertEqual(len(report["comparisons"]), 12)
            self.assertEqual(len(report["violations"]), 1)

    def test_compat_latency_and_throughput_boundaries(self):
        rows = series("compat")
        rows[1]["walk"]["p95_ms"] = 11
        self.assertTrue(g7.evaluate("compat", rows)["passed"])
        rows[1]["walk"]["p95_ms"] += .001
        self.assertFalse(g7.evaluate("compat", rows)["passed"])
        for mode, minimum in (("compat", 900), ("sales", 200)):
            rows = series(mode)
            for n in (minimum, minimum-1):
                samples(rows[1], n, 60)
                self.assertEqual(g7.evaluate(mode, rows)["passed"], n == minimum)

    def test_calibration_per_pair_and_stability(self):
        rows = series("calibrate")
        for row, p95 in zip((rows[1], rows[2], rows[5]), (10.5, 9.5, 11)):
            row["walk"]["p95_ms"] = p95
        report = g7.evaluate("calibrate", rows)
        self.assertTrue(report["passed"])
        self.assertEqual(report["stable_pairs"], 2)
        rows[2]["walk"]["p95_ms"] -= .001
        self.assertFalse(g7.evaluate("calibrate", rows)["passed"])
        rows[2]["walk"]["p95_ms"] = 10
        for bad in (8.999, 11.001):
            rows[5]["walk"]["p95_ms"] = bad
            self.assertFalse(g7.evaluate("calibrate", rows)["passed"])

    def test_incomplete_duplicate_reordered_and_short_trials(self):
        for mode in g7.SCORED:
            rows = series(mode)
            for bad in (rows[:-1], rows[:-1]+rows[:1], rows[1:]+rows[:1]):
                with self.assertRaises(RuntimeError):
                    g7.evaluate(mode, bad)
            samples(rows[0], 99, 60)
            with self.assertRaisesRegex(RuntimeError, "insufficient"):
                g7.evaluate(mode, rows)
            samples(rows[0], 100, 59.999)
            with self.assertRaisesRegex(RuntimeError, "duration"):
                g7.evaluate(mode, rows)

    def test_missing_series_wrong_counts_and_cleanup(self):
        for key in ("count", "walk", "page10", "first0"):
            rows = series("sales")
            del rows[0][key]
            with self.assertRaises(RuntimeError):
                g7.evaluate("sales", rows)
        rows = series("sales")
        rows[0]["first10"] = rows[0]["first0"]
        with self.assertRaises(RuntimeError):
            g7.evaluate("sales", rows)
        for key in ("requests", "verified_rows", "business_rows", "walks_per_s", "rows_per_s",
                    "errors", "rejections", "sessions_after", "peak_sessions", "locks_after", "cleanup_s"):
            with self.subTest(key=key):
                rows = series("sales")
                rows[0][key] += 10
                with self.assertRaises(RuntimeError):
                    g7.evaluate("sales", rows)
        rows = series("probe")
        rows[0]["select_prepares"] += 1
        with self.assertRaises(RuntimeError):
            g7.evaluate("probe", rows)

    def test_invalid_measurements_and_denominators(self):
        for value in (0, -1, math.inf, math.nan):
            for key in ("elapsed_s", "rss_kib", "cpu_s", "cpu_s_per_1k_rows",
                        "walks_per_s", "rows_per_s"):
                rows = series("compat")
                rows[0][key] = value
                with self.assertRaises(RuntimeError):
                    g7.evaluate("compat", rows)
            rows = series("sales")
            rows[0]["walk"]["p95_ms"] = value
            with self.assertRaises(RuntimeError):
                g7.evaluate("sales", rows)
        for key in ("count", "first0", "page10"):
            rows = series("sales")
            rows[0][key]["n"] = 999
            with self.assertRaises(RuntimeError):
                g7.evaluate("sales", rows)

    def test_control_requires_clean_matching_complete_calibration(self):
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)
            rows = series("calibrate")
            meta = dict(mode="calibrate", schedule=list(g7.schedule("calibrate")),
                        warmup_s=15, duration_s=60, started_utc="synthetic", dirty=False,
                        profile=False, sha256={"g6": "base", "g7": "candidate", "client": "driver"},
                        baseline=g7.G6, criteria=g7.CRITERIA, revision="abc")
            meta.update(dict.fromkeys("image postgres pg_settings cpu cpu_count cpu_max memory_max "
                                      "kernel rustc dotnet_sdk sqlclient tls fixture mapping "
                                      "max_sessions".split(), "x"))
            g7.save(folder/"manifest.json", meta)
            (folder/"trials.jsonl").write_text("".join(json.dumps(r)+"\n" for r in rows))
            g7.save(folder/"result.json", g7.evaluate("calibrate", rows))
            g7.save(folder/"progress.json", dict(phase="passed", completed=6, total=6))
            self.assertEqual(g7.control(folder, meta)["stable_pairs"], 3)
            for change in (dict(dirty=True), dict(revision="wrong"), dict(criteria="wrong"),
                           dict(baseline="wrong"), dict(tls="wrong"), dict(sha256={"g6": "wrong"})):
                with self.assertRaises(RuntimeError):
                    g7.control(folder, meta | change)
            g7.save(folder/"progress.json", dict(phase="interrupted", completed=6, total=6))
            with self.assertRaisesRegex(RuntimeError, "incomplete"):
                g7.control(folder, meta)
            g7.save(folder/"progress.json", dict(phase="passed", completed=6, total=6))
            g7.save(folder/"result.json", dict(passed=True))
            with self.assertRaisesRegex(RuntimeError, "incomplete"):
                g7.control(folder, meta)
