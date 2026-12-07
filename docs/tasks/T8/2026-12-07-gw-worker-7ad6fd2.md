# 2026-12-07 · gw-worker · pending · T8

<!-- Commit field (third in the heading): `pending` until the work is committed, then the commit sha. -->

## Why

Chunk C, Claude part (done-when 6 and Claude's part of 8). `claude` is launched with `--permission-mode default` and
`--settings` as inline JSON holding `permissions.ask` for `Edit`, `Write`, `MultiEdit`, `NotebookEdit` and `Bash`
(`crates/gvade-core/src/agent/claude.rs`). `TodoWrite`, `TaskCreate`, `TaskGet`, `TaskList` and `TaskUpdate` are
answered allow by the adapter without reaching the policy (`claude/permissions.rs`). A `system` line whose
`permissionMode` differs from the last one becomes an ACP `CurrentModeUpdate`; for `acceptEdits`,
`bypassPermissions` and `auto` its `_meta` carries a warning under `AUTO_APPROVE_WARNING`, read with
`permission::auto_approve_warning` (chunk E shows it).

## Alternatives

- `--settings` as a temp file: the research shows inline JSON is accepted (`--settings '{"disableAllHooks":true}'`),
  so there is no file to own and clean up. A Windows `.cmd` shim receives the JSON through Rust's batch quoting:
  unchecked on Windows.
- A new `AgentEvent::Warning` variant: needs `agent.rs` and every match in `crates/gvade`; the ACP mode update with
  `_meta` needs neither and also tells the mode itself.
- `Task` (the subagent tool) is not in the unasked list: only the task-list tools Q-212 names.

## Changed because

Where `claude` reports a mode change after `init` is assumed to be `system/status.permissionMode` (Agent SDK
`SDKStatusMessage`); no recording shows one yet, so the tests use hand-made lines.
