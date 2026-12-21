#!/usr/bin/env bash
# Runs cargo: on the host when it has cargo and a C linker (cc), otherwise inside the gvade-build distrobox box.
# A test run gets its own TMPDIR under ~/.cache, removed on exit: /tmp has a per-user quota shared with other sessions.
# In the pre-push worktree it builds in target/pre-push of the main checkout: a build going on there cannot mix binaries.
set -euo pipefail

own_tmp=
if [ "${1:-}" = test ]; then
    mkdir -p "$HOME/.cache"
    own_tmp=$(mktemp -d "$HOME/.cache/gvade-test.XXXXXX")
    trap 'rm -rf "$own_tmp"' EXIT
    export TMPDIR="$own_tmp"
fi

top=$(git rev-parse --show-toplevel 2>/dev/null || true)
case "$top" in
*/gw-pre-push-wt-*/wt.*.d)
    common=$(git rev-parse --path-format=absolute --git-common-dir)
    export CARGO_TARGET_DIR="$(dirname "$common")/target/pre-push"
    ;;
esac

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

# The list is read whole first: piped into `grep -q`, a box listed before others kills `distrobox list` with SIGPIPE
# and pipefail turns the match into a miss.
boxes=
if command -v distrobox >/dev/null 2>&1; then
    boxes=$(distrobox list 2>/dev/null || true)
fi

if grep -qE '\|[[:space:]]*gvade-build[[:space:]]*\|' <<<"$boxes"; then
    quoted=$(printf '%q ' "$@")
    # The box does not inherit these variables from here.
    vars=${own_tmp:+"export TMPDIR=$(printf '%q' "$own_tmp") && "}
    vars+=${CARGO_TARGET_DIR:+"export CARGO_TARGET_DIR=$(printf '%q' "$CARGO_TARGET_DIR") && "}
    run distrobox enter gvade-build -- bash -lc "${vars}cd $(printf '%q' "$PWD") && cargo ${quoted}"
fi

if command -v cargo >/dev/null 2>&1; then
    run cargo "$@"
fi

echo "cargo is missing: install Rust or set up the gvade-build box, see docs/build.md" >&2
exit 1
