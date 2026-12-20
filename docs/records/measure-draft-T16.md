> `tools/measure.py` replaces these scripts (T16); this file is kept only as the record of how T37 was measured.

# Draft for T16: binary size and idle RAM measurement

Scripts as run for T37 done-when 6 (2026-12-05, results in `docs/tasks/T37.md`), copied from a session
scratch folder, with the home path replaced by `$REPO`. Not maintained: paths are that session's; T16 turns them into a tool under `tools/` (Q-138).

## `prep.py`

````python
import sys
from pathlib import Path

s = Path(sys.argv[1])


def sub(p, old, new):
    t = p.read_text()
    assert old in t, (p, old)
    p.write_text(t.replace(old, new, 1))


sub(s / 'base/crates/gvade/src/main.rs', 'fn main() {\n',
    'fn main() {\n    println!("day {}", String::from("2026-01-02"));\n')
sub(s / 'jiff/crates/gvade/src/main.rs', 'fn main() {\n',
    'fn main() {\n    println!("day {}", gvade_core::measured_today());\n')
sub(s / 'jiff/crates/gvade-core/Cargo.toml', 'dirs = "6"\n', 'dirs = "6"\njiff = "0.2"\n')
p = s / 'jiff/crates/gvade-core/src/lib.rs'
p.write_text(p.read_text() + '\npub fn measured_today() -> String {\n    jiff::Zoned::now().date().to_string()\n}\n')
````

## `build.sh`

````bash
set -ex
S=/tmp/claude-1000/s/976610988796/scratchpad/T37-date
export CARGO_TARGET_DIR="$REPO/target/measure"   # REPO: the repo root
cd $S/base
cargo build --release --locked -p gvade
cp $CARGO_TARGET_DIR/release/gvade $S/bin/gvade-base
cd $S/jiff
cargo build --release -p gvade
cp $CARGO_TARGET_DIR/release/gvade $S/bin/gvade-jiff
diff $S/base/Cargo.lock $S/jiff/Cargo.lock || true
stat -c '%n %s' $S/bin/gvade-base $S/bin/gvade-jiff
````

## `idle.py`

````python
"""Idle PSS of two release builds, runs interleaved, read as T1's spike/measure/measure.py does."""
import os
import signal
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path

S = Path(sys.argv[1])
SOCKET = sys.argv[2]
RUNS, IDLE = 5, 30


def rollup(pid):
    vals = {}
    for line in Path(f"/proc/{pid}/smaps_rollup").read_text().splitlines():
        parts = line.split()
        if len(parts) >= 3 and parts[2] == "kB":
            vals[parts[0].rstrip(":")] = int(parts[1])
    return vals


def one(binary):
    home = tempfile.mkdtemp(prefix="home-", dir=S)
    env = dict(os.environ, HOME=home, XDG_CONFIG_HOME=f"{home}/config", XDG_DATA_HOME=f"{home}/data",
               WAYLAND_DISPLAY=SOCKET, XDG_RUNTIME_DIR="/run/user/1000")
    env.pop("DISPLAY", None)
    log = Path(home) / "log"
    with log.open("w") as out:
        proc = subprocess.Popen([str(binary)], stdout=out, stderr=out, env=env, start_new_session=True)
        try:
            time.sleep(IDLE)
            if proc.poll() is not None:
                sys.exit(f"{binary} exited with {proc.returncode}: {log.read_text()}")
            samples = []
            for _ in range(3):
                samples.append(rollup(proc.pid))
                time.sleep(1)
            threads = len(os.listdir(f"/proc/{proc.pid}/task"))
        finally:
            os.killpg(proc.pid, signal.SIGKILL)
            proc.wait()
    pss = statistics.median(s["Pss"] for s in samples)
    rss = statistics.median(s["Rss"] for s in samples)
    return pss, rss, threads, log.read_text().strip().replace("\n", " | ")[:200]


results = {"base": [], "jiff": []}
for run in range(RUNS):
    for name in results:
        pss, rss, threads, text = one(S / "bin" / f"gvade-{name}")
        results[name].append((pss, rss))
        print(f"run {run + 1} {name}: pss {pss} kB, rss {rss} kB, threads {threads}, output: {text}", flush=True)
for name, values in results.items():
    pss = statistics.median(v[0] for v in values)
    rss = statistics.median(v[1] for v in values)
    print(f"MEDIAN {name}: pss {pss} kB ({pss / 1000:.2f} MB), rss {rss} kB")
````
