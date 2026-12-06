# 2026-12-06 · gvade-worker · pending · T7

<!-- Commit field (third in the heading): `pending` until the work is committed, then the commit sha. -->

## Why

Chunk A2b of T7 (done-when 7 and 8): the state of a session must follow its agent's events, and closing a workspace
or the app must end the sessions with `close()` after the caller can ask the person when a turn is running.

## Alternatives

- A tracker pure over `AgentEvent` plus a `LiveSession`/`OpenSessions` layer that owns agent, channel and tracker,
  against putting state in `AppState`: the tracker stays testable without git or a record.
- Permission answers are not events (`AgentEvent::Permission` carries no ticket), so the caller tells the tracker
  with `permission_answered()`; counting pending requests keeps needs input until all are answered.
- Q-187, process exit outside a turn: ended when it exited cleanly, was killed (our close) or the system could not
  say; failed when it exited with an error status. Inside a turn always failed. Chosen to never guess a failure.
- A failed turn is failed until the next prompt; a failure is kept when the process ends or the session is closed
  (as `AppState::end_session` already did).

## Changed because

New `session/states.rs` (`StateTracker`), `session/closing.rs` (`LiveSession`, `OpenSessions`, `CloseReport`),
exports in `session.rs`; tests `session_states.rs` (11) and `session_closing.rs` (7). Seen red by mutating the
code (six mutations, each failed at least one test). No new dependency, no async: `try_recv` on the agent's channel.

## Review fixes (Findings: 5)

`pump` unlocks the worktree when the process ends by itself (needs `with_lock_owner`); `prompt` pumps first; needs
input reads the session's `PermissionDesk::pending()` when `with_desk` is given (withdrawn or instantly answered
requests, no stale late answers); `cancel()` and recording the agent's session id in `pump`; `CloseReport.unlock`
keeps the `UnlockOutcome`. Each seen red by mutation. Open: no adapter hands out its desk yet, so chunk C needs an
accessor on `Agent` (or the adapters) to call `with_desk`.
