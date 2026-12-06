<!-- galivelop-workflow v0.10.1 -->
# Log (hand-off)

> Read it whole at the start of every session. What is not pushed does not exist: commit + push at every stable
> point, with this log updated in the same commit. The workflow never overwrites it once it exists.

## Current state

| Field | Value |
|---|---|
| **Branch** | `t7-sessions`, cut from `version/0.1.0` (`7a25f48`) with `main` (`34a8c6d`) merged in; goes back to `version/0.1.0` by pull request |
| **Phase / task** | `0.1` (shell). T6 (ACP client core and the Claude Code adapter) done and in `version/0.1.0` (PR #1, Q-173 a). T7 (agent sessions) in design: P1 applied; designed (Q-174 to Q-202, all as recommended; research in `docs/research/t7-sessions.md`): record `docs/tasks/T7.md`; built and reviewed 2026-12-06: A1 (done-when 2-4, session.rs) and B (10-11, adapter contract, ACP table), merged on the branch; A2a (5-6), A2b (7-8) and A2c (9, cleanup) built, reviewed and merged; C1 (sidebar and wiring, done-when 12) built and reviewed (2 findings fixed, minors in pending); C2 (new-session dialog, done-when 13: views/new_session.rs, Ctrl+N and a sidebar entry; the dialog does not focus its name field on open, so Enter works from the dialog itself or from a field the person clicked) built and reviewed (4 findings fixed: core `preview`, preview job, Esc while starting, dialog tied to its workspace; minors in pending); C3, C4 and D pending; glossary terms session base and cleanup view. Compaction budget: 2. Minor findings and observations in pending |
| **Last stable point** | `version/0.1.0` at `7a25f48` (PR #1), CI green on Linux and Windows. `main` at `34a8c6d` (PR #2: MIT licence, CI green). `spike/t1-footprint` and its worktree `../galivelop-ade-spike` kept until T16 |
| **Agent language** | Spanish with the person (set in the user-level `~/.claude/gw.json`, `agentLanguage`); repo docs stay in English |
| **Next step** | Build T7 with `gw-orchestrate-dealer` (session Sonnet medium): chunk C3 (session pane and header), C4, D, each reviewed; C needs `start_session` off the UI thread (see the chunk table of `docs/tasks/T7.md`). Repository public since 2026-12-05 (Q-170 a); the earlier one is `galivelop-ade-private`, and its PR numbers go up to #10. The person still owes the checks under "Pending outside the tests" in `docs/tasks/T4.md`, `T5.md`, `T6.md` and `T37.md` |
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
