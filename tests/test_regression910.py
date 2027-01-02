"""Exercise the real lab scheduler on a fake clock-free command runner."""
from contextlib import redirect_stdout
import importlib.util
from io import StringIO
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

import g81_checks as suite


class Isolation(unittest.TestCase):
    def test_prepare_then_resume_never_retries_failed_drain(self):
        runner = Path(__file__).resolve().parents[1] / "docs/g9.10/regression.py"
        spec = importlib.util.spec_from_file_location("regression910", runner)
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        calls = []

        def simulate(name, command, params, log):
            calls.append(name)
            return int(name == "g5-lab")

        with tempfile.TemporaryDirectory() as tmp, redirect_stdout(StringIO()), \
                patch.object(suite, "revision", return_value="fixed"), \
                patch.object(suite, "run_check", side_effect=simulate), \
                patch.object(suite, "checks", suite.checks):
            out = Path(tmp) / "out"
            argv = [str(runner), "--out", str(out), "--logs", tmp]
            for name in ("g4", "g5", "g6", "g7", "g8", "old", "g7src", "g7target", "g8target"):
                argv.extend(["--" + name, str(runner)])
            original = suite.checks
            order = [name for name, _ in original() if name not in ("ci", "default")] + ["ci", "default"]
            with patch.object(sys, "argv", [*argv, "--prepare"]):
                module.main()
            self.assertEqual(calls, order[:order.index("g5-lab")])
            # Each invocation starts in a fresh process in the lab.
            suite.checks = original
            with patch.object(sys, "argv", [*argv, "--resume"]), self.assertRaisesRegex(SystemExit, "g5-lab"):
                module.main()
            self.assertEqual(calls, order)
            history = json.loads((out / "checks.json").read_text())["checks"]
            self.assertEqual([a["exit"] for a in history["g5-lab"]], [1])
            self.assertFalse((out / "functional/coverage.json").exists())
