#!/usr/bin/env bash
# Runs cargo: on the host when it has cargo and a C linker (cc), otherwise inside the gvade-build distrobox box.
# A test run gets its own TMPDIR under ~/.cache, removed on exit: /tmp has a per-user quota shared with other sessions.
set -euo pipefail

own_tmp=
if [ "${1:-}" = test ]; then
    mkdir -p "$HOME/.cache"
    own_tmp=$(mktemp -d "$HOME/.cache/gvade-test.XXXXXX")
    trap 'rm -rf "$own_tmp"' EXIT
    export TMPDIR="$own_tmp"
fi

# Becomes the command, unless there is a folder to remove after it.
run() {
    if [ -z "$own_tmp" ]; then
        exec "$@"
    fi
    "$@"
    exit
}

# The host cargo needs a C linker to build; without one (SteamOS) the box is used, and the host cargo only as a last try.
if command -v cargo >/dev/null 2>&1 && command -v cc >/dev/null 2>&1; then
    run cargo "$@"
fi

if command -v distrobox >/dev/null 2>&1 && distrobox list 2>/dev/null | grep -qE '\|[[:space:]]*gvade-build[[:space:]]*\|'; then
    quoted=$(printf '%q ' "$@")
    # The box does not inherit TMPDIR from here.
    tmp=${own_tmp:+"export TMPDIR=$(printf '%q' "$own_tmp") && "}
    run distrobox enter gvade-build -- bash -lc "${tmp}cd $(printf '%q' "$PWD") && cargo ${quoted}"
fi

if command -v cargo >/dev/null 2>&1; then
    run cargo "$@"
fi

echo "cargo is missing: install Rust or set up the gvade-build box, see docs/build.md" >&2
exit 1
