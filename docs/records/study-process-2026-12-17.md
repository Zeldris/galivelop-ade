# Process study, 2026-12-04 to 2026-12-17

Read-only study of how the first 14 days of the project were spent, made at the person's request when `0.1` ran long.
Sources: `git log` of `version/0.1.0`, `docs/metrics/ledger.jsonl`, the 14 retros, `docs/records/pending.md`,
`docs/questions.md`, `REVIEW.md`, `AGENTS.md`, and the memory notes. Counts come from keyword rules over commit
subjects and entry text, so they are orders of magnitude, not exact. Inferences are labelled.

**Not measured:** wall-clock hours (only dates exist), the `Retries:` trailer (absent in every commit), tokens per
phase (plan, build, review, retro). 54 % of ledger tokens ($248) carry no task reference.

## Spend

- Total 972.6 M tokens, **$453** (`metrics.py` prices), 2489 ledger rows. Cache read 94.2 %, cache write 4.8 %,
  output 1.0 %: context length drives the cost, not what is written.
- By model: sonnet 74.5 % of tokens ($294), opus 25.4 % ($159). By agent: main $182, `gw-worker` $175,
  `gw-reviewer` $74, `general-purpose` $21.
- The first five days burned about 63 % of the tokens; the last days run at 35-45 M a day.
- By branch: T11 $78, T8 $61, T7 $51, T9 $48, T4 $41, T10 $37, T6 $35, T12 $33; the rest under $13. The top five
  are about 58 % of the spend.
- Cost per 1 k Rust lines added: T12 about $2.9 (lowest), T4 $3.4, T7 $3.8, T11 $5.1, T6 $5.4, T8 $6.3, T9 and T10
  $7.5 (rough: diffs include some docs and vendored files).

## Where the commits go

619 non-merge commits: about 71 % process (docs and log 168, review fixes 177, `Reviewed:` marks 42, retros 28,
WIP 8, merges 15) against about 25 % code (feat 67, fix 18, other 70). At least 28 commits repair failures that
only the Windows CI showed after Linux passed locally (T7, T8, T9, T11, T12).

## What held and what did not

- Review pays: 141 commits carry `Findings:` for 407 accepted findings (about 2.9 per review). The fix titles are
  logic and security bugs (guards, symlinks, upstream, stale async answers) that tests and CI would mostly not
  catch. Small UI chunks often gave 0 (T10 A1, B, C1b).
- **Fixes that are a line of prose recur; only script-enforced ones held** (inference): the worker call cap was raised
  in six retros and workers still ran 61, 59 and 49 calls; `gw-reviewer` forking a nested `/code-review` in four; the
  uncommitted ledger blocking `merge-branch.sh` and `reviewed.sh` in four (T4, T6, T8, T12); the Stop hook asking to
  commit while a worker runs in two. `tools/cargo.sh` and `worktreeLinks` held.
- Questions: 322 opened, 321 answered; about 302 (94 %) accept the recommendation as written ("ok", "a", "yes");
  about 10 changed it, mostly early scope questions.
- Pending: 347 entries, 76 % older than five days. About 30 % (about 100) read like behaviour defects; about 14 are
  style nits; the rest are missing-test or hardening notes. None of the eight sweep tasks (T33, T34, T36, T38-T41,
  T44) has run (inference: they are a parking lot).
- Mandatory steps with no recorded change in any retro (inference): the full eight-part check at each session
  start, `ci-status` at each block close, `gw-opt-tokens` on every PR, a retro on small tasks, a per-block review
  of a block with 0 findings.
- Blockers seen: disk full on the Deck (2026-12-07, `target/` 31 GB), `/tmp` quota, shared `target/` mixing
  binaries, `tools/cargo.sh` without a linker (T8), seven compactions in T8 against a budget of 2.

## Proposals

Process. **Accepted by the person (2026-12-17):** P1, P4. Left for later: P2, P3, P5-P7.

| Id | Proposal | Status |
|---|---|---|
| P1 | Script the recurring rules: the worker call cap (`subagent-cap.py` exists, see why it does not cut) and the dirty ledger (it must not block `merge-branch.sh` or `reviewed.sh`) | done (PR pending) |
| P2 | Retro and sweep questions with a recommendation are accepted by default unless the person objects; ask only when the options differ in cost | accepted in the `0.1` retro (2026-12-20), rule in `.claude/gw/retro.md` |
| P3 | Review by risk: full for guards, hooks, security, I/O and concurrency; light for the rest | later, with T14 data |
| P4 | One pass over the 347 pending entries: keep the defects (about 100), drop the rest; the dropped list is shown to the person first | accepted, to do |
| P5 | Windows early: a CI job of `clippy` and tests that starts before the full battery, or portable test helpers | later |
| P6 | One retro per version, not per small task | later |
| P7 | Lighten steps with no recorded effect (full check at start, `ci-status` per block, `gw-opt-tokens` per PR) | later |

ADE. A1: T14 (spend per session and task) is the measurement this study lacked. A2: the workflow card shows CI per
operating system next to the pending count. A3: a `target/` size warning in the cleanup view (request `P-1wrxaf`).

## Decisions of 2026-12-17

- `0.1` closes after T13-T16; T32, T33, T34, T35 and T42 left it (`docs/roadmap.md`, "Moved out of `0.1`").
- Guards, the `reviewed` mark before `main` and the green CI before merging stay as they are.
