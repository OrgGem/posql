"""Validate per-stage counts without linking events from concurrent clients."""
import unittest

from g7_diagnose import CASES, TIMINGS, profile, shape


class DiagnosticTest(unittest.TestCase):
    def test_exact_cardinalities_including_terminal_page(self):
        self.assertEqual([shape(*c)[2] for c in CASES],
                         [[1, 256], [1000, 1000, 501, 0], [1, 1000, 1000, 501, 0],
                          [256] * 9 + [197, 0]])

    def test_sale_walk_also_counts_k1_once(self):
        self.assertEqual(shape("sales", 1, 256)[2], [1] + [256] * 9 + [197, 0])

    def test_interleaved_sessions_aggregated_without_labels(self):
        def line(stage, rows, value):
            fields = " ".join(f"{k}={value}" for k in sorted(TIMINGS[stage]))
            return f"session=2 request=1 profile={stage} rows={rows} other_us=1 {fields}"

        lines = [
            line("compile", 0, 11), line("compile", 0, 21),
            line("pg", 0, 7), line("pg", 1, 9),
            line("tds", 1, 14), line("tds", 0, 16),
        ]
        result = profile(lines, {0: 1, 1: 1})
        self.assertEqual(result["compile"]["n"], 2)
        self.assertEqual(result["tds_0"]["total_us"]["p95"], 16)
        self.assertNotIn("session", str(result))
        self.assertNotIn("other_us", str(result))
        for invalid in (lines[:-1], lines + lines[2:3], lines[1:],
                        [lines[0].replace("decode_us", "unknown_us"), *lines[1:]],
                        [line("compile", 0, -1), *lines[1:]]):
            with self.assertRaises(RuntimeError):
                profile(invalid, {0: 1, 1: 1})

    def test_optional_select_counts_are_per_size_and_require_explicit_hits(self):
        lines = [f"profile={stage} rows={size} " + " ".join(f"{k}=1" for k in TIMINGS[stage])
                 for size in (1, 256) for stage in TIMINGS]
        reuse = {rows: dict(hits=0, prepares=0) for rows in (1, 256)}
        expected = {1: 1, 256: 1}
        for suffix in ("", " select_hit=2"):
            with self.assertRaises(RuntimeError):
                profile([line + suffix for line in lines], expected, reuse=reuse)
        tagged = [line + (" select_hit=1" if "rows=256 " in line else " select_hit=0") for line in lines]
        self.assertEqual(profile(tagged, expected, reuse=reuse), profile(lines, expected))
        self.assertEqual(reuse, {1: dict(hits=0, prepares=1), 256: dict(hits=1, prepares=0)})
