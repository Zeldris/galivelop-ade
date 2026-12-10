<!-- galivelop-workflow v0.10.2 -->
# Log (hand-off)

> Read it whole at the start of every session. What is not pushed does not exist: commit + push at every stable
> point, with this log updated in the same commit. The workflow never overwrites it once it exists.

## Current state

| Field | Value |
|---|---|
| **Branch** | `t9-diff`, from `version/0.1.0` (`6e65d95`) plus the T8 log commit. `t8-approvals` and `t7-sessions` can be deleted |
| **Phase / task** | `0.1` (shell). T4, T5, T6, T7, T8 and T37 done and in `version/0.1.0`. In progress: T9 (diff view of a session's changes), design closed: Q-250 to Q-256 as recommended, record `docs/tasks/T9.md` with chunks A1-A3, B1-B2; syntax highlighting moved to the new T42. Compaction budget: 2 |
| **Last stable point** | `version/0.1.0` at `6e65d95` (PR #4, T8), CI green on Linux and Windows. `main` at `34a8c6d` (PR #2: MIT licence, CI green). `spike/t1-footprint` and its worktree `../galivelop-ade-spike` kept until T16 |
| **Agent language** | Spanish with the person (set in the user-level `~/.claude/gw.json`, `agentLanguage`); repo docs stay in English |
| **Next step** | T9 A1-A3, B1 and B2a merged, each after its review (minors in `docs/records/pending.md`); `main` merged into `t9-diff` (`6f409a1`, CI green). The conventional prefill stays literally `type(T9): ` (the person, 2026-12-10). Review notes of A2 and B2a copied into `pending.md`. B2b-1 (commit box) and B2b-2 (cleanup-view entry) reviewed and merged (minors in `pending.md`). The wave-closing review found nothing missing in done-when 1-13. Next: the three phases before the pull request of `t9-diff` to `version/0.1.0` (phase 1 only on what the chunk reviews did not cover). Inbox request `P-pqw2yy` delivered at `06ebb8f`; galivelop-runtime closes it. Workflow request `P-zw43bv` open in `gw`. T8 left a security-relevant minor for T41 (`rule::resolve`). The person still owes the checks under "Pending outside the tests" in `docs/tasks/T4.md`, `T5.md`, `T6.md`, `T37.md`, `T8.md` and `T9.md` |
| **Check** | PR #4 CI green on `b4c9969` (check, versions, windows), 2026-12-08 |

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
