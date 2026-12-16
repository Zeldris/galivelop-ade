<!-- galivelop-workflow v0.10.2 -->
# Log (hand-off)

> Read it whole at the start of every session. What is not pushed does not exist: commit + push at every stable
> point, with this log updated in the same commit. The workflow never overwrites it once it exists.

## Current state

| Field | Value |
|---|---|
| **Branch** | `t12-github`, from `version/0.1.0` at `c5c3b4e`. Goes back by PR into `version/0.1.0` |
| **Phase / task** | `0.1` (shell). T4-T11, T37 and T42's sweep done (T10 closed 2026-12-16, machine checks pending). Next in roadmap order: **T12** (GitHub login, pull requests, CI status), design closed 2026-12-16 (Q-306 to Q-322, all as recommended; [record](tasks/T12.md)), A1, A2 done. Compaction budget: 2 |
| **Last stable point** | `version/0.1.0` at `c5c3b4e` (PR #10, T10, merged 2026-12-16 with the person's confirmation), CI green on Linux and Windows. `main` at `34a8c6d` (PR #2: MIT licence, CI green). `spike/t1-footprint` and its worktree `../galivelop-ade-spike` kept until T16 |
| **Agent language** | Spanish with the person (set in the user-level `~/.claude/gw.json`, `agentLanguage`); repo docs stay in English |
| **Next step** | T12 B2 (login dialog and the states without GitHub); B1 done (model state in `crates/gvade/src/github.rs`, refresh and Cancel, CI mark and list in the header; no Pull requests button yet, that is B3); block A reviewed, 6 findings fixed (A1 to A6 done; A1 in `e081d7e`, tests green; open: Q1 `repo_from_origin` uses plain `git` not `GitCli`, Q2 `http://` remotes count as GitHub; both kept as recommended; block review due after A, block already over 1000 lines). Fact checked: `gh auth login --web` prints its one-time code without a terminal (gh 2.103.3, Linux). Its retro compares the review brief's findings with T10's (P2 of T10's [retro](records/retro-2026-12-16-t10.md)). Waiting apart: Petición P-tj55jk (`gw`, sent 2026-12-13): on its Entrega verify, `gvsd close P-tj55jk`, `gw-update`. The person owes the "Pending outside the tests" checks of T4-T6, T37, T8-T11 and P4 (MCP). |
| **Check** | CI green on PR #10 (`b401413`, Linux and Windows), the tree now in `version/0.1.0`, 2026-12-16 |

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
