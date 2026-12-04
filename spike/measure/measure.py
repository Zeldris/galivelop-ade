#!/usr/bin/env python3
"""T1 harness: run one shell N times and measure idle RAM, start time and frame times (Linux only).

Usage, inside the gvade-build box, from the repo root:
  python3 spike/measure/measure.py --label iced --binary spike/iced/target/release/gvade-spike-iced \
      [--runs 5] [--idle 30] [--out spike/measure/results] -- spike/iced/target/release/gvade-spike-iced

The shell follows spike/SPEC.md: it prints `GVADE_FIRST_FRAME <ns>` (CLOCK_MONOTONIC) and, with GVADE_FRAMES set,
writes its frame intervals there and prints `GVADE_STREAM_DONE <count>`. Idle RAM is the PSS of the whole process
tree (helpers such as WebKit's processes included), without the PTY shell's subtree, read `--idle` seconds after
start once the stream is done. Each run's figures and the medians go to <out>/<label>.json.
"""
import argparse
import json
import os
import signal
import statistics
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SHELLS = {"bash", "sh", "zsh", "fish", "dash"}


def children(pid: int) -> list[int]:
    out = []
    try:
        for tid in os.listdir(f"/proc/{pid}/task"):
            try:
                out += [int(c) for c in Path(f"/proc/{pid}/task/{tid}/children").read_text().split()]
            except OSError:
                pass
    except OSError:
        pass
    return out


def comm(pid: int) -> str:
    try:
        return Path(f"/proc/{pid}/comm").read_text().strip()
    except OSError:
        return ""


def tree(pid: int) -> list[int]:
    """The process and its descendants, without the subtrees of a PTY shell."""
    seen, stack = [], [pid]
    while stack:
        p = stack.pop()
        if p != pid and comm(p) in SHELLS:
            continue
        seen.append(p)
        stack += children(p)
    return seen


def rollup(pid: int) -> dict[str, int]:
    vals = {}
    try:
        for line in Path(f"/proc/{pid}/smaps_rollup").read_text().splitlines():
            parts = line.split()
            if len(parts) >= 3 and parts[2] == "kB":
                vals[parts[0].rstrip(":")] = int(parts[1])
    except OSError:
        pass
    return vals


def memory(pid: int) -> dict:
    procs = tree(pid)
    pss = rss = 0
    names = []
    for p in procs:
        r = rollup(p)
        pss += r.get("Pss", 0)
        rss += r.get("Rss", 0)
        names.append(comm(p))
    return {"pss_mb": round(pss / 1024, 1), "rss_mb": round(rss / 1024, 1), "processes": names}


def pct(values: list[float], q: float) -> float:
    s = sorted(values)
    return round(s[min(len(s) - 1, int(round(q / 100 * (len(s) - 1))))], 3)


def one_run(cmd: list[str], idle: float, log: Path) -> dict:
    frames = Path(tempfile.mkstemp(prefix="gvade-frames-")[1])
    frames.unlink()
    env = dict(os.environ)
    env.setdefault("GVADE_ROOT", str(ROOT))
    env.setdefault("GVADE_TEXT", str(ROOT / "spike/fixtures/text.txt"))
    env.setdefault("GVADE_STREAM", str(ROOT / "spike/fixtures/stream.txt"))
    env["GVADE_FRAMES"] = str(frames)
    state = {"first": None, "done": None}
    t0 = time.monotonic_ns()
    with log.open("a") as err:
        proc = subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=err, env=env, text=True,
                                start_new_session=True)

        def reader():
            for line in proc.stdout:
                err.write(line)
                parts = line.split()
                if parts[:1] == ["GVADE_FIRST_FRAME"] and state["first"] is None:
                    state["first"] = int(parts[1])
                elif parts[:1] == ["GVADE_STREAM_DONE"]:
                    state["done"] = time.monotonic_ns()

        threading.Thread(target=reader, daemon=True).start()
        result = {}
        try:
            deadline = time.monotonic() + idle + 60
            while time.monotonic() < deadline and proc.poll() is None:
                if state["done"] and time.monotonic_ns() - t0 >= idle * 1e9:
                    break
                time.sleep(0.2)
            if proc.poll() is not None:
                result["error"] = f"exited early with code {proc.returncode}"
            elif not state["done"]:
                result["error"] = "no GVADE_STREAM_DONE within idle + 60 s"
            samples = []
            for _ in range(3):
                samples.append(memory(proc.pid))
                time.sleep(1)
            result["idle_pss_mb"] = statistics.median(s["pss_mb"] for s in samples)
            result["idle_rss_mb"] = statistics.median(s["rss_mb"] for s in samples)
            result["processes"] = samples[-1]["processes"]
        finally:
            try:
                os.killpg(proc.pid, signal.SIGTERM)
                proc.wait(5)
            except (ProcessLookupError, subprocess.TimeoutExpired):
                try:
                    os.killpg(proc.pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
    if state["first"]:
        result["start_ms"] = round((state["first"] - t0) / 1e6, 1)
    else:
        result.setdefault("error", "no GVADE_FIRST_FRAME")
    if frames.exists():
        vals = [float(v) for v in frames.read_text().split()]
        frames.unlink()
        if vals:
            result.update(frames=len(vals), frame_p50_ms=pct(vals, 50), frame_p95_ms=pct(vals, 95),
                          frame_p99_ms=pct(vals, 99))
    return result


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--label", required=True)
    ap.add_argument("--binary", required=True, help="release binary, for its size")
    ap.add_argument("--runs", type=int, default=5)
    ap.add_argument("--idle", type=float, default=30)
    ap.add_argument("--out", default=str(ROOT / "spike/measure/results"))
    ap.add_argument("cmd", nargs=argparse.REMAINDER)
    a = ap.parse_args()
    cmd = a.cmd[1:] if a.cmd[:1] == ["--"] else a.cmd
    if not cmd:
        ap.error("give the command after --")
    out = Path(a.out)
    out.mkdir(parents=True, exist_ok=True)
    log = out / f"{a.label}.log"
    log.write_text("")
    runs = []
    for i in range(a.runs):
        r = one_run(cmd, a.idle, log)
        print(f"{a.label} run {i + 1}: {json.dumps({k: v for k, v in r.items() if k != 'processes'})}", flush=True)
        runs.append(r)
        time.sleep(2)
    ok = [r for r in runs if "error" not in r]
    summary = {"label": a.label, "binary_mb": round(Path(a.binary).stat().st_size / 2**20, 1),
               "runs": len(runs), "ok_runs": len(ok)}
    for key in ("idle_pss_mb", "idle_rss_mb", "start_ms", "frame_p50_ms", "frame_p95_ms", "frame_p99_ms"):
        vals = [r[key] for r in ok if key in r]
        if vals:
            summary[key] = round(statistics.median(vals), 3)
    summary["under_180_mb"] = summary.get("idle_pss_mb", 1e9) < 180
    (out / f"{a.label}.json").write_text(json.dumps({"summary": summary, "runs": runs}, indent=2) + "\n")
    print(json.dumps(summary))
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
