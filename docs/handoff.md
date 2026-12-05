<!-- galivelop-workflow v0.10.1 -->
# Log (hand-off)

> Read it whole at the start of every session. What is not pushed does not exist: commit + push at every stable
> point, with this log updated in the same commit. The workflow never overwrites it once it exists.

## Current state

| Field | Value |
|---|---|
| **Branch** | `t5-workflow-card`, cut from `version/0.1.0` (`b6821ff`) with T4's closing log commit merged in; goes back to `version/0.1.0` by pull request |
| **Phase / task** | `0.1` (shell). T5 (workflow card) in progress, record `docs/tasks/T5.md`: chunks A and B done (core, then the band under the header); block reviews of A and B done and their medium findings fixed (minors in `docs/records/pending.md`), so phase 1 has nothing left; phase 2 done (retro `docs/records/retro-2026-12-05-t5.md`, Q-125 to Q-130 approved: project notes for briefs and the selector, T38 sweep in 0.2, two proposals to the workflow). T37 (answering questions from the ADE) added to `0.1`. Compaction budget: 2 |
| **Last stable point** | `version/0.1.0` at `b6821ff`; CI on its head `5482b66` green on Linux and Windows (Windows: 266 passed, 0 failed). `main` untouched. `spike/t1-footprint` and its worktree `../galivelop-ade-spike` kept until T16 |
| **Agent language** | Spanish with the person (set in the user-level `~/.claude/gw.json`, `agentLanguage`); repo docs stay in English |
| **Next step** | Pull request #8 (`t5-workflow-card` → `version/0.1.0`) is open and the person confirmed the merge once CI is green. Its first CI was red on Windows only: the layout test fixed the reason of the notice, which is "does not exist" on Linux and unreadable on Windows (the Windows job runs only on pull requests). Fixed to check the system-free part. Wait for the CI, then merge (merge commit) and update this log. The person still owes the checks under "Pending outside the tests" in `docs/tasks/T4.md` and `docs/tasks/T5.md` |
| **Check** | The workflow's scripts plus `bash tools/cargo.sh fmt --all --check`, `clippy … -D warnings` and `test --workspace --locked` (cargo through the `gvade-build` box on the Deck): green |

## For the next release

The workflow install. `main` does not exist on the remote yet. The person wants `main` as the default branch, created from the install commit `15ed205`; the `review-before-main` guard blocks the agent from creating it through the API, so the person runs it (`gh api -X POST repos/Zeldris/galivelop-ade/git/refs -f ref=refs/heads/main -f sha=15ed205…` then `gh repo edit --default-branch main`). Branch flow (the person, 2026-12-04): work branch → PR → `version/<x.y.z>` → PR → `main`; `pushToProtected` is now `pr`, written in `AGENTS.md` project rules.

## F0 scope (as stated by the person, 2026-12-04)

Light, local-first ADE adapted to Galivelop-workflow: control of everything GitHub offers, local models, APIs and agent
CLIs in our own interface. Research freyaui.dev, wgpu.rs, other useful tools and the person's repos. Styles follow the
shared rules of the repos' `marca.md`, with a specific one for the ADE.

## Done (last 5)

1. 2026-12-05 — T4 done: workspaces merged into `version/0.1.0` (PR #7), first Windows run of the tests green.
2. 2026-12-04 — T3 built: tokens file, generator, generated Rust, brand and contrast tests; Q-65…Q-68 answered as recommended.
3. 2026-12-04 — T1 done: accent accepted (Q-49); Tauri out on idle RAM; Freya and iced under the limit.
4. 2026-12-04 — T1: three shells built and measured on the Deck; figures in `docs/research/footprint.md`; Q-49 (accent on screen) asked.
5. 2026-12-04 — T1: box `gvade-build` created; spike contract, fixtures and measure harness on `spike/t1-footprint`; three shells dealt out.

## Pending

Pending items live in [`docs/records/pending.md`](records/pending.md); add and remove them there.

## Check the state

- Last commits: `git fetch origin <branch> && git log --oneline -5 origin/<branch>`.
- The check: `python3 .claude/gw/scripts/agent-map.py`, `python3 .claude/gw/scripts/ci-local.py --validate`, `python3 .claude/gw/scripts/generated-check.py`, `python3 .claude/gw/scripts/tests-after-main.py`, `python3 .claude/gw/scripts/handoff.py preflight`.
- Workflow set up right: `python3 .claude/gw/scripts/doctor.py`.
- Log state as a new session gets it: `python3 .claude/gw/scripts/recover.py --state`.
