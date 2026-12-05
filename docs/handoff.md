<!-- galivelop-workflow v0.10.1 -->
# Log (hand-off)

> Read it whole at the start of every session. What is not pushed does not exist: commit + push at every stable
> point, with this log updated in the same commit. The workflow never overwrites it once it exists.

## Current state

| Field | Value |
|---|---|
| **Branch** | `t4-workspaces`, from `version/0.1.0` (cut from `main` at `8203216` and pushed 2026-12-04), with `p0-release`'s last log commit merged in |
| **Phase / task** | `0.1` (shell), T4 in progress (workspaces), record `docs/tasks/T4.md`, design Q-78 to Q-100. Core (done-when 1-7) and tokens/window (15) built and reviewed (`22c163f..abded5f`), minors in `docs/records/pending.md`. Interface (8-14) dealt as chunks E-J (table in the record): E (model, strings), F (layout shell), G (welcome), H (sidebar, header) and I (tree, file view) done, reviewed and merged; J (keyboard, refresh, focus fixes, closing pass) done in two parts, reviewed and merged (`a7374ca`); 8-14 complete. Windows run of the tests not seen (`windows.yml`: pull requests only). Compaction budget: 2 |
| **Last stable point** | `t4-workspaces` at the commit that carries this line: check green locally (8/8). `version/0.1.0` at `8203216`. `spike/t1-footprint` and its worktree `../galivelop-ade-spike` kept until T16 |
| **Agent language** | Spanish with the person (set in the user-level `~/.claude/gw.json`, `agentLanguage`); repo docs stay in English |
| **Next step** | Pull request #7 `t4-workspaces` → `version/0.1.0` (approved 2026-12-05): its first three Windows runs (`windows.yml`) failed, on Unix-only test imports, then on the data text falling back to a proportional font (Consolas added to the stack) and on test repositories past the Windows path limit (`core.longpaths` in the test helpers), all fixed (the job now runs every test binary); check its CI, merge with CI green and the person's confirmation. Their checks on the Deck are under "Pending outside the tests" in `docs/tasks/T4.md`. Retro approved (Q-108 to Q-112, T36 added to 0.2) |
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
