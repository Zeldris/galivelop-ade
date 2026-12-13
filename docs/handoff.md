<!-- galivelop-workflow v0.10.2 -->
# Log (hand-off)

> Read it whole at the start of every session. What is not pushed does not exist: commit + push at every stable
> point, with this log updated in the same commit. The workflow never overwrites it once it exists.

## Current state

| Field | Value |
|---|---|
| **Branch** | `t11-git`, cut from `origin/version/0.1.0` plus the T9 log commits. `t9-diff`, `t8-approvals` and `t7-sessions` can be deleted |
| **Phase / task** | `0.1` (shell). T4-T9 and T37 done and in `version/0.1.0`. **T11 in progress** (git basics): design round 1 answered (Q-261…Q-273, all as recommended), round 2 answered (Q-274…Q-283, all as recommended); record `docs/tasks/T11.md`, ADR 0007 and three glossary terms written; Q-284 answered as recommended and the record confirmed by the person. Compaction budget: 3 (2 used) |
| **Last stable point** | `version/0.1.0` at `84cdb3c` (PR #6, T9, merged 2026-12-10 with the person's confirmation), CI green on Linux and Windows. `main` at `34a8c6d` (PR #2: MIT licence, CI green). `spike/t1-footprint` and its worktree `../galivelop-ade-spike` kept until T16 |
| **Agent language** | Spanish with the person (set in the user-level `~/.claude/gw.json`, `agentLanguage`); repo docs stay in English |
| **Next step** | T42 (R2 sweep) done on `t42-sweep`, merged in PR #8 into `version/0.1.0` at `3db73f4` on 2026-12-13 with the person's confirmation (CI green, 1 review finding fixed); retro `docs/records/retro-2026-12-13-t42.md` written approved and applied (P1 to the workflow, P2 done, P3 deferred until R1): `another_check` names the stale-lock exit 3, session merge refuses a moved tip, literal pathspecs, no deleted ledger, `--no-show-signature`. Left in `pending.md`: type-changed ledger, `commit_ledger` as a job (B2), `merge-main.py` signature, `merge_made`. R1 checked 2026-12-13: nothing to do (`job.rs` kills the process group, `cancel_kills_the_grandchildren_too` covers it, the strip guard is already 10 s). Next: R4 for Galivelop-workflow. Open: Q-291; the person owes the "Pending outside the tests" checks of T4-T6, T37, T8, T9, T11 and P4 (MCP). |
| **Check** | PR #6 CI green on `d5a9754` (check, versions, windows), 2026-12-10 |

## For the next release

The workflow install. `main` exists on the remote (`8203216`) and is the default branch. Branch flow (the person, 2026-12-04): work branch → PR → `version/<x.y.z>` → PR → `main`; `pushToProtected` is now `pr`, written in `AGENTS.md` project rules.

## F0 scope (as stated by the person, 2026-12-04)

Light, local-first ADE adapted to Galivelop-workflow: control of everything GitHub offers, local models, APIs and agent
CLIs in our own interface. Research freyaui.dev, wgpu.rs, other useful tools and the person's repos. Styles follow the
shared rules of the repos' `marca.md`, with a specific one for the ADE.

## Done (last 5)

1. 2026-12-08 — T8 merged into version/0.1.0 by PR #4 (6e65d95), CI green on Linux and Windows after three Windows fixes (displayed paths and 8.3 temp names, the Always rule keeps the call's case, a bare drive is the filesystem root)
2. 2026-12-08 — T8 wave 2: chunk C (d2e8560), Q-237 (afc23b6), review fixes merged at d20d8bf (Findings: 2); Q-238 both opencode config forms merged at 86653d0 (real-agent check in pending). Workflow updated 0.10.1 → 0.10.2 on t8-approvals (Q-239..Q-242: upstream templates, duplicate review-before-main entry removed, core.hooksPath relative)
3. 2026-12-07 — Chunk B2: guards wired into the gvade approval policy (off the reader, after the rules, not for Claude)
4. 2026-12-07 — T8 wave 2: A2, D2a, D2b, E1, E2a (`1197073`), E2b (`60df6af`), E3 (Q-232 + Q-235, merged at `ab8dd59`); chunk B1 (core guard runner, `approval::Guards`, `22db32f`) reviewed and its 4 findings fixed (process group kill, pipes joined against the deadline, Git Bash on Windows, typed `GuardResult::NotChecked`)
5. 2026-12-07 — T8 D2b: trust dialog in gvade and the gate at session start, over the root's and the session worktree's files (Q-230 a), checked again after trust; review fixes in (Findings 2 + 1)

## Pending

Pending items live in [`docs/records/pending.md`](records/pending.md); add and remove them there.

## Check the state

- Last commits: `git fetch origin <branch> && git log --oneline -5 origin/<branch>`.
- The check: `python3 .claude/gw/scripts/agent-map.py`, `python3 .claude/gw/scripts/ci-local.py --validate`, `python3 .claude/gw/scripts/generated-check.py`, `python3 .claude/gw/scripts/tests-after-main.py`, `python3 .claude/gw/scripts/handoff.py preflight`.
- Workflow set up right: `python3 .claude/gw/scripts/doctor.py`.
- Log state as a new session gets it: `python3 .claude/gw/scripts/recover.py --state`.
