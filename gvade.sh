#!/usr/bin/env bash
# Starts the ADE window: builds if needed, then runs it. Extra arguments go to gvade.
# cargo runs on the host or inside the gvade-build box, see docs/build.md.
set -euo pipefail
cd "$(dirname "$0")"
exec bash tools/cargo.sh run -p gvade -- "$@"
