#!/usr/bin/env bash
# T1: clean release build of each shell, timed, then measure.py (5 runs, 30 s idle), one toolkit at a time.
# Run inside the box from the repo root: distrobox enter gvade-build -- bash -lc 'bash spike/measure/run-all.sh'
# Downloads (cargo fetch, npm ci) happen before the timer; the timed part is the compile only.
set -uo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
out="$root/spike/measure/results"
mkdir -p "$out"
cd "$root"
export GVADE_ROOT="$root"
labels=${*:-freya iced tauri}

build() {
  case $1 in
    freya|iced)
      (cd "spike/$1" && rm -rf target && cargo fetch -q && /usr/bin/time -f "%e" -o "$out/$1.build-seconds" cargo build --release -q) ;;
    tauri)
      (cd spike/tauri && rm -rf src-tauri/target dist && npm ci --silent && (cd src-tauri && cargo fetch -q) &&
        /usr/bin/time -f "%e" -o "$out/tauri.build-seconds" npx tauri build --no-bundle >/dev/null) ;;
  esac
}

binary() {
  case $1 in
    freya|iced) echo "spike/$1/target/release/gvade-spike-$1" ;;
    tauri) echo "spike/tauri/src-tauri/target/release/gvade-spike-tauri" ;;
  esac
}

for t in $labels; do
  echo "== $t: build"
  build "$t" || { echo "$t: build failed"; continue; }
  echo "$t: build seconds $(cat "$out/$t.build-seconds")"
  echo "== $t: measure"
  python3 spike/measure/measure.py --label "$t" --binary "$(binary "$t")" --runs 5 --idle 30 --out "$out" -- "$(binary "$t")"
done
