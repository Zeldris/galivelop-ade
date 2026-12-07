<!-- galivelop-workflow v0.10.1 -->
# Log (hand-off)

> Read it whole at the start of every session. What is not pushed does not exist: commit + push at every stable
> point, with this log updated in the same commit. The workflow never overwrites it once it exists.

## Current state

| Field | Value |
|---|---|
| **Branch** | `t8-approvals`, from `version/0.1.0` (`752a7c2`) plus the T7 log commit (`3d45d3c`); `t7-sessions` is merged and can be deleted |
| **Phase / task** | `0.1` (shell). T8 (approvals and guard parity) designed in `docs/tasks/T8.md` (Q-207..Q-213); building: wave 1 (A rules, C Claude part, D trust core) dealt to three `gw-worker` worktrees (`agent/T8-rules`, `agent/T8-claude-asks`, `agent/T8-trust`) from `34af0aa`. T4, T5, T6, T7 and T37 done and in `version/0.1.0`. Compaction budget: 2 |
| **Last stable point** | `version/0.1.0` at `752a7c2` (PR #3, T7), CI green on Linux and Windows. `main` at `34a8c6d` (PR #2: MIT licence, CI green). `spike/t1-footprint` and its worktree `../galivelop-ade-spike` kept until T16 |
| **Agent language** | Spanish with the person (set in the user-level `~/.claude/gw.json`, `agentLanguage`); repo docs stay in English |
| **Next step** | Wave 1 returned, committed in its worktrees, not merged: `agent/T8-rules` `e283a7c`, `agent/T8-claude-asks` `22d9a86`, `agent/T8-trust` `8ffcde9`. Reviews done (findings in the session scratchpad `T8-review-{A,C,D}.md`; minors in `docs/records/pending.md`); fixes sent back to each worker (A: 1 serious + 3 medium, Bash deny bypass through subshells and wrappers; C: 4; D: 3), C's pane warning moves to chunk E. Fixes back: C `8f29477`, D `9dba211`, A `17cebcc` (plus a round for `bash -c`/`eval`/`xargs`/`find -exec`, running); questions Q-214..Q-225 wait for the person. Then fix findings, merge the three, D's trust dialog in `gvade` and E (pane wiring); B (guards for ACP agents) and the other agents' parts of C after. The person still owes the checks under "Pending outside the tests" in `docs/tasks/T4.md`, `T5.md`, `T6.md` and `T37.md` |
| **Check** | `agent_transport` rerun alone on 2026-12-07: 19 passed, so the morning's `NotFound` failures were interference from concurrent cargo runs. No code changed since the green CI of `752a7c2` |

## For the next release

The workflow install. `main` exists on the remote (`8203216`) and is the default branch. Branch flow (the person, 2026-12-04): work branch → PR → `version/<x.y.z>` → PR → `main`; `pushToProtected` is now `pr`, written in `AGENTS.md` project rules.

## F0 scope (as stated by the person, 2026-12-04)

Light, local-first ADE adapted to Galivelop-workflow: control of everything GitHub offers, local models, APIs and agent
CLIs in our own interface. Research freyaui.dev, wgpu.rs, other useful tools and the person's repos. Styles follow the
shared rules of the repos' `marca.md`, with a specific one for the ADE.

## Done (last 5)

1. 2026-12-06 — T7 D2b: Forget of a gone row and Unlock of a stale gvade lock off the UI thread (pid asked again, pid reuse judged by sessions::lock_holder_running), reviewed, fixes in; D1 review fixes (view follows the active workspace, list scrolls, digit keys inert under a dialog)
2. 2026-12-05 — T6 done and merged into `version/0.1.0` (PR #1): ACP client core and the Claude Code adapter, with recorded sessions of claude replayed in tests. MIT licence on `main` (PR #2).
3. 2026-12-05 — T4 done: workspaces merged into `version/0.1.0` (PR #7), first Windows run of the tests green.
4. 2026-12-04 — T3 built: tokens file, generator, generated Rust, brand and contrast tests; Q-65…Q-68 answered as recommended.
5. 2026-12-04 — T1 done: accent accepted (Q-49); Tauri out on idle RAM; Freya and iced under the limit.

## Pending

Pending items live in [`docs/records/pending.md`](records/pending.md); add and remove them there.

## Check the state

- Last commits: `git fetch origin <branch> && git log --oneline -5 origin/<branch>`.
- The check: `python3 .claude/gw/scripts/agent-map.py`, `python3 .claude/gw/scripts/ci-local.py --validate`, `python3 .claude/gw/scripts/generated-check.py`, `python3 .claude/gw/scripts/tests-after-main.py`, `python3 .claude/gw/scripts/handoff.py preflight`.
- Workflow set up right: `python3 .claude/gw/scripts/doctor.py`.
- Log state as a new session gets it: `python3 .claude/gw/scripts/recover.py --state`.
