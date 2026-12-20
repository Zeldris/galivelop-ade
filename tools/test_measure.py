#!/usr/bin/env python3
"""Pure parts of `measure.py`: smaps_rollup parsing, median, limits and the size command."""

import contextlib
import importlib.util
import io
import sys
import tempfile
import unittest
from pathlib import Path

sys.dont_write_bytecode = True
spec = importlib.util.spec_from_file_location("measure", Path(__file__).with_name("measure.py"))
measure = importlib.util.module_from_spec(spec)
spec.loader.exec_module(measure)

ROLLUP = """55d0-7ffc ---p 00000000 00:00 0                          [rollup]
Rss:               52000 kB
Pss:               41000 kB
Pss_Anon:          20000 kB
Referenced:        50000 kB
"""


class Measure(unittest.TestCase):
    @unittest.skipUnless(sys.platform.startswith("linux"), "idle measuring is Linux-only (/proc, os.killpg)")
    def test_binary_that_exits_early_reports_its_exit_not_a_lookup_error(self):
        with tempfile.TemporaryDirectory() as root:
            with self.assertRaises(SystemExit) as ctx:
                measure.run_once("true", 0.5, "wayland-0", root)
        self.assertIn("exited with 0", str(ctx.exception.code))

    def test_runs_zero_is_a_usage_error(self):
        err = io.StringIO()
        with contextlib.redirect_stderr(err), self.assertRaises(SystemExit) as ctx:
            measure.main(["idle", "x", "--runs", "0"])
        self.assertEqual(ctx.exception.code, 2)
        self.assertIn("must be at least 1", err.getvalue())

    def test_parses_kb_lines_and_skips_the_header(self):
        vals = measure.parse_smaps_rollup(ROLLUP)
        self.assertEqual(vals["Rss"], 52000)
        self.assertEqual(vals["Pss"], 41000)
        self.assertEqual(vals["Pss_Anon"], 20000)
        self.assertNotIn("55d0-7ffc", vals)

    def test_median(self):
        self.assertEqual(measure.median([5, 1, 3]), 3)
        self.assertEqual(measure.median([1, 2, 3, 4]), 2.5)

    def test_limit_message_names_value_and_limit(self):
        self.assertIsNone(measure.check_limit("x", 50, 50, "kB"))
        self.assertEqual(measure.check_limit("idle PSS", 181000, 180000, "kB"),
                         "idle PSS is 181000 kB, over the limit of 180000 kB")

    def test_limits_are_decimal_mb(self):
        self.assertEqual(measure.SIZE_LIMIT_BYTES, 50_000_000)
        self.assertEqual(measure.IDLE_LIMIT_KB, 180_000)

    def test_size_command_exits_over_the_limit(self):
        with tempfile.TemporaryDirectory() as d:
            big = Path(d) / "big"
            with big.open("wb") as f:
                f.truncate(measure.SIZE_LIMIT_BYTES + 1)
            with self.assertRaises(SystemExit) as cm:
                measure.main(["size", str(big)])
            self.assertIn("over the limit of 50000000 bytes", str(cm.exception))
            small = Path(d) / "small"
            small.write_bytes(b"x")
            measure.main(["size", str(small)])


if __name__ == "__main__":
    unittest.main()
