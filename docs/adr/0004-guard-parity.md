# Every agent obeys the workflow guards

The ADE runs Galivelop-workflow's guards (the checks Claude Code runs as hooks: review mark before `main`, no private
data, log with the work, permissions) for every agent it drives, not only for Claude Code. The base approval rules
come from the permissions in `.claude/settings.json`, with the ADE's additions in the repo manifest and personal
overrides in the app data folder. Without this, any agent other than Claude Code would bypass the workflow the ADE is
built for.

## Consequences

- A guard the workflow adds must be reachable by the ADE, not only by Claude Code's hook runner.
- An agent that cannot be stopped before an action (no approval point) runs with the workspace read-only.
