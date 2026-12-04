<!-- galivelop-workflow v0.10.1 -->
# Log (hand-off)

> Read it whole at the start of every session. What is not pushed does not exist: commit + push at every stable
> point, with this log updated in the same commit. The workflow never overwrites it once it exists.

## Current state

| Field | Value |
|---|---|
| **Branch** | `t4-workspaces`, from `version/0.1.0` (cut from `main` at `8203216` and pushed 2026-12-04), with `p0-release`'s last log commit merged in |
| **Phase / task** | `0.1` (shell), T4 in progress (workspaces): design closed (Q-78 to Q-100), record `docs/tasks/T4.md` (done-when 1-16). Block 1 (core, done-when 1-7), chunks A and B done: done-when 1-2 (`gvade_core::git`, `::workspace`) and 3-5 (`::repos`, `::state`, with `presences` for missing repos), tests with real `git` in `crates/gvade-core/tests/`; chunk B reviewed (`22c163f..2f712c2`) and its high and medium findings fixed: `GitCli` sets `GIT_NO_LAZY_FETCH=1` and an empty `GIT_ALLOW_PROTOCOL` (a partial clone could run `core.sshCommand` from `log` and `ls-files`), `RepoEntry.path` is git's top level (same as Recent through symlinks); five minor findings in `docs/records/pending.md`; done-when 6-15 not started. Windows run of these tests not seen yet (`windows.yml` runs on pull requests only). Compaction budget: 1 |
| **Last stable point** | `t4-workspaces` at the commit that carries this line: check green locally (8/8). `version/0.1.0` at `8203216`. `spike/t1-footprint` and its worktree `../galivelop-ade-spike` kept until T16 |
| **Agent language** | Spanish with the person (set in the user-level `~/.claude/gw.json`, `agentLanguage`); repo docs stay in English |
| **Next step** | T4 block 1, chunk C: done-when 6-7 (file tree, file content) in `gvade-core`, TDD; then (2) tokens done-when 15, (3) interface done-when 8-14, dealt with `gw-orchestrate-dealer`. The person disconnects unused MCP connectors (Q-72) |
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
