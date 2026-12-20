# 2026-12-06 · gvade-worker · pending · T7

<!-- Commit field (third in the heading): `pending` until the work is committed, then the commit sha. -->

## Why

Chunk A2a of T7 (done-when 5 and 6): lock a running session's worktree with a reason naming the gvade pid and the
session, offer stale locks as data, and keep session records in the app state file (`gvade.recent/2`, reading `/1`).

## Alternatives

Pid liveness without a new crate: `/proc` where it exists, `kill -0` elsewhere on Unix, `tasklist` on Windows;
an unknown answer counts as running so a lock is never called stale on a guess. `stale_locks` takes the liveness
check as a closure, so tests need no real process. Sessions that were not ended are ended by
`AppState::end_unfinished_sessions(now)`, which the start-up code (not here) must call after `load`.

## Changed because

A corrupt record sets the whole file aside, as a corrupt recent entry already did. Times are kept to the second,
as the recent list's. The module is split into `session/lock.rs` and `session/record.rs`.
