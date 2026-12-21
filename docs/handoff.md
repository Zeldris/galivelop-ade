<!-- galivelop-workflow v0.11.0 -->
# Log (hand-off)

> Read it whole at the start of every session. What is not pushed does not exist: commit + push at every stable
> point, with this log updated in the same commit. The workflow never overwrites it once it exists.

## Current state

| Field | Value |
|---|---|
| **Branch** | `claude/v020-next`, cut from `version/0.2.0` at `41987b4` (PR #23) |
| **Phase / task** | `0.1` (shell) **closed**: `version/0.1.0` merged into `main` 2026-12-21 (PR #22, CI green, on the person's "si"). T4-T16, T37 and T49 done. The person owes the "Pending outside the tests" checks of T4-T6, T37, T8-T12 and P4. Compaction budget: 2 |
| **Last stable point** | `main` at `3192b62` (PR #22, `version/0.1.0` → `main`, 2026-12-21), CI green on Linux and Windows. Review mark `d8a114c`, retro `records/retro-2026-12-20-v010-close.md` approved. `spike/t1-footprint` and its worktree `../galivelop-ade-spike` kept until T16 |
| **Agent language** | Spanish with the person (set in the user-level `~/.claude/gw.json`, `agentLanguage`); repo docs stay in English |
| **Next step** | T48 merged into `version/0.2.0` (PR #23, `41987b4`, CI green on Linux and Windows, on the person's "confirmo", 2026-12-21). Asked the person which 0.2 task comes next (Q-333, recommended T20 plus the gvc ACP request for T17) Q-333 answered "a": T20 in progress (`docs/tasks/T20.md`), request `P-053t31` sent for the `gvc` ACP mode (T17). Request P-enf5n8 (AppImages in one folder) accepted (Q-334), noted in T32 and delivered (`eeb9095`). Still pending: the person's look at the Spanish interface (T15), Node 24 actions (T16), P-tj55jk. T20 core probe done (`crates/gvade-core/src/providers.rs`, fake-server tests); T20 providers view done (header "Models" mark, `crates/gvade/src/views/providers_dialog.rs`, `tests/providers_view.rs`); next, review T20. |
| **Check** | CI green on PR #23 (`3ed8bc6`, Linux and Windows), 2026-12-21 |

## For the next release

The workflow install. `main` exists on the remote (`8203216`) and is the default branch. Branch flow (the person, 2026-12-04): work branch → PR → `version/<x.y.z>` → PR → `main`; `pushToProtected` is now `pr`, written in `AGENTS.md` project rules.

## F0 scope (as stated by the person, 2026-12-04)

Light, local-first ADE adapted to Galivelop-workflow: control of everything GitHub offers, local models, APIs and agent
CLIs in our own interface. Research freyaui.dev, wgpu.rs, other useful tools and the person's repos. Styles follow the
shared rules of the repos' `marca.md`, with a specific one for the ADE.

## Done (last 5)

1. 2026-12-20 — T16 (2026-12-20): release.yml on v* tags (draft, Linux + Windows + SHA256SUMS), no-telemetry test, tools/measure.py; rc run green, idle PSS 41.60 MB, binary 34.31 MB; block review with no serious/medium findings
2. 2026-12-08 — T8 merged into version/0.1.0 by PR #4 (6e65d95), CI green on Linux and Windows after three Windows fixes (displayed paths and 8.3 temp names, the Always rule keeps the call's case, a bare drive is the filesystem root)
3. 2026-12-08 — T8 wave 2: chunk C (d2e8560), Q-237 (afc23b6), review fixes merged at d20d8bf (Findings: 2); Q-238 both opencode config forms merged at 86653d0 (real-agent check in pending). Workflow updated 0.10.1 → 0.10.2 on t8-approvals (Q-239..Q-242: upstream templates, duplicate review-before-main entry removed, core.hooksPath relative)
4. 2026-12-07 — Chunk B2: guards wired into the gvade approval policy (off the reader, after the rules, not for Claude)
5. 2026-12-07 — T8 wave 2: A2, D2a, D2b, E1, E2a (`1197073`), E2b (`60df6af`), E3 (Q-232 + Q-235, merged at `ab8dd59`); chunk B1 (core guard runner, `approval::Guards`, `22db32f`) reviewed and its 4 findings fixed (process group kill, pipes joined against the deadline, Git Bash on Windows, typed `GuardResult::NotChecked`)

## Pending

Pending items live in [`docs/records/pending.md`](records/pending.md); add and remove them there.

## Check the state

- Last commits: `git fetch origin <branch> && git log --oneline -5 origin/<branch>`.
- The check: `python3 .claude/gw/scripts/agent-map.py`, `python3 .claude/gw/scripts/ci-local.py --validate`, `python3 .claude/gw/scripts/generated-check.py`, `python3 .claude/gw/scripts/tests-after-main.py`, `python3 .claude/gw/scripts/handoff.py preflight`.
- Workflow set up right: `python3 .claude/gw/scripts/doctor.py`.
- Log state as a new session gets it: `python3 .claude/gw/scripts/recover.py --state`.
