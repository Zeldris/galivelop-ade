<!-- galivelop-workflow v0.10.1 -->
# Log (hand-off)

> Read it whole at the start of every session. What is not pushed does not exist: commit + push at every stable
> point, with this log updated in the same commit. The workflow never overwrites it once it exists.

## Current state

| Field | Value |
|---|---|
| **Branch** | `t7-sessions`, cut from `version/0.1.0` (`7a25f48`) with `main` (`34a8c6d`) merged in; goes back to `version/0.1.0` by pull request |
| **Phase / task** | `0.1` (shell). T6 done and in `version/0.1.0` (PR #1). T7 (agent sessions), record `docs/tasks/T7.md`, decisions Q-174 to Q-202, research `docs/research/t7-sessions.md`: A1-B, C1-C4b2 built, reviewed, fixes done (minors in pending); C4b2 = ask-before-close (`Model::request_close`/`confirm_close`/`cancel_close`), workspace only, app exit not hooked (see pending); D1 (cleanup list, read only: `Model::open_cleanup`, `views/cleanup.rs`) done; D2a (Remove and forced Remove of ended rows: `Model::remove_session`/`confirm_removal`/`escape_cleanup`) done and reviewed (4 minors in pending, none fixed); D2b (Forget of a row whose worktree is gone: `Model::forget_session`, record only; Unlock of a stale `gvade` lock off the UI thread: `Model::unlock_stale_lock`, pid asked again before unlocking, ticket drops stale answers) done, reviewed, fixes in (a stale lock is judged with pid reuse, `sessions::lock_holder_running`; 2 minors to pending); the git worktree entry of a forgotten row is not dropped (core's `forget_entry` is private, question to the person). Compaction budget: 2; D1 review fixes done (view follows the active workspace, list scrolls, digit keys inert under a dialog) |
| **Last stable point** | `version/0.1.0` at `7a25f48` (PR #1), CI green on Linux and Windows. `main` at `34a8c6d` (PR #2: MIT licence, CI green). `spike/t1-footprint` and its worktree `../galivelop-ade-spike` kept until T16 |
| **Agent language** | Spanish with the person (set in the user-level `~/.claude/gw.json`, `agentLanguage`); repo docs stay in English |
| **Next step** | Build T7 with `gw-orchestrate-dealer` (session Sonnet medium): review of chunk D2b (running, Opus), then the Forget git-entry follow-up once the person answers Q-203 in `docs/questions.md`, then app-exit wiring, each reviewed; C needs `start_session` off the UI thread (see the chunk table of `docs/tasks/T7.md`). Repository public since 2026-12-05 (Q-170 a); the earlier one is `galivelop-ade-private`, and its PR numbers go up to #10. The person still owes the checks under "Pending outside the tests" in `docs/tasks/T4.md`, `T5.md`, `T6.md` and `T37.md` |
| **Check** | The workflow's scripts plus `bash tools/cargo.sh fmt --all --check`, `clippy … -D warnings` and `test --workspace --locked` (cargo through the `gvade-build` box on the Deck): green |

## For the next release

The workflow install. `main` exists on the remote (`8203216`) and is the default branch. Branch flow (the person, 2026-12-04): work branch → PR → `version/<x.y.z>` → PR → `main`; `pushToProtected` is now `pr`, written in `AGENTS.md` project rules.

## F0 scope (as stated by the person, 2026-12-04)

Light, local-first ADE adapted to Galivelop-workflow: control of everything GitHub offers, local models, APIs and agent
CLIs in our own interface. Research freyaui.dev, wgpu.rs, other useful tools and the person's repos. Styles follow the
shared rules of the repos' `marca.md`, with a specific one for the ADE.

## Done (last 5)

1. 2026-12-05 — T6 done and merged into `version/0.1.0` (PR #1): ACP client core and the Claude Code adapter, with recorded sessions of claude replayed in tests. MIT licence on `main` (PR #2).
2. 2026-12-05 — T4 done: workspaces merged into `version/0.1.0` (PR #7), first Windows run of the tests green.
3. 2026-12-04 — T3 built: tokens file, generator, generated Rust, brand and contrast tests; Q-65…Q-68 answered as recommended.
4. 2026-12-04 — T1 done: accent accepted (Q-49); Tauri out on idle RAM; Freya and iced under the limit.
5. 2026-12-04 — T1: three shells built and measured on the Deck; figures in `docs/research/footprint.md`; Q-49 (accent on screen) asked.

## Pending

Pending items live in [`docs/records/pending.md`](records/pending.md); add and remove them there.

## Check the state

- Last commits: `git fetch origin <branch> && git log --oneline -5 origin/<branch>`.
- The check: `python3 .claude/gw/scripts/agent-map.py`, `python3 .claude/gw/scripts/ci-local.py --validate`, `python3 .claude/gw/scripts/generated-check.py`, `python3 .claude/gw/scripts/tests-after-main.py`, `python3 .claude/gw/scripts/handoff.py preflight`.
- Workflow set up right: `python3 .claude/gw/scripts/doctor.py`.
- Log state as a new session gets it: `python3 .claude/gw/scripts/recover.py --state`.
