#!/usr/bin/env python3
"""`cargo.sh` finds the build box wherever it sits in `distrobox list`."""

import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

WRAPPER = Path(__file__).with_name("cargo.sh")

# The box comes first and a long list follows, written after `grep -q` has already left.
DISTROBOX = """#!/usr/bin/env bash
if [ "$1" = enter ]; then echo "entered $2"; exit 0; fi
echo "1 | gvade-build | Up"
sleep 0.2
for i in 1 2 3; do echo "$i | other-box | Up"; done
"""


class CargoWrapper(unittest.TestCase):
    @unittest.skipUnless(sys.platform.startswith("linux"), "the build box is Linux-only (distrobox)")
    def test_box_listed_before_others_is_used(self):
        with tempfile.TemporaryDirectory() as root:
            tools = Path(root)
            # A PATH without cargo, so the wrapper has to go to the box.
            for name in ("bash", "git", "grep", "sleep"):
                (tools / name).symlink_to(shutil.which(name))
            fake = tools / "distrobox"
            fake.write_text(DISTROBOX)
            fake.chmod(0o755)
            done = subprocess.run(
                [str(tools / "bash"), str(WRAPPER), "--version"],
                env={"PATH": str(tools), "HOME": root},
                capture_output=True,
                text=True,
                timeout=60,
            )
        self.assertEqual(done.stdout, "entered gvade-build\n", done.stderr)


if __name__ == "__main__":
    unittest.main()
