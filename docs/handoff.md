<!-- galivelop-workflow v0.11.0 -->
# Log (hand-off)

> Read it whole at the start of every session. What is not pushed does not exist: commit + push at every stable
> point, with this log updated in the same commit. The workflow never overwrites it once it exists.

## Current state

| Field | Value |
|---|---|
| **Branch** | `claude/t16`, from `version/0.1.0` at `66e5667`, goes back by PR into `version/0.1.0` |
| **Phase / task** | `0.1` (shell). T4-T15 and T37 done (T15 merged 2026-12-20, PR #18). Process study done ([record](records/study-process-2026-12-17.md)); `0.1` now closes after **T13-T16**: T32, T33, T34, T35 and T42 moved out (roadmap, 2026-12-17). The person owes the "Pending outside the tests" checks of T4-T6, T37, T8-T12 and P4. Compaction budget: 2 |
| **Last stable point** | `version/0.1.0` at `3852547` (PR #19, T16 releases and the `0.1` retro, merged 2026-12-20 on the person's "fusiona con ci en verde"), CI green on `678fb55`. `main` at `34a8c6d`. `spike/t1-footprint` and its worktree `../galivelop-ade-spike` kept until T16 |
| **Agent language** | Spanish with the person (set in the user-level `~/.claude/gw.json`, `agentLanguage`); repo docs stay in English |
| **Next step** | T16 done-when 1-5 met and block-reviewed (`4e4ff1c`, CI green on `92f49b6`; [record](tasks/T16.md)). 2026-12-20: `target/` pruned (68 → 7.9 GB, Q-327, P-1wrxaf), `gw-opt-tokens` done and applied, [retro](records/retro-2026-12-20-t16.md) approved and applied (`tools/prune-target.sh`, sweep T49, questions with a recommendation accepted by default). PR #19 merged. Next: all `0.1` tasks (T13-T16) are in `version/0.1.0`; the person decided (2026-12-20) that `version/0.1.0` goes to `main` after sweep T49 (then T48), with the three phases on its diff. P-1wrxaf delivered (`3b878c7`). Next: sweep T49 on a new branch from `version/0.1.0`. The person still owes a look at the Spanish interface (T15). After `0.1`: sweeps T48 and T49, Node 24 actions (T16 pending). T47 not started. Waiting: P-tj55jk. |
| **Check** | CI green on PR #10 (`b401413`, Linux and Windows), the tree now in `version/0.1.0`, 2026-12-16 |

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
