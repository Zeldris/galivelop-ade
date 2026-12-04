<!-- galivelop-workflow v0.10.1 -->
# Log (hand-off)

> Read it whole at the start of every session. What is not pushed does not exist: commit + push at every stable
> point, with this log updated in the same commit. The workflow never overwrites it once it exists.

## Current state

| Field | Value |
|---|---|
| **Branch** | `t3-tokens` (from `version/0.0.0` at `410aec1`) |
| **Phase / task** | `0.0` — T3 built ([record](tasks/T3.md)): `design/tokens.json`, `tools/tokens.py` (generate, compare), generated `tokens.rs`, brand and contrast tests; review of the worker's diff in session gave 2 findings, fixed in `cd515c8` (that `Findings: 2` is this in-session review, not the block review). Compaction budget: 1 |
| **Last stable point** | `t3-tokens` at the commit that carries this line: T3 built, check green locally (8/8), `compare` equal on 81 inherited tokens. `version/0.0.0` at `410aec1` (T1, T2). `spike/t1-footprint` and its worktree `../galivelop-ade-spike` kept until T16 |
| **Agent language** | Spanish with the person (set in the user-level `~/.claude/gw.json`, `agentLanguage`); repo docs stay in English |
| **Next step** | T3 block review done (gw-reviewer, two passes): 14 serious/medium findings dealt to a `gw-worker` (opus medium, scanner rules, `compare` coverage, ANSI order validation); the minor ones are in `docs/records/pending.md`. Then: review its diff, check, push, PR `t3-tokens` → `version/0.0.0` with CI green on Linux and Windows |
| **Check** | The workflow's scripts plus `bash tools/cargo.sh fmt --all --check`, `clippy … -D warnings` and `test --workspace --locked` (cargo through the `gvade-build` box on the Deck): green |

## For the next release

The workflow install. `main` does not exist on the remote yet. The person wants `main` as the default branch, created from the install commit `15ed205`; the `review-before-main` guard blocks the agent from creating it through the API, so the person runs it (`gh api -X POST repos/Zeldris/galivelop-ade/git/refs -f ref=refs/heads/main -f sha=15ed205…` then `gh repo edit --default-branch main`). Branch flow (the person, 2026-12-04): work branch → PR → `version/<x.y.z>` → PR → `main`; `pushToProtected` is now `pr`, written in `AGENTS.md` project rules.

## F0 scope (as stated by the person, 2026-12-04)

Light, local-first ADE adapted to Galivelop-workflow: control of everything GitHub offers, local models, APIs and agent
CLIs in our own interface. Research freyaui.dev, wgpu.rs, other useful tools and the person's repos. Styles follow the
shared rules of the repos' `marca.md`, with a specific one for the ADE.

## Done (last 5)

1. 2026-12-04 — T3 built: tokens file, generator, generated Rust, brand and contrast tests; Q-65…Q-68 answered as recommended.
2. 2026-12-04 — T1 done: accent accepted (Q-49); Tauri out on idle RAM; Freya and iced under the limit.
3. 2026-12-04 — T1: three shells built and measured on the Deck; figures in `docs/research/footprint.md`; Q-49 (accent on screen) asked.
4. 2026-12-04 — T1: box `gvade-build` created; spike contract, fixtures and measure harness on `spike/t1-footprint`; three shells dealt out.
5. 2026-12-04 — T1 record written (shell, measurements, where code and figures live); Deck has no Rust, C compiler or WebKitGTK; Q-46…Q-48 asked.

## Pending

Pending items live in [`docs/records/pending.md`](records/pending.md); add and remove them there.

## Check the state

- Last commits: `git fetch origin <branch> && git log --oneline -5 origin/<branch>`.
- The check: `python3 .claude/gw/scripts/agent-map.py`, `python3 .claude/gw/scripts/ci-local.py --validate`, `python3 .claude/gw/scripts/generated-check.py`, `python3 .claude/gw/scripts/tests-after-main.py`, `python3 .claude/gw/scripts/handoff.py preflight`.
- Workflow set up right: `python3 .claude/gw/scripts/doctor.py`.
- Log state as a new session gets it: `python3 .claude/gw/scripts/recover.py --state`.
