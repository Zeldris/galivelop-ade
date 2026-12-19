#!/usr/bin/env bash
# Wrapper of .claude/gw/scripts/merge-branch.sh for a dirty token ledger (study of 2026-12-17, P1).
# The ledger (`metrics.ledger`) is appended to by hooks, so it is almost always modified; a worker branch that also
# changed it makes `git merge` refuse ("local changes would be overwritten"). This puts the local lines aside,
# restores the committed file, runs merge-branch.sh with the same arguments, then appends the lines the merge did
# not already have (the ledger is append-only JSONL). Any other uncommitted change is left to merge-branch.sh.
set -u
root="$(git rev-parse --show-toplevel)" || exit 2
ledger="$(python3 "$root/.claude/gw/scripts/config.py" --root "$root" get metrics.ledger 2>/dev/null)" || ledger=""
ledger="${ledger#./}"
if [ -z "$ledger" ] || git -C "$root" diff --quiet -- "$ledger" 2>/dev/null; then
  exec bash "$root/.claude/gw/scripts/merge-branch.sh" "$@"
fi
saved="$(mktemp)"; trap 'rm -f "$saved"' EXIT
cp "$root/$ledger" "$saved"
git -C "$root" checkout -- "$ledger" || exit 2
bash "$root/.claude/gw/scripts/merge-branch.sh" "$@"; rc=$?
while IFS= read -r line; do
  [ -n "$line" ] && ! grep -qxF -- "$line" "$root/$ledger" && printf '%s\n' "$line" >> "$root/$ledger"
done < "$saved"
echo "merge-agent: local ledger lines put back into $ledger (left uncommitted: the next work commit carries them)" >&2
exit $rc
