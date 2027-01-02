"""Exercise scoring with synthetic values only. No lab dependencies."""
import errno
import json
from pathlib import Path
import tempfile
import unittest

from unittest.mock import patch

from g5_load import Progress, control, evaluate, save, schedule, settled
from g5_lab import require_refused, timings
from load import percentiles


def samples(mode="full"):
    def dist(p95):
        return dict(n=10_000, p50_ms=1, p95_ms=p95, p99_ms=25)
    for step in schedule(mode):
        win = mode == "full" and step["path"] == "g5" and step["clients"] == 10 and step["trial"] < 3
        yield dict(step, large=dist(16 if win else 20), small=dist(2), first=dist(10), tail=dist(4),
                   sessions_after=0, peak_sessions=step["clients"], elapsed_s=300, cleanup_s=.05,
                   large_qps=100, rss_kib=10_000, cpu_s_per_1k_rows=.01)


class Recovery(unittest.TestCase):
    def test_drain_requires_tcp_refusal(self):
        with patch("g5_lab.socket.socket") as factory:
            sock = factory.return_value.__enter__.return_value
            sock.connect_ex.return_value = errno.ECONNREFUSED
            require_refused({"POSQL_PORT": "31433"})
            sock.settimeout.assert_called_once_with(1)
            sock.connect_ex.assert_called_once_with(("127.0.0.1", 31433))

            # A gateway sending TDS 50002 has already accepted the TCP connection.
            for result in (0, errno.ECONNRESET, errno.EAGAIN, errno.ETIMEDOUT, errno.ENETUNREACH):
                sock.connect_ex.return_value = result
                with self.subTest(result=result), self.assertRaises(RuntimeError):
                    require_refused({"POSQL_PORT": "31433"})


class Scoring(unittest.TestCase):
    def setUp(self):
        self.rows = list(samples())
        self.new = [r for r in self.rows if r["path"] == "g5"]

    def score(self):
        return evaluate("full", self.rows)["passed"]

    def test_rotation(self):
        self.assertEqual(len(self.rows), 27)
        for count in (1, 5, 10):
            paths = [r["path"] for r in self.rows if r["clients"] == count]
            for i in range(3):
                self.assertCountEqual(paths[i::3], ("direct", "g4", "g5"))

    def test_two_wins_at_boundary_required(self):
        self.assertTrue(self.score())
        self.new[-2]["large"]["p95_ms"] = 16.001
        self.assertFalse(self.score())

    def test_one_regression(self):
        self.new[0]["large"]["p95_ms"] = 21
        self.assertTrue(self.score())
        self.new[0]["large"]["p95_ms"] = 21.001
        self.assertFalse(self.score())

    def test_each_guard(self):
        for col, key, good, bad in (("large", "p99_ms", 27.5, 27.501),
                                    ("first", "p95_ms", 11, 11.001),
                                    ("small", "p95_ms", 12, 12.001),
                                    (None, "large_qps", 95, 94.99),
                                    (None, "rss_kib", 11000, 11001),
                                    (None, "cpu_s_per_1k_rows", .011, .011001)):
            with self.subTest(key=key):
                row = self.new[0] if not col else self.new[0][col]
                before = row[key]
                row[key] = good
                self.assertTrue(self.score())
                row[key] = bad
                self.assertFalse(self.score())
                row[key] = before

    def test_missing_duplicate_and_stopped(self):
        for rows in ([], self.rows[:-1], self.rows[:8], [self.rows[1]] + self.rows[1:]):
            with self.assertRaises(RuntimeError):
                evaluate("full", rows)

    def test_invalid_input(self):
        for patch in (dict(large=dict(self.rows[0]["large"], n=9999)),
                      dict(sessions_after=1), dict(peak_sessions=2), dict(elapsed_s=299),
                      dict(large_qps=0), dict(rss_kib=float("nan")), dict(cpu_s_per_1k_rows=0)):
            with self.assertRaises(RuntimeError):
                evaluate("full", [self.rows[0], self.rows[1] | patch, *self.rows[2:]])

    def test_identical_build_control(self):
        rows = list(samples("calibrate"))
        for index in (1, 2):
            rows[index]["large"]["p95_ms"] = 19
        rows[-1]["large"]["p95_ms"] = 22
        self.assertTrue(evaluate("calibrate", rows)["passed"])
        rows[-1]["large"]["p95_ms"] = 22.001
        self.assertFalse(evaluate("calibrate", rows)["passed"])
        rows[1]["large"]["p95_ms"] = 18.999
        rows[-1]["large"]["p95_ms"] = 22
        self.assertFalse(evaluate("calibrate", rows)["passed"])

    def test_first_and_tail_are_paired_per_worker(self):
        kinds = ("small", "large", "first", "tail")
        data = "small 1 2\nlarge 100 101\nfirst 90 1\ntail 10 100\n"
        stats = percentiles(data, 1, kinds)
        self.assertEqual(stats["tail"]["p95_ms"], .1)
        self.assertEqual(stats["large"]["p50_ms"], .1)
        for bad in (data.replace("10 100", "9 100"), data.replace(" 1 2", " 1"), data * 2):
            with self.assertRaises(ValueError):
                percentiles(bad, 1, kinds)

    def test_metrics_can_follow_done(self):
        counter = dict(posql_sessions_active=1, posql_max_sessions=1,
                       posql_queries_started_total=2, posql_query_duration_seconds_count=2,
                       posql_rows_total=257)
        with patch("g5_load.metrics", side_effect=[counter | {"posql_rows_total": 1}, counter]):
            self.assertEqual(settled(0, 1, 256), counter)
        with patch("g5_load.metrics", return_value=counter | {"posql_max_sessions": 2}):
            with self.assertRaises(RuntimeError):
                settled(0, 1, 256)

    def test_control_revalidates_inputs(self):
        rows = list(samples("calibrate"))
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)
            manifest = dict(mode="calibrate", schedule=list(schedule("calibrate")),
                            warmup_s=15, duration_s=60, dirty=False, started_utc="lab",
                            sha256=dict(g4="base", g5="base", direct="pg", client="client"))
            for key in ("criteria", "revision", "baseline", "image", "kernel", "cpu", "cpu_max",
                        "memory_max", "postgres", "pg_settings", "tls", "mapping", "max_sessions", "profile"):
                manifest[key] = "test"
            save(folder/"manifest.json", manifest)
            save(folder/"progress.json", dict(completed=6, total=6, phase="passed"))
            save(folder/"result.json", evaluate("calibrate", rows) | {"scope": "calibrate"})
            (folder/"trials.jsonl").write_text("".join(json.dumps(r) + "\n" for r in rows))
            current = manifest | {"sha256": manifest["sha256"] | {"g5": "new"}}
            self.assertTrue(control(folder, current)["passed"])
            for change in (dict(dirty=True), dict(image="new"), dict(revision="other"),
                           dict(sha256=current["sha256"] | {"client": "another"})):
                with self.assertRaises(RuntimeError):
                    control(folder, current | change)
            save(folder/"progress.json", dict(completed=5, total=6, phase="interrupted"))
            with self.assertRaises(RuntimeError):
                control(folder, current)

    def test_diagnostic_requires_complete_wire_counts(self):
        log = """profile=compile request=1 compile_us=1
profile=pg rows=1 catalog_hit=0 select_hit=0
profile=tds rows=1 request=1 bytes=39 packets=2
profile=compile request=2 compile_us=2
profile=pg rows=256 catalog_hit=0 select_hit=0
profile=tds rows=256 request=2 bytes=7755 packets=3"""
        self.assertEqual(timings(log, 1, 256, "names")["compile"]["compile_us"]["p95"], 2)
        for broken in (log.replace("7755", "7754"), log.replace("request=2", "request=4"),
                       log.replace("catalog_hit=0", "catalog_hit=1")):
            with self.assertRaises(RuntimeError):
                timings(broken, 1, 256, "names")

    def test_progress_interruption(self):
        with tempfile.TemporaryDirectory() as folder:
            progress = Progress(Path(folder), "full")
            progress.done = 5
            progress.update("interrupted")
            doc = json.loads(progress.file.read_text())
            self.assertEqual(doc["completed"], 5)
            self.assertEqual(doc["phase"], "interrupted")
            self.assertIsNone(doc["estimated_end_utc"])
