<!-- galivelop-workflow v0.10.1 -->
# Log (hand-off)

> Read it whole at the start of every session. What is not pushed does not exist: commit + push at every stable
> point, with this log updated in the same commit. The workflow never overwrites it once it exists.

## Current state

| Field | Value |
|---|---|
| **Branch** | `t1-footprint-spike` (from `version/0.0.0`) |
| **Phase / task** | `0.0` — T1 footprint spike, record [`docs/tasks/T1.md`](tasks/T1.md). Compaction budget: 2 (session so far: 1) |
| **Last stable point** | F0 merged into `version/0.0.0` (pull request #1, merge `a912d89`), CI green |
| **Agent language** | Spanish with the person (set in the user-level `~/.claude/gw.json`, `agentLanguage`); repo docs stay in English |
| **Next step** | Deck figures measured (`docs/research/footprint.md`, from `spike/t1-footprint` `58616c0`): idle PSS Freya 60.4 MB, iced 73.5 MB, Tauri 306.5 MB (over the 180 MB limit); start 295 / 314 / 877 ms; all hold 60 Hz. Waiting for the person's answer to Q-49 (the petrol accent seen on the Deck). Then: close T1 (status done, roadmap), review of the block, and T2 (stack ADR from the figures) |
| **Check** | `python3 .claude/gw/scripts/agent-map.py`, `python3 .claude/gw/scripts/ci-local.py --validate`, `python3 .claude/gw/scripts/generated-check.py`, `python3 .claude/gw/scripts/tests-after-main.py`, `python3 .claude/gw/scripts/handoff.py preflight`: green (workflow checks only: there is no code or test yet) |

## For the next release

The workflow install. `main` does not exist on the remote yet. The person wants `main` as the default branch, created from the install commit `15ed205`; the `review-before-main` guard blocks the agent from creating it through the API, so the person runs it (`gh api -X POST repos/Zeldris/galivelop-ade/git/refs -f ref=refs/heads/main -f sha=15ed205…` then `gh repo edit --default-branch main`). Branch flow (the person, 2026-12-04): work branch → PR → `version/<x.y.z>` → PR → `main`; `pushToProtected` is now `pr`, written in `AGENTS.md` project rules.

## F0 scope (as stated by the person, 2026-12-04)

Light, local-first ADE adapted to Galivelop-workflow: control of everything GitHub offers, local models, APIs and agent
CLIs in our own interface. Research freyaui.dev, wgpu.rs, other useful tools and the person's repos. Styles follow the
shared rules of the repos' `marca.md`, with a specific one for the ADE.

## Done (last 5)

1. 2026-12-04 — T1: three shells built and measured on the Deck; figures in `docs/research/footprint.md`; Q-49 (accent on screen) asked.
2. 2026-12-04 — T1: box `gvade-build` created; spike contract, fixtures and measure harness on `spike/t1-footprint`; three shells dealt out.
3. 2026-12-04 — T1 record written (shell, measurements, where code and figures live); Deck has no Rust, C compiler or WebKitGTK; Q-46…Q-48 asked.
4. 2026-12-04 — F0 second research round: `gvterm.md`, `developer.md`, `local-harness.md`; `repos.md` gains a synthesis of cross-repo connections (§3).
5. 2026-12-04 — F0 research complete: agent-tools and ui-stack notes added.

## Pending

Pending items live in [`docs/records/pending.md`](records/pending.md); add and remove them there.

## Check the state

- Last commits: `git fetch origin <branch> && git log --oneline -5 origin/<branch>`.
- The check: `python3 .claude/gw/scripts/agent-map.py`, `python3 .claude/gw/scripts/ci-local.py --validate`, `python3 .claude/gw/scripts/generated-check.py`, `python3 .claude/gw/scripts/tests-after-main.py`, `python3 .claude/gw/scripts/handoff.py preflight`.
- Workflow set up right: `python3 .claude/gw/scripts/doctor.py`.
- Log state as a new session gets it: `python3 .claude/gw/scripts/recover.py --state`.
