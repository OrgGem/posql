"""Scoring checks use synthetic distributions only, never benchmark evidence."""
import json
import math
from pathlib import Path
import tempfile
import unittest

import g4
import g6_load as g6


def series(mode):
    pages = mode == "pages"
    duration = g6.PROFILES[mode][1]
    rows = []
    for step in g6.schedule(mode):
        n = 200 if pages else 20000
        row = dict(step, elapsed_s=duration, sessions_after=0, peak_sessions=step["clients"],
                   cleanup_s=.1, rss_kib=1000, cpu_s_per_1k_rows=1)
        keys = g6.kinds(step["rows"]) if pages else ["small", "large", "first", "tail"]
        for key in keys:
            row[key] = dict(n=n, p50_ms=8, p95_ms=10, p99_ms=12)
        if pages:
            row.update(walks_per_s=n/duration, verified_rows=g6.ROWS*n,
                       requests=n*(math.ceil(g6.ROWS/step["rows"])+1))
        else:
            row.update(large_qps=n/duration)
        rows.append(row)
    return rows


class Scoring(unittest.TestCase):
    def test_rotation_and_counts(self):
        reg, pages = series("reg"), series("pages")
        self.assertEqual((len(reg), len(pages)), (27, 24))
        self.assertEqual([row["path"] for row in reg[:9]],
                         "direct g5 g6 g6 direct g5 g5 g6 direct".split())
        self.assertEqual([row["path"] for row in pages[::2]], ["g5", "g6"]*6)
        self.assertTrue(g6.evaluate("reg", reg)["passed"])
        self.assertTrue(g6.evaluate("pages", pages)["passed"])

    def test_every_regression_gate(self):
        for key, field, boundary in (("large", "p95_ms", 10.5), ("large", "p99_ms", 13.2),
                                     ("first", "p95_ms", 11), ("small", "p95_ms", 20),
                                     ("cpu_s_per_1k_rows", None, 1.1), ("rss_kib", None, 1100)):
            with self.subTest(key=key, field=field):
                data = series("reg")
                dest = data[2][key] if field else data[2]
                if key == "small":
                    dest["p99_ms"] = 25
                dest[field or key] = boundary
                self.assertTrue(g6.evaluate("reg", data)["passed"])
                dest[field or key] += .0001
                self.assertFalse(g6.evaluate("reg", data)["passed"])

    def test_rates_and_whole_walk(self):
        for mode, minimum, divisor in (("reg", 19000, 300), ("pages", 180, 60)):
            data = series(mode)
            row = next(r for r in data if r["path"] == "g6")
            for samples in (minimum, minimum-1):
                for value in row.values():
                    if isinstance(value, dict):
                        value["n"] = samples
                if mode == "pages":
                    row.update(walks_per_s=samples/divisor, requests=11*samples,
                               verified_rows=g6.ROWS*samples)
                else:
                    row.update(large_qps=samples/divisor)
                self.assertEqual(g6.evaluate(mode, data)["passed"], samples == minimum)
        data = series("pages")
        data[1]["walk"]["p95_ms"] = 11
        self.assertTrue(g6.evaluate("pages", data)["passed"])
        data[1]["walk"]["p95_ms"] += .0001
        self.assertFalse(g6.evaluate("pages", data)["passed"])

    def test_missing_duplicate_or_too_few(self):
        for mode, key, n in (("pages", "walk", 99), ("reg", "small", 9999)):
            rows = series(mode)
            for bad in (rows[:-1], rows[:-1]+rows[:1]):
                with self.assertRaises(RuntimeError):
                    g6.evaluate(mode, bad)
            rows[0][key]["n"] = n
            with self.assertRaisesRegex(RuntimeError, "insufficient"):
                g6.evaluate(mode, rows)

    def test_wrong_counts_and_session_limits(self):
        for key in ("requests", "verified_rows", "sessions_after", "peak_sessions", "walks_per_s"):
            rows = series("pages")
            rows[-1][key] += 1
            with self.assertRaises(RuntimeError):
                g6.evaluate("pages", rows)
        rows = series("pages")
        rows[0]["page10"]["n"] -= 1
        with self.assertRaises(RuntimeError):
            g6.evaluate("pages", rows)

    def test_bad_denominator_and_nonfinite(self):
        for bad in (0, float("nan"), float("inf")):
            rows = series("reg")
            rows[1]["rss_kib"] = bad
            with self.assertRaises(RuntimeError):
                g6.evaluate("reg", rows)

    def test_noise(self):
        rows = series("calibrate")
        rows[1]["large"]["p95_ms"] = 11
        self.assertTrue(g6.evaluate("calibrate", rows)["passed"])
        rows[1]["large"]["p95_ms"] = 11.01
        self.assertFalse(g6.evaluate("calibrate", rows)["passed"])
        rows[1]["large"]["p95_ms"] = rows[2]["large"]["p95_ms"] = 10.51
        self.assertFalse(g6.evaluate("calibrate", rows)["passed"])

    def test_interrupted_and_mismatched_control(self):
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)
            rows = series("calibrate")
            data = dict(mode="calibrate", schedule=list(g6.schedule("calibrate")), warmup_s=15,
                        duration_s=60, dirty=False, sha256={"g5": "base", "g6": "base"})
            data.update(dict.fromkeys("revision baseline criteria image postgres pg_settings profile cpu "
                                      "cpu_max memory_max kernel rustc dotnet_sdk mapping tls".split(), "x"))
            g6.save(folder/"manifest.json", data)
            (folder/"trials.jsonl").write_text("".join(json.dumps(row)+"\n" for row in rows))
            g6.save(folder/"result.json", g6.evaluate("calibrate", rows))
            g6.save(folder/"progress.json", dict(phase="interrupted", completed=6, total=6))
            with self.assertRaisesRegex(RuntimeError, "incomplete"):
                g6.control(folder, data)
            with self.assertRaisesRegex(RuntimeError, "mismatch"):
                g6.control(folder, data | dict(revision="wrong"))

    def test_exact_log_marker(self):
        fixed = "session=23 request=5 rejected=Unsupported SELECT feature"
        g4.check_gateway_log("before\n" + fixed + "\nafter")
        for bad in (fixed + " x", "x " + fixed, fixed + "\nSELECT Id", "Huế", "Đà Nẵng"):
            with self.assertRaises(RuntimeError):
                g4.check_gateway_log(bad)
