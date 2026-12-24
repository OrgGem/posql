"""Synthetic PERF-08 records only. No gateway or database is contacted."""
from contextlib import redirect_stderr, redirect_stdout
import io
import json
import math
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import g8_load as g8


def samples(row, n=1000, elapsed=60):
    """Independent request counts and series from docs/g8/benchmark.md."""
    work, size = row["workload"], row["rows"]
    million, count = work == "million", work == "sales"
    pages = 1 if million else (10 if size == 256 else 3)
    queries = pages + int(not million) + int(count)
    rows = size if million else 2501
    p95 = 8 if million and row["path"] == "g8" else 10
    row["walk"] = dict(n=n, p50_ms=5, p95_ms=p95, p99_ms=20)
    if count:
        row["count"] = dict(n=n, p50_ms=1, p95_ms=2, p99_ms=3)
    for i in range(pages):
        row[f"page{i}"] = row["walk"].copy() if million else dict(n=n, p50_ms=1, p95_ms=2, p99_ms=3)
        row[f"first{i}"] = dict(n=n, p50_ms=.5, p95_ms=1, p99_ms=2)
    if not million:
        row[f"page{pages}"] = dict(n=n, p50_ms=1, p95_ms=2, p99_ms=3)
    row.update(requests=n*queries, verified_rows=n*(rows+int(count)), business_rows=n*rows,
               elapsed_s=elapsed, walks_per_s=n/elapsed, rows_per_s=n*rows/elapsed,
               cpu_s=n*rows/1000, cpu_s_per_1k_rows=1, p99_diagnostic=n < 1000)


def series(mode="perf"):
    records = []
    for step in g8.schedule(mode):
        row = dict(step, peak_sessions=step["clients"], sessions_after=0, locks_after=0,
                   setup_ms=1, cleanup_s=.1, errors=0, rejections=0, rss_kib=1000)
        samples(row, elapsed=g8.PROFILES[mode][1])
        records.append(row)
    return records


def latency(row, value):
    row["walk"]["p95_ms"] = value
    if row["workload"] == "million":
        row["page0"]["p95_ms"] = value


class G8Scoring(unittest.TestCase):
    def test_schedule_including_reversed_pairs_and_calibrations(self):
        records = series()
        self.assertEqual(len(records), 114)
        self.assertEqual(g8.PROFILES["perf"], (15, 60))
        self.assertEqual(len(records)*75 + 244*60 + 30, (6*60+27)*60)
        self.assertEqual([r["workload"] for r in records],
                         ["customers"]*30 + ["sales"]*30 + ["million"]*54)
        for work in ("customers", "sales", "million"):
            group = [r for r in records if r["workload"] == work]
            self.assertEqual([r["path"] for r in group[:6]], ["g7_a", "g7_b", "g7_b", "g7_a", "g7_a", "g7_b"])
            self.assertEqual([r["trial"] for r in group[:6]], [1, 1, 2, 2, 3, 3])
            for row in group[:6]:
                self.assertTrue(row["calibration"])
                self.assertEqual((row["rows"], row["clients"]), (256, 10))
                self.assertEqual(row["position"], "middle" if work == "million" else "walk")
            positions = ("first", "middle") if work == "million" else ("walk",)
            expected = [(p, size, clients, trial) for p in positions for size in (256, 1000)
                        for clients in (1, 10) for trial in (1, 2, 3) for _ in range(2)]
            self.assertEqual([(r["position"], r["rows"], r["clients"], r["trial"])
                              for r in group[6:] if not r["calibration"]], expected)
            self.assertEqual([r["path"] for r in group[6:]], ["g7", "g8", "g8", "g7"]*(len(expected)//4))
            expected_group = [s for s in g8.schedule("perf") if s["workload"] == work]
            self.assertEqual(list(g8.schedule("perf", (work,))), expected_group)
        result = g8.evaluate("perf", records)
        self.assertTrue(result["passed"] and result["scored"])
        self.assertEqual(sum(not p["calibration"] for p in result["pairs"]), 48)
        self.assertEqual(list(result["median_p95"].values()), [.8]*8)

    def test_quick_never_awards_a_score(self):
        rows = series("quick")
        self.assertEqual(len(rows), 32)
        self.assertFalse(any(r["calibration"] for r in rows))
        latency(rows[1], 19)
        result = g8.evaluate("quick", rows)
        self.assertFalse(result["scored"])
        self.assertFalse(result["median_p95"])

    def test_partial_run_is_not_the_full_schedule(self):
        def simulated_run(args, progress, records):
            records.extend(row for row in series() if row["workload"] == "million")
            progress.done = len(records)

        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp)/"million"
            argv = ["g8_load.py", "perf", "--out", str(out), "--g7", "unused", "--workload", "million"]
            with (patch.object(g8.sys, "argv", argv), patch.object(g8.signal, "signal"),
                  patch.object(g8, "run", side_effect=simulated_run),
                  redirect_stderr(io.StringIO()), redirect_stdout(io.StringIO())):
                self.assertEqual(g8.main(), 0)
            result = json.loads((out/"result.json").read_text())
            self.assertTrue(result["passed"])
            self.assertFalse(result["complete_perf"])

    def test_every_workload_has_its_own_calibration(self):
        for work in ("customers", "sales", "million"):
            rows = series()
            b = [r for r in rows if r["workload"] == work and r["path"] == "g7_b"]
            for row, value in zip(b, (9.5, 10.5, 11), strict=True):
                latency(row, value)
            self.assertTrue(g8.evaluate("perf", rows)["passed"])
            latency(b[0], 9.499)
            self.assertFalse(g8.evaluate("perf", rows)["passed"])
            latency(b[0], 9.5)
            for value, passed in ((9, True), (8.999, False), (11.001, False)):
                latency(b[2], value)
                self.assertEqual(g8.evaluate("perf", rows)["passed"], passed)

    def test_latency_and_rate_on_each_pair_before_rounding(self):
        for work in ("customers", "sales", "million"):
            rows = series()
            row = next(r for r in rows if r["workload"] == work and r["path"] == "g8" and r["trial"] == 2)
            samples(row, n=900)
            latency(row, 11)
            self.assertTrue(g8.evaluate("perf", rows)["passed"])
            latency(row, 11.001)
            self.assertFalse(g8.evaluate("perf", rows)["passed"])
            samples(row, n=900, elapsed=60.001)
            self.assertFalse(g8.evaluate("perf", rows)["passed"])
            samples(row, n=899)
            self.assertFalse(g8.evaluate("perf", rows)["passed"])

    def test_each_million_median_can_independently_fail(self):
        for position in ("first", "middle"):
            for size in (256, 1000):
                for clients in (1, 10):
                    rows = series()
                    group = [r for r in rows if r["path"] == "g8" and r["position"] == position
                             and r["rows"] == size and r["clients"] == clients]
                    for row, value in zip(group, (11, 7, 8), strict=True):
                        latency(row, value)
                    self.assertTrue(g8.evaluate("perf", rows)["passed"])
                    latency(group[2], 8.001)
                    result = g8.evaluate("perf", rows)
                    self.assertFalse(result["passed"])
                    self.assertEqual(len(result["violations"]), 1)
                    self.assertEqual(sorted(result["median_p95"].values()), [.8]*7+[.8001])

    def test_incomplete_duplicate_reversed_and_wrong_binary_slots(self):
        rows = series()
        for bad in (rows[:-1], rows+rows[:1], rows[:-1]+rows[:1], rows[1::-1]+rows[2:]):
            with self.assertRaises(RuntimeError):
                g8.evaluate("perf", bad)
        for key, value in (("trial", 2), ("path", "g7"), ("workload", "sales"),
                           ("position", "first"), ("calibration", False)):
            with self.assertRaises(RuntimeError):
                g8.evaluate("perf", [rows[0] | {key: value}, *rows[1:]])

    def test_required_series_counts_minimum_sample_and_duration(self):
        for step in g8.schedule("perf"):
            row = dict(step, peak_sessions=step["clients"], sessions_after=0, locks_after=0,
                       setup_ms=1, cleanup_s=5, errors=0, rejections=0, rss_kib=1000)
            samples(row, n=100)
            g8.validate("perf", step, row)
            for key in ("requests", "verified_rows", "business_rows", "walks_per_s", "rows_per_s",
                        "errors", "rejections", "sessions_after", "locks_after", "peak_sessions", "cleanup_s"):
                with self.assertRaises(RuntimeError):
                    g8.validate("perf", step, row | {key: row[key]+1})
            for series_name in g8.kinds(step):
                missing = row.copy()
                del missing[series_name]
                with self.assertRaises(RuntimeError):
                    g8.validate("perf", step, missing)
            with self.assertRaises(RuntimeError):
                g8.validate("perf", step, row | {"first99": row["first0"]})
            for n, seconds in ((99, 60), (100, 59.999)):
                samples(row, n=n, elapsed=seconds)
                with self.assertRaises(RuntimeError):
                    g8.validate("perf", step, row)

    def test_integrity_of_elapsed_time_resource_and_percentile_data(self):
        step = list(g8.schedule("perf"))[-1]
        row = series()[-1]
        for bad in (0, -1, math.inf, math.nan):
            for key in ("elapsed_s", "rss_kib", "cpu_s", "cpu_s_per_1k_rows", "walks_per_s", "rows_per_s"):
                with self.assertRaises(RuntimeError):
                    g8.validate("perf", step, row | {key: bad})
            with self.assertRaises(RuntimeError):
                g8.validate("perf", step, row | {"walk": row["walk"] | {"p95_ms": bad}})
        for bad in ({"n": 999}, {"p99_ms": math.inf}, {"p50_ms": math.nan}, {"p50_ms": 2}):
            with self.assertRaises(RuntimeError):
                g8.validate("perf", step, row | {"first0": row["first0"] | bad})
        for bad in ({"page0": row["walk"] | {"p95_ms": 9}}, {"count": row["walk"]}, {"p99_diagnostic": True}):
            with self.assertRaises(RuntimeError):
                g8.validate("perf", step, row | bad)

    def test_interruption_writes_incomplete_progress_without_claiming_success(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp)/"interrupted"
            argv = ["g8_load.py", "perf", "--out", str(out), "--g7", "unused"]
            with (patch.object(g8.sys, "argv", argv), patch.object(g8.signal, "signal"),
                  patch.object(g8, "run", side_effect=KeyboardInterrupt), redirect_stderr(io.StringIO())):
                with self.assertRaises(KeyboardInterrupt):
                    g8.main()
            progress = json.loads((out/"progress.json").read_text())
            self.assertEqual((progress["phase"], progress["completed"], progress["total"]),
                             ("interrupted", 0, 114))
            self.assertFalse(json.loads((out/"result.json").read_text())["passed"])


class G8Verification(unittest.TestCase):
    def test_recompute_and_refuse_mixed_artifacts(self):
        from g5_load import save
        from g8_verify import check_run

        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)
            digest = dict(g7="baseline", g8="candidate", client="client")
            rows = series()
            report = g8.evaluate("perf", rows)
            report.update(workloads=list(g8.WORKLOADS), complete_perf=True)
            manifest = dict(mode="perf", warmup_s=15, duration_s=60, schedule=list(g8.schedule("perf")),
                            sha256=digest, revision="fixed", baseline=g8.G7, criteria=g8.CRITERIA,
                            dirty=False, profile=False, verified_pages=dict.fromkeys(
                                ("g7", "g8"), g8.g7_pg.MILLION_SHA256))
            save(folder/"manifest.json", manifest)
            save(folder/"result.json", report)
            save(folder/"progress.json", dict(phase="passed", completed=114, total=114))
            (folder/"trials.jsonl").write_text("".join(json.dumps(r)+"\n" for r in rows))

            def verify():
                return check_run(folder, g8, "perf", "fixed", digest, g8.WORKLOADS)

            self.assertTrue(verify()[2]["passed"])
            for delta in [dict(dirty=True), dict(revision="different"), dict(criteria="wrong"),
                          dict(baseline="unknown"), dict(sha256=digest | {"g8": "changed"}),
                          dict(verified_pages={}), dict(duration_s=5)]:
                save(folder/"manifest.json", manifest | delta)
                with self.assertRaises(RuntimeError):
                    verify()
            save(folder/"manifest.json", manifest)
            save(folder/"result.json", report | dict(passed=False))
            with self.assertRaises(RuntimeError):
                verify()

    def test_parallel_workers_are_not_tls_client_sessions(self):
        from unittest.mock import Mock

        for active in ("11,12|2|4", "11|2|1", "11,13|2|0", "11,12|3|0"):
            client = Mock(stdout=io.StringIO("WARMED\n"))
            workers = []
            with patch.object(g8.select, "select", side_effect=[([], [], []), ([1], [], [])]):
                args = (client, lambda sql: active, (11, 12), Mock(duration=60), "warmup", 15, workers)
                if active == "11,12|2|4":
                    self.assertEqual(g8.phase(*args), "WARMED")
                    self.assertEqual(workers, [4])
                else:
                    with self.assertRaises(RuntimeError):
                        g8.phase(*args)
