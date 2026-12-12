# Git operations go through the workflow's scripts, behind the trust gate, with hard rules

In a repo that uses Galivelop-workflow, the ADE pushes, merges a session and brings in the protected branch through
the workflow's own scripts (`push.sh`, `merge-branch.sh`, `merge-main.py`, `check.sh`) instead of calling git for
them, so the ADE keeps the guarantees the workflow already gives an agent in a terminal: a push confirmed against the
remote, the check run on a merge, the metrics ledger kept. Repos without the workflow get plain git under the same
rules. Every git operation that can run repo code (hooks through a tracked `core.hooksPath`, the scripts themselves)
needs the workspace trusted through T8's gate; an untrusted workspace is read-only. The ADE never offers force push,
`--no-verify`, rebase, `reset --hard`, `branch -D` or stash, and never pushes a workflow repo's protected branch: that
goes by pull request (T12). A missing interpreter (bash or python) refuses the workflow operation, naming it, instead
of falling back to plain git (Q-261 to Q-264, Q-278, Q-282, T11).

## Considered options

- **Plain git everywhere, the ADE re-implementing what the scripts do.** Rejected: two implementations of the same
  rules drift apart, and the workflow's hooks would still judge every push.
- **Shelling out to whatever the person types (a terminal).** That is T10's terminal pane; the ADE's own buttons
  promise only what these rules allow.

## Consequences

- Windows needs Git for Windows' bash and a Python launcher for the workflow operations; plain git operations do not.
- A merge whose check fails stays merged, as `merge-branch.sh` leaves it; the ADE undoes it only with
  `git reset --keep HEAD^1`, while HEAD is that merge and unpushed (Q-283).
