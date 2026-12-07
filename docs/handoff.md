<!-- galivelop-workflow v0.10.1 -->
# Log (hand-off)

> Read it whole at the start of every session. What is not pushed does not exist: commit + push at every stable
> point, with this log updated in the same commit. The workflow never overwrites it once it exists.

## Current state

| Field | Value |
|---|---|
| **Branch** | `t8-approvals`, from `version/0.1.0` (`752a7c2`) plus the T7 log commit (`3d45d3c`); `t7-sessions` is merged and can be deleted |
| **Phase / task** | `0.1` (shell). T8 (approvals and guard parity) designed in `docs/tasks/T8.md` (Q-207..Q-213); building: wave 1 (A, C Claude part, D core) merged. T4, T5, T6, T7 and T37 done and in `version/0.1.0`. Compaction budget: 2 |
| **Last stable point** | `version/0.1.0` at `752a7c2` (PR #3, T7), CI green on Linux and Windows. `main` at `34a8c6d` (PR #2: MIT licence, CI green). `spike/t1-footprint` and its worktree `../galivelop-ade-spike` kept until T16 |
| **Agent language** | Spanish with the person (set in the user-level `~/.claude/gw.json`, `agentLanguage`); repo docs stay in English |
| **Next step** | T8 wave 2: A2, D2a, D2b, E1, E2a (Always + rule notices, `1197073`) and E2b (auto-approve warning incl. the session/new mode, `60df6af`) done. Q-231 → chunk B, Q-232 → chunk E3. E3 (Q-232 + Q-235, changed workspace settings skipped and allow rules off until re-trusted) merged at `ab8dd59`. Chunk B1 (core guard runner, `approval::Guards`) done on this branch at `22db32f`, under review; Q-236 (regex crate) and Q-237 (hooks from `settings.local.json`) open for the person. Next: chunk B2 (wire the guards into `gvade`: run off the reading thread after the rules, also after an allow rule matches (Q-231), not for Claude, transcript lines "denied by guard `<name>`: …"), then the other agents' parts of C. Minors in `docs/records/pending.md`. The person still owes the checks under "Pending outside the tests" in `docs/tasks/T4.md`, `T5.md`, `T6.md`, `T37.md` and `T8.md` |
| **Check** | Full check green on `ab8dd59` (E3 merge, `check.sh`); CI green on `104b296` after rerunning a flaky T7 test (logged in pending), 2026-12-07 |

## For the next release

The workflow install. `main` exists on the remote (`8203216`) and is the default branch. Branch flow (the person, 2026-12-04): work branch → PR → `version/<x.y.z>` → PR → `main`; `pushToProtected` is now `pr`, written in `AGENTS.md` project rules.

## F0 scope (as stated by the person, 2026-12-04)

Light, local-first ADE adapted to Galivelop-workflow: control of everything GitHub offers, local models, APIs and agent
CLIs in our own interface. Research freyaui.dev, wgpu.rs, other useful tools and the person's repos. Styles follow the
shared rules of the repos' `marca.md`, with a specific one for the ADE.

## Done (last 5)

1. 2026-12-07 — T8 D2b: trust dialog in gvade and the gate at session start, over the root's and the session worktree's files (Q-230 a), checked again after trust; review fixes in (Findings 2 + 1)
2. 2026-12-06 — T7 D2b: Forget of a gone row and Unlock of a stale gvade lock off the UI thread (pid asked again, pid reuse judged by sessions::lock_holder_running), reviewed, fixes in; D1 review fixes (view follows the active workspace, list scrolls, digit keys inert under a dialog)
3. 2026-12-05 — T6 done and merged into `version/0.1.0` (PR #1): ACP client core and the Claude Code adapter, with recorded sessions of claude replayed in tests. MIT licence on `main` (PR #2).
4. 2026-12-05 — T4 done: workspaces merged into `version/0.1.0` (PR #7), first Windows run of the tests green.
5. 2026-12-04 — T3 built: tokens file, generator, generated Rust, brand and contrast tests; Q-65…Q-68 answered as recommended.

## Pending

Pending items live in [`docs/records/pending.md`](records/pending.md); add and remove them there.

## Check the state

- Last commits: `git fetch origin <branch> && git log --oneline -5 origin/<branch>`.
- The check: `python3 .claude/gw/scripts/agent-map.py`, `python3 .claude/gw/scripts/ci-local.py --validate`, `python3 .claude/gw/scripts/generated-check.py`, `python3 .claude/gw/scripts/tests-after-main.py`, `python3 .claude/gw/scripts/handoff.py preflight`.
- Workflow set up right: `python3 .claude/gw/scripts/doctor.py`.
- Log state as a new session gets it: `python3 .claude/gw/scripts/recover.py --state`.
