<!-- galivelop-workflow v0.10.1 -->
# Log (hand-off)

> Read it whole at the start of every session. What is not pushed does not exist: commit + push at every stable
> point, with this log updated in the same commit. The workflow never overwrites it once it exists.

## Current state

| Field | Value |
|---|---|
| **Branch** | `t6-acp-core`, cut from `version/0.1.0` (`7f1412e`) with T37's closing commit (`41e8855`) merged in; goes back to `version/0.1.0` by pull request |
| **Phase / task** | `0.1` (shell). T6 (ACP client core and the Claude Code adapter), record `docs/tasks/T6.md`: A1 (done-when 1-4) reviewed and merged (two minor findings in pending); A2 (5-6) reviewed, its two medium fixes done (`Spend.cost` is the session's running total), merged at `079869a` (one observation in pending); B (14) reviewed and merged (two minor findings in pending); C1 (7-10) reviewed, its two medium fixes done (bounded `Write` read; the forced close kills the process group), merged at `4926c43`; C2 (11-13, 15, 16) pending. Q-148…Q-150 open. Q-147 answered: a. Compaction budget: 2 |
| **Last stable point** | `version/0.1.0` at `7f1412e` (PR #9); CI on `3c1b6e0` green on Linux and Windows. `main` untouched. `spike/t1-footprint` and its worktree `../galivelop-ade-spike` kept until T16 |
| **Agent language** | Spanish with the person (set in the user-level `~/.claude/gw.json`, `agentLanguage`); repo docs stay in English |
| **Next step** | Deal chunk C2 (done-when 11-13, 15, 16) once Q-150 is answered; brief it with the C1 review's seams (a `can_use_tool` for `TodoWrite` names no announced `tool_call`: send it with an inline `ToolCallUpdate`; `claude_real` keeps `CLAUDECODE`/`CLAUDE_CODE_*` inside a Claude Code terminal; remove the fake's arm that skips `control_response` and match the interrupt's `request_id`) and with `crates/gvade-core/tests/fixtures/claude/README.md`, pass `result.total_cost_usd` unchanged as a USD cost (repeat the last one if a turn brings none) and share `AcpAgent`'s folder checks through `agent.rs`. The person still owes the checks under "Pending outside the tests" in `docs/tasks/T4.md`, `T5.md` and `T37.md` |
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
