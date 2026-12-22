<!-- galivelop-workflow v0.11.0 -->
# Log (hand-off)

> Read it whole at the start of every session. What is not pushed does not exist: commit + push at every stable
> point, with this log updated in the same commit. The workflow never overwrites it once it exists.

## Current state

| Field | Value |
|---|---|
| **Branch** | `claude/v020-next`, cut from `version/0.2.0` at `41987b4` (PR #23) |
| **Phase / task** | `0.1` (shell) **closed**: `version/0.1.0` merged into `main` 2026-12-21 (PR #22, CI green, on the person's "si"). T4-T16, T37 and T49 done. The person owes the "Pending outside the tests" checks of T4-T6, T37, T8-T12 and P4. **T44 in progress** (state writes and agent stdin off the UI thread, `docs/tasks/T44.md`): Q-342 to Q-347 answered 2026-12-22, each as recommended; chunk 2 (state writer) merged at `c590fae`; chunk 1 (send queue) merged at `63f329f`, CI green on Linux at `aa2972d`; chunk 3a (the core tells of a prompt not written and of a failed write) merged at `61a77be`, full check green locally. Compaction budget: 2 |
| **Last stable point** | `main` at `3192b62` (PR #22, `version/0.1.0` → `main`, 2026-12-21), CI green on Linux and Windows. Review mark `d8a114c`, retro `records/retro-2026-12-20-v010-close.md` approved. `spike/t1-footprint` and its worktree `../galivelop-ade-spike` kept until T16 |
| **Agent language** | Spanish with the person (set in the user-level `~/.claude/gw.json`, `agentLanguage`); repo docs stay in English |
| **Next step** | T44: deal chunk 3b (the window's notices for a stalled prompt and a failed write, over `LiveSession::waiting_since` and `take_write_failure`), then 4 to 7 in series (all touch `model.rs`). Open questions: the 10 s limit with short prompts (last one in `docs/questions.md`) and the inbox request `P-8kf67v` (recommended: accept, after T44). Windows runs only on pull requests: the send queue has not been built there; read it on the PR to `version/0.2.0`. A `gvade` build takes about 27 GB: free `target/` before each worktree. Then T51. Pending: the person's look at the trace view with a real `gvc` trace, at the header in a narrow window and at the GPU view while another tool holds the GPU; `P-053t31` (`gvc` ACP, T17) open, not accepted; Spanish look (T15), providers view (T20), Node 24 actions (T16), P-tj55jk. |
| **Check** | CI green on PR #23 (`3ed8bc6`, Linux and Windows), 2026-12-21 |

## For the next release

The workflow install. `main` exists on the remote (`8203216`) and is the default branch. Branch flow (the person, 2026-12-04): work branch → PR → `version/<x.y.z>` → PR → `main`; `pushToProtected` is now `pr`, written in `AGENTS.md` project rules.

## F0 scope (as stated by the person, 2026-12-04)

Light, local-first ADE adapted to Galivelop-workflow: control of everything GitHub offers, local models, APIs and agent
CLIs in our own interface. Research freyaui.dev, wgpu.rs, other useful tools and the person's repos. Styles follow the
shared rules of the repos' `marca.md`, with a specific one for the ADE.

## Done (last 5)

1. 2026-12-22 — T19: model call trace view (Q-338 to Q-341) and T50: gvrun with grun as fallback, reviewed together (Findings: 6); CI green on 77699aa (T50 and T19 core), the UI chunks on the next push
2. 2026-12-22 — T18: GPU lock view (Q-335), reviewed (Findings: 2), CI green on 4e1fe03; T11 merge test race fixed (4282886), CI green on 2f1b24c
3. 2026-12-20 — T16 (2026-12-20): release.yml on v* tags (draft, Linux + Windows + SHA256SUMS), no-telemetry test, tools/measure.py; rc run green, idle PSS 41.60 MB, binary 34.31 MB; block review with no serious/medium findings
4. 2026-12-08 — T8 merged into version/0.1.0 by PR #4 (6e65d95), CI green on Linux and Windows after three Windows fixes (displayed paths and 8.3 temp names, the Always rule keeps the call's case, a bare drive is the filesystem root)
5. 2026-12-08 — T8 wave 2: chunk C (d2e8560), Q-237 (afc23b6), review fixes merged at d20d8bf (Findings: 2); Q-238 both opencode config forms merged at 86653d0 (real-agent check in pending). Workflow updated 0.10.1 → 0.10.2 on t8-approvals (Q-239..Q-242: upstream templates, duplicate review-before-main entry removed, core.hooksPath relative)

## Pending

Pending items live in [`docs/records/pending.md`](records/pending.md); add and remove them there.

## Check the state

- Last commits: `git fetch origin <branch> && git log --oneline -5 origin/<branch>`.
- The check: `python3 .claude/gw/scripts/agent-map.py`, `python3 .claude/gw/scripts/ci-local.py --validate`, `python3 .claude/gw/scripts/generated-check.py`, `python3 .claude/gw/scripts/tests-after-main.py`, `python3 .claude/gw/scripts/handoff.py preflight`.
- Workflow set up right: `python3 .claude/gw/scripts/doctor.py`.
- Log state as a new session gets it: `python3 .claude/gw/scripts/recover.py --state`.
