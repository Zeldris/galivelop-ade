<!-- galivelop-workflow v0.10.1 -->
# Log (hand-off)

> Read it whole at the start of every session. What is not pushed does not exist: commit + push at every stable
> point, with this log updated in the same commit. The workflow never overwrites it once it exists.

## Current state

| Field | Value |
|---|---|
| **Branch** | `t6-acp-core`, cut from `version/0.1.0` (`7f1412e`) with T37's closing commit (`41e8855`) merged in; goes back to `version/0.1.0` by pull request |
| **Phase / task** | `0.1` (shell). T6 (ACP client core and the Claude Code adapter) done, record `docs/tasks/T6.md`: chunks A1-C5 reviewed and merged on `t6-acp-core`; Q-151…Q-157 answered, all **a**. Minor findings and observations in pending. Not yet in `version/0.1.0`. Compaction budget: 2 |
| **Last stable point** | `version/0.1.0` at `7f1412e` (PR #9); CI on `3c1b6e0` green on Linux and Windows. `main` untouched. `spike/t1-footprint` and its worktree `../galivelop-ade-spike` kept until T16 |
| **Agent language** | Spanish with the person (set in the user-level `~/.claude/gw.json`, `agentLanguage`); repo docs stay in English |
| **Next step** | Publish the repository (asked by the person). Done: MIT `LICENSE`; history rewritten (noreply identities, Q-169) into this new repository, still **private**, Actions off; the earlier one is `galivelop-ade-private`, and PR numbers up to #10 are its. Waiting for **Q-170** (express answer) and Q-171. Then: make it public, turn Actions on, reopen the T6 PR (`t6-acp-core` → `version/0.1.0`); merge only with the person's confirmation and green CI. Then T7, clean session, new branch from `version/0.1.0`. The person still owes the checks under "Pending outside the tests" in `docs/tasks/T4.md`, `T5.md`, `T6.md` and `T37.md` |
| **Check** | The workflow's scripts plus `bash tools/cargo.sh fmt --all --check`, `clippy … -D warnings` and `test --workspace --locked` (cargo through the `gvade-build` box on the Deck): green |

## For the next release

The workflow install. `main` exists on the remote (`8203216`) and is the default branch. Branch flow (the person, 2026-12-04): work branch → PR → `version/<x.y.z>` → PR → `main`; `pushToProtected` is now `pr`, written in `AGENTS.md` project rules.

## F0 scope (as stated by the person, 2026-12-04)

Light, local-first ADE adapted to Galivelop-workflow: control of everything GitHub offers, local models, APIs and agent
CLIs in our own interface. Research freyaui.dev, wgpu.rs, other useful tools and the person's repos. Styles follow the
shared rules of the repos' `marca.md`, with a specific one for the ADE.

## Done (last 5)

1. 2026-12-05 — T6 done: ACP client core and the Claude Code adapter, with recorded sessions of claude replayed in tests (on `t6-acp-core`, pull request pending).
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
