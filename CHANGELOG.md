# Changelog

All notable changes to Galivelop ADE are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project follows [Semantic Versioning](https://semver.org/)
(while in `0.x`, a breaking change bumps the minor version). Entries are written in English.

There is no published release yet.

## [Unreleased]

Work for version `0.1` (the shell) lives on the `version/0.1.0` branch and is not on `main` yet.

### Added on `main`

- MIT licence (2026-12-05).

### Added in `version/0.1.0`

- Workspaces: open any git repository, recent list, repos folders, file tree and a read-only file view (T4).
- Workflow card: branch, task, next step, check and open questions read from the workflow's files (T5), and
  answering a question by number from the app (T37).
- ACP client core and the Claude Code adapter (T6).
- Agent sessions: one worktree and branch each, created and cleaned by the app (T7).
- Approvals and guard parity: rules from `.claude/settings.json`, the workflow's guards run for every agent
  action, and a trust gate for repositories (T8).
- Diff view of a session's changes with accept, reject, undo and commit (T9).
- Git basics: status, branches, commit, push and merge through the workflow's scripts (T11).
- Terminal pane: one shell per place (the open session's worktree, else the workspace root), with the GVTerm palette;
  it is ended when its session or the app closes and before its worktree is removed (T10).

## 0.0.0 - 2026-12-04 (untagged)

Design and spike, merged to `main` on this date. No application release and no tag.

### Added

- Domain design: research, questions, glossary, architecture decision records and brand sheet.
- Footprint spike and the stack decision: Rust with Freya ([ADR 0006](docs/adr/0006-rust-and-freya.md)).
- Brand tokens in a format-neutral JSON and the brand check (T3).

[Unreleased]: https://github.com/Zeldris/galivelop-ade/compare/main...version/0.1.0
