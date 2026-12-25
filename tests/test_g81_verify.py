"""Synthetic G8.1 evidence. No live gateway, database or repository changes."""
from copy import deepcopy
import json
from pathlib import Path
import tempfile
import unittest

import g7_diagnose
import g81_checks as checks
import g81_series as series
import g81_verify as verify


class ProofTests(unittest.TestCase):
    def test_total_and_scheduling(self):
        jobs = list(series.groups())
        self.assertEqual([job[0] for job in jobs], [
            "legacy/calibration", "legacy/reg", "legacy/pages", "calibration", "compat",
            "sales", "perf/customers", "perf/sales", "perf/million"])
        self.assertEqual([job[3] for job in jobs], [6, 27, 24, 6, 6, 24, 30, 30, 54])
        self.assertEqual(sum(n*t for *_, n, t in jobs), (6*60+27)*60)
        self.assertEqual(len(verify.OWNERS), 19)
        self.assertEqual(len(dict(checks.checks())), len(list(checks.checks())))
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)
            series.update(folder, "perf/million", dict(total=54, completed=54, phase="passed"), 0)
            progress = json.loads((folder/"progress.json").read_text())
            self.assertEqual((progress["total"], progress["completed"], progress["remaining_s"]),
                             (207, 207, 0))

    def test_no_valid_rejection_may_be_recalibrated(self):
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)
            rows = [dict(calibration=True, path="g7_"+path, walk=dict(n=100, p95_ms=p95), elapsed_s=60)
                    for path, p95 in zip("abbaab", [10, 10, 10, 10, 10, 12])]
            def write():
                (folder/"trials.jsonl").write_text("".join(json.dumps(r)+"\n" for r in rows))
            write()
            self.assertTrue(series.unstable(folder, "perf"))
            rows[-1]["walk"]["p95_ms"] = 10
            write()
            self.assertFalse(series.unstable(folder, "perf"))
            rows.append(dict(calibration=False))
            write()
            self.assertFalse(series.unstable(folder, "perf"))

    def test_coverage_rejects_skips_changed_plan_and_unexecuted_unit_tests(self):
        jobs = {k: [dict(command=v, exit=0, log_sha256="0"*64)] for k, v in checks.checks()}
        jobs["rust"][0].update(ignored=sorted(checks.IGNORED),
                               passed=[t for group in verify.SIMULATED.values() for t in group])
        jobs["python"][0]["passed"] = 1
        files = dict(g5="a", g6="b", g7="c")
        lock = dict(revision="fixed", sha256=files)
        report = dict(revision="fixed", controls=files, criteria=verify.CRITERIA, checks=jobs,
                      ignored=checks.IGNORED)
        verify.validate_coverage(report, lock)
        for action in (lambda r: r["checks"].pop("compile"), lambda r: r.update(criteria="wrong"),
                       lambda r: r.update(revision="wrong"),
                       lambda r: r["checks"]["g5-lab"][-1].update(exit=1),
                       lambda r: r["checks"]["rust"][-1]["passed"].pop(),
                       lambda r: r["checks"]["rust"][-1]["ignored"].pop()):
            changed = deepcopy(report)
            action(changed)
            with self.assertRaises(RuntimeError):
                verify.validate_coverage(changed, lock)

    def test_nocount_requires_verified_restored_session_and_midstream_flags(self):
        files = dict(g7="g7", g8="candidate")
        doc = dict(sha256=files, baseline=verify.G7, drained_ms=300, sessions_after=0, locks_after=0,
                   queries=3, sets=2, observations=[
                       dict(token="DONEINPROC", state=state, reported=count, flags=17 if count else 1,
                            verified_rows=256, elapsed_ms=i*12)
                       for i, (state, count) in enumerate([("initial", 256), ("ON", 0), ("OFF", 256)], 1)])
        verify.validate_nocount(doc, dict(sha256=files))
        for change in (dict(token="DONEPROC"), dict(flags=17), dict(reported=256),
                       dict(verified_rows=255), dict(elapsed_ms=301)):
            wrong = deepcopy(doc)
            wrong["observations"][1].update(change)
            with self.assertRaises(RuntimeError):
                verify.validate_nocount(wrong, dict(sha256=files))

    def test_same_walk_timing_and_no_cross_worker_stage_matching(self):
        raw = "walk 10 8 12\npage0 8 7 11\n"
        stages = {k: [dict(rows=256, value=i) for i in range(3)] for k in ("pg", "tds")}
        single = g7_diagnose.traces(raw, ["walk", "page0"], stages, 1, [256])
        self.assertEqual([item["walk"] for item in single], [1, 3])
        self.assertEqual(single[1]["requests"][0]["pg"]["value"], 2)
        self.assertEqual(single[0]["client_us"]["page0"], 8)
        many = g7_diagnose.traces(raw*2, ["walk", "page0"], stages, 2, [256])
        self.assertEqual(len(many), 4)
        self.assertTrue(all("requests" not in item for item in many))
