#!/usr/bin/env python3
"""Binary size and idle RAM of a release `gvade` (T16, Q-57, Q-7, Q-138).

    measure.py size <bin>
    measure.py idle <bin> [--runs 5] [--idle 30] [--wayland-display NAME]

Limits use decimal MB (1 MB = 1,000,000 bytes, 1 MB = 1000 kB), as ADR 0006 does: 50 MB binary, 180 MB idle PSS.
`idle` is Linux only (reads /proc/<pid>/smaps_rollup) and runs on the machine that has the display, e.g. the Deck.
"""

import argparse
import os
import shutil
import signal
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path

SIZE_LIMIT_BYTES = 50 * 1000 * 1000
IDLE_LIMIT_KB = 180 * 1000


def parse_smaps_rollup(text):
    """Maps each `Name: N kB` line of smaps_rollup to its integer kB."""
    vals = {}
    for line in text.splitlines():
        parts = line.split()
        if len(parts) >= 3 and parts[2] == "kB":
            vals[parts[0].rstrip(":")] = int(parts[1])
    return vals


def median(values):
    return statistics.median(values)


def check_limit(name, value, limit, unit):
    """Returns an error message when value is over limit, else None."""
    if value > limit:
        return f"{name} is {value} {unit}, over the limit of {limit} {unit}"
    return None


def cmd_size(args):
    size = Path(args.bin).stat().st_size
    print(f"{args.bin}: {size} bytes ({size / 1e6:.2f} MB)")
    error = check_limit("binary size", size, SIZE_LIMIT_BYTES, "bytes")
    if error:
        sys.exit(error)


def run_once(binary, idle, display, root):
    home = tempfile.mkdtemp(prefix="home-", dir=root)
    env = dict(os.environ, HOME=home, XDG_CONFIG_HOME=f"{home}/config", XDG_DATA_HOME=f"{home}/data",
               XDG_STATE_HOME=f"{home}/state", XDG_CACHE_HOME=f"{home}/cache", WAYLAND_DISPLAY=display)
    env.pop("DISPLAY", None)
    log = Path(home) / "log"
    with log.open("w") as out:
        proc = subprocess.Popen([str(binary)], stdout=out, stderr=out, env=env, start_new_session=True)
        try:
            time.sleep(idle)
            if proc.poll() is not None:
                sys.exit(f"{binary} exited with {proc.returncode}: {log.read_text()}")
            samples = []
            for _ in range(3):
                samples.append(parse_smaps_rollup(Path(f"/proc/{proc.pid}/smaps_rollup").read_text()))
                time.sleep(1)
        finally:
            try:
                os.killpg(proc.pid, signal.SIGKILL)
            except ProcessLookupError:  # already exited: keep the real message, not this one
                pass
            proc.wait()
    return median(s["Pss"] for s in samples), median(s["Rss"] for s in samples)


def cmd_idle(args):
    if not sys.platform.startswith("linux"):
        sys.exit("idle runs on Linux only")
    if not args.wayland_display:
        sys.exit("no Wayland display: pass --wayland-display or set WAYLAND_DISPLAY")
    root = tempfile.mkdtemp(prefix="gvade-measure-")
    try:
        results = []
        for run in range(args.runs):
            pss, rss = run_once(Path(args.bin).resolve(), args.idle, args.wayland_display, root)
            results.append((pss, rss))
            print(f"run {run + 1}: pss {pss} kB, rss {rss} kB", flush=True)
    finally:
        shutil.rmtree(root, ignore_errors=True)
    pss = median(r[0] for r in results)
    rss = median(r[1] for r in results)
    print(f"MEDIAN: pss {pss} kB ({pss / 1000:.2f} MB), rss {rss} kB")
    error = check_limit("idle PSS", pss, IDLE_LIMIT_KB, "kB")
    if error:
        sys.exit(error)


def positive_int(text):
    value = int(text)
    if value < 1:
        raise argparse.ArgumentTypeError(f"must be at least 1, got {value}")
    return value


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = parser.add_subparsers(dest="cmd", required=True)
    size = sub.add_parser("size", help="binary size against 50 MB")
    size.add_argument("bin")
    size.set_defaults(func=cmd_size)
    idle = sub.add_parser("idle", help="idle PSS/RSS against 180 MB (Linux)")
    idle.add_argument("bin")
    idle.add_argument("--runs", type=positive_int, default=5)
    idle.add_argument("--idle", type=int, default=30, help="seconds to idle before sampling")
    idle.add_argument("--wayland-display", default=os.environ.get("WAYLAND_DISPLAY"))
    idle.set_defaults(func=cmd_idle)
    args = parser.parse_args(argv)
    args.func(args)


if __name__ == "__main__":
    main()
