#!/usr/bin/env bash
# Runs cargo: on the host when it has one, otherwise inside the gvade-build distrobox box.
set -euo pipefail

if command -v cargo >/dev/null 2>&1; then
    exec cargo "$@"
fi

if command -v distrobox >/dev/null 2>&1 && distrobox list 2>/dev/null | grep -qE '\|[[:space:]]*gvade-build[[:space:]]*\|'; then
    quoted=$(printf '%q ' "$@")
    exec distrobox enter gvade-build -- bash -lc "cd $(printf '%q' "$PWD") && cargo ${quoted}"
fi

echo "cargo is missing: install Rust or set up the gvade-build box, see docs/build.md" >&2
exit 1
