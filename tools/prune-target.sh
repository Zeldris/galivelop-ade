#!/usr/bin/env bash
# Prune what grows without bound in target/ (T16 retro P1): the pre-push target and the
# build-script dirs of the workspace crates older than today. Run it at each task close.
# Usage: bash tools/prune-target.sh [target-dir]   (default: <repo>/target)
set -euo pipefail
root="$(git rev-parse --show-toplevel)"
target="${1:-$root/target}"
[ -d "$target" ] || { echo "prune-target: no $target, nothing to do"; exit 0; }
before="$(du -sh "$target" | cut -f1)"
rm -rf "$target/pre-push"
today="$(date +%F)"
for crate in gvade gvade-core; do
  dir="$target/debug/build/$crate"
  [ -d "$dir" ] || continue
  find "$dir" -mindepth 1 -maxdepth 1 -type d ! -newermt "$today" -exec rm -rf {} +
done
echo "prune-target: $target $before -> $(du -sh "$target" | cut -f1)"
