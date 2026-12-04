# One agent session per worktree and branch

Each agent session works in its own git worktree on its own branch, which the ADE creates; sessions never share a
checkout. This lets several sessions run at once without touching each other's files and matches the workflow's
rule of one branch per session. An ended session keeps its worktree and branch until the branch is merged or the
person discards it; a cleanup view lists them.
