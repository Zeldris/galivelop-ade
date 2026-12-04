# ACP is the one agent model

The ADE talks to every agent through one internal model, the Agent Client Protocol (ACP), instead of one integration per
CLI. About fifty agents already speak ACP; Claude Code, Codex and `gvc` that do not (or not fully) get a thin adapter that
maps their native stream (Claude Code `stream-json`, Codex app-server) to it. Chosen so a new agent costs an adapter, not
a new panel set, and so sessions, approvals and diffs look the same whatever agent runs them.

## Considered Options

- One integration per CLI: richer per-agent features, but every agent multiplies the UI work.
- Terminal only (run the CLI in a pane): no approvals, diffs or spend in the ADE's own views.
