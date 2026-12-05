<!-- galivelop-workflow v0.10.1 -->
# Log (hand-off)

> Read it whole at the start of every session. What is not pushed does not exist: commit + push at every stable
> point, with this log updated in the same commit. The workflow never overwrites it once it exists.

## Current state

| Field | Value |
|---|---|
| **Branch** | `t6-acp-core`, cut from `version/0.1.0` (`7f1412e`) with T37's closing commit (`41e8855`) merged in; goes back to `version/0.1.0` by pull request |
| **Phase / task** | `0.1` (shell). T6 (ACP client core and the Claude Code adapter), record `docs/tasks/T6.md`: A1, A2, B and C1 reviewed and merged; C2 (11-13, 15, 16) reviewed, its medium fix done (no `allow` reaches the agent after a cancel), merged at `d19bcb4` (check green); minor findings in pending. Wave close done: observations in pending; C3 (recordings) reviewed, its four minor findings fixed, merged at `6afa4ce` (check green). Q-151…Q-156 answered, all **a**; C4 (Q-152, Q-153) reviewed with no findings, merged at `a700ab7` (check green). Q-157 answered **a**: chunk C5 recorded it (`claude` sends `result` `error_during_execution`, `is_error` true, as assumed); committed on `agent/T6-policy-recording` (worktree `.claude/worktrees/T6-policy-recording`), tests and fmt pass, not reviewed, clippy not confirmed. Compaction budget: 2 |
| **Last stable point** | `version/0.1.0` at `7f1412e` (PR #9); CI on `3c1b6e0` green on Linux and Windows. `main` untouched. `spike/t1-footprint` and its worktree `../galivelop-ade-spike` kept until T16 |
| **Agent language** | Spanish with the person (set in the user-level `~/.claude/gw.json`, `agentLanguage`); repo docs stay in English |
| **Next step** | Merge chunk C5 (Q-157: record `deny` with `interrupt` and no interrupt request, and replay it), close T6, then the three phases of `AGENTS.md` and the pull request to `version/0.1.0`. The person still owes the checks under "Pending outside the tests" in `docs/tasks/T4.md`, `T5.md`, `T6.md` and `T37.md` |
| **Check** | The workflow's scripts plus `bash tools/cargo.sh fmt --all --check`, `clippy … -D warnings` and `test --workspace --locked` (cargo through the `gvade-build` box on the Deck): green |

## For the next release

The workflow install. `main` exists on the remote (`8203216`) and is the default branch. Branch flow (the person, 2026-12-04): work branch → PR → `version/<x.y.z>` → PR → `main`; `pushToProtected` is now `pr`, written in `AGENTS.md` project rules.

## F0 scope (as stated by the person, 2026-12-04)

Light, local-first ADE adapted to Galivelop-workflow: control of everything GitHub offers, local models, APIs and agent
CLIs in our own interface. Research freyaui.dev, wgpu.rs, other useful tools and the person's repos. Styles follow the
shared rules of the repos' `marca.md`, with a specific one for the ADE.

## Done (last 5)

1. 2026-12-05 — T4 done: workspaces merged into `version/0.1.0` (PR #7), first Windows run of the tests green.
2. 2026-12-04 — T3 built: tokens file, generator, generated Rust, brand and contrast tests; Q-65…Q-68 answered as recommended.
3. 2026-12-04 — T1 done: accent accepted (Q-49); Tauri out on idle RAM; Freya and iced under the limit.
4. 2026-12-04 — T1: three shells built and measured on the Deck; figures in `docs/research/footprint.md`; Q-49 (accent on screen) asked.
5. 2026-12-04 — T1: box `gvade-build` created; spike contract, fixtures and measure harness on `spike/t1-footprint`; three shells dealt out.

## Pending

Pending items live in [`docs/records/pending.md`](records/pending.md); add and remove them there.

## Check the state

- Last commits: `git fetch origin <branch> && git log --oneline -5 origin/<branch>`.
- The check: `python3 .claude/gw/scripts/agent-map.py`, `python3 .claude/gw/scripts/ci-local.py --validate`, `python3 .claude/gw/scripts/generated-check.py`, `python3 .claude/gw/scripts/tests-after-main.py`, `python3 .claude/gw/scripts/handoff.py preflight`.
- Workflow set up right: `python3 .claude/gw/scripts/doctor.py`.
- Log state as a new session gets it: `python3 .claude/gw/scripts/recover.py --state`.
