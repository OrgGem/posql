"""Unit checks for the supplemental lab. No live network or database needed."""
import io
import json
from pathlib import Path
import struct
import tempfile
import unittest
from unittest.mock import Mock, patch

import g5_load
import g8_load
import g81_diagnose as diag
import g81_lab
import g81_tokens as tds


class G81Lab(unittest.TestCase):
    def test_screen_has_only_the_three_problem_cases_and_original_order(self):
        expected = {"customers": [*range(1, 7), *range(19, 25)], "sales": list(range(1, 19))}
        for work, indexes in expected.items():
            rows = list(diag.schedule(work))
            self.assertEqual([s["source_index"] for s in rows], indexes)
            self.assertEqual([s["path"] for s in rows[:6]],
                             ["g7_a", "g7_b", "g7_b", "g7_a", "g7_a", "g7_b"])
            with self.assertRaises(RuntimeError):
                diag.evaluate(work, rows[:-1])
        self.assertEqual([s["path"] for s in list(diag.schedule("sales"))[10:14]],
                         ["g7", "g8", "g8", "g7"])
        with self.assertRaises(RuntimeError):
            list(diag.schedule("million"))

    def test_nocount_checks_flags_on_select_and_every_row(self):
        def sample(flag, count):
            return tds.expected_page() + struct.pack("<BHHQBIBHHQ", 255, flag, 193, count,
                                                     121, 0, 254, 0, 0, 0)
        valid = sample(17, 256)
        self.assertEqual(tds.check_page(valid, "initial")["reported"], 256)
        self.assertEqual(tds.check_page(sample(1, 0), "ON")["reported"], 0)
        for changed in (sample(1, 256), sample(17, 0), sample(1, 0), valid[:-1],
                        valid[:150] + b"!" + valid[151:], valid + b"\0"):
            with self.assertRaises(RuntimeError):
                tds.check_page(changed, "OFF")
        with self.assertRaises(RuntimeError):
            tds.check_page(valid, "ON")

    def test_tls_frames_are_read_to_message_boundary(self):
        data = tds.frame(4, b"abc")
        first = data[:1] + b"\0" + data[2:]
        stream = io.BytesIO(first + data)
        self.assertEqual(tds.message(lambda n: stream.read(min(n, 2))), b"abcabc")
        with self.assertRaises(RuntimeError):
            tds.message(io.BytesIO(first).read)

    def test_suite_evidence_requires_successful_negotiation(self):
        suites = ["posql_tls_errors_total 0"] + [
            f"posql_tls_ecdhe_{key}_aes{bits}_gcm_total 0"
            for key in ("rsa", "ecdsa") for bits in (128, 256)]
        with patch.object(g81_lab, "hashes", return_value={"tls": "test"}):
            with self.assertRaises(RuntimeError):
                g81_lab.tls_evidence("\n".join(suites))
            suites[-1] = suites[-1][:-1]+"2"
            self.assertEqual(sum(g81_lab.tls_evidence("\n".join(suites))["suites"].values()), 2)
            with self.assertRaises(RuntimeError):
                g81_lab.tls_evidence("\n".join(suites[1:]))

    def test_profile_is_complete_at_synchronized_boundaries(self):
        good = dict(posql_log_attempted_total=9, posql_log_written_total=9, posql_log_queue_depth=0,
                    posql_log_dropped_total=0, posql_log_errors_total=0, posql_queries_started_total=3)
        lag = good | dict(posql_log_written_total=8)
        with patch.object(g5_load, "metrics", side_effect=[lag, good]) as observe:
            g5_load.profile_boundary(0, good)
            self.assertEqual(observe.call_count, 2)
        with patch.object(g5_load, "metrics", return_value=lag | dict(posql_log_errors_total=1)):
            with self.assertRaises(RuntimeError):
                g5_load.profile_boundary(0, good)
        with patch.object(g5_load, "metrics", return_value=lag), \
                patch.object(g5_load.time, "monotonic", side_effect=[0, 4]):
            with self.assertRaises(RuntimeError):
                g5_load.profile_boundary(0, lag)

    def test_pg_observer_reports_reason_without_backend_identifiers(self):
        with tempfile.TemporaryDirectory() as tmp:
            for active, key in (("12575,12576|1|3", "all_tls"), ("12575,12579|2|0", "same_backends"),
                                ("12575|1|4", "budget")):
                progress = g8_load.Progress(Path(tmp), "perf", ("million",))
                with patch.object(g8_load.select, "select", return_value=([], [], [])), \
                        self.assertRaises(RuntimeError):
                    g8_load.phase(Mock(), lambda sql: active, (12575, 12576), progress, "warmup", 15, [])
                raw = (Path(tmp)/"observer-error.json").read_text()
                self.assertNotIn("12575", raw)
                self.assertFalse(json.loads(raw)[key])
