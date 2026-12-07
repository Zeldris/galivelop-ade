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
| **Next step** | Wave 1 (A rules, C Claude part, D trust core) merged at `7467853` (Findings: 12; minors in `docs/records/pending.md`); the wave-close review added chunks A2 and D2 to `docs/tasks/T8.md`. Next: wave 2, A2 (Claude edit paths, root vs worktree rules, "Always" builder) and D2 (gate call, record only what was shown, trust dialog) in parallel worktrees; then E. B and the other agents' parts of C after. Q-214..Q-225 answered as recommended (2026-12-07), written into `docs/tasks/T8.md` (D2 grows with Q-214/216/222/223/224). Wave 2 dealt: A2 done on `agent/T8-a2-rules` (48a52aa, in review), D2a (trust core) running on `agent/T8-d2a-trust`; D2 split into D2a (core) and D2b (dialog, after D2a). Q-226/Q-227 (from A2) wait for the person. The person still owes the checks under "Pending outside the tests" in `docs/tasks/T4.md`, `T5.md`, `T6.md` and `T37.md` |
| **Check** | Full check green on `7467853` (merge-branch, whole wave related tests too), 2026-12-07 |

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
