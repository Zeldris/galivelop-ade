<!-- galivelop-workflow v0.11.0 -->
# gw-opt-tokens — project notes

Read by the `gw-opt-tokens` skill before proposing anything, and updated when the person approves a change. Created by
the workflow once; from then on it belongs to the project.

## Tools that already save

<!-- One line each, with how to run it. -->
- `python3 .claude/gw/scripts/recover.py --state` and `--search "<text>"`: get back what a compaction dropped.
- `gw-orchestrate-dealer`: multi-step work dealt to clean-context subagents.
- Long docs read by section or through `Explore` (`AGENTS.md`, Project rules; phase 0.0 retro, Q-70).
- `python3 .claude/gw/scripts/roadmap.py show <id>` (or `list <version>`) for a roadmap row and
  `python3 .claude/gw/scripts/questions.py` for the open questions, instead of `sed` ranges of `docs/roadmap.md`,
  `GLOSSARY.md` or `docs/questions.md` (each read 4 times in T5, ~220k dragged; Q-126).
- `gw-reviewer` briefs say not to call `/code-review` (`.claude/gw/gw-orchestrate-dealer.md`, Q-125); the selector
  recommends Sonnet medium after a closed design (`.claude/gw/gw-selector.md`, Q-127).

## Known costs

<!-- What has been seen to cost a lot in this project (big files read whole, long command outputs...). -->
- `docs/research/ui-stack.md`, `brand.md`, `repos.md` and `docs/marca.md` read whole in the main session: ~1.5M
  dragged in phase 0.0.
- `docs/handoff.md` read whole 6-19 times per session and `.claude/gw.json` whole 7 times in the F0 session; the
  start hook already prints the log's state (`recover.py --state`). A guard is proposed to the workflow (Q-71).
- The main session waited on CI with `ci-status.py --wait` in the foreground 5 times in T7, and read `T7.md` 9 times
  and `handoff.md` 7 (about 280k dragged): the rules exist (`--wait` in the background, records by section); keep them.
- Fixed startup 18-33k tokens per call; unused MCP connectors are disconnected by the person in the client (Q-72).

- T11: `model.rs` read 10 times and `docs/tasks/T11.md` 9 times in the main session (~350k dragged): briefs inline
  their done-when group and the record is read by section (`grep -n '^#'`, then `sed -n`). T16 repeated it with
  `docs/build.md` (3 reads) and `docs/tasks/T15.md` (2), ~80k dragged: the brief carries the facts the worker needs.
- T16: `cat` of `.claude/gw/gw-orchestrate-dealer.md` and `gw-selector.md` in the main session, ~65k dragged; the
  skills load what is needed, do not open their notes by hand.

## Settings in force

- Auto-compaction window: `CLAUDE_CODE_AUTO_COMPACT_WINDOW` in `.claude/settings.json`, 150000 since the phase 0.0
  retro (was 200000; Q-69).

## Baselines

<!-- Measured figures to compare against: date, session, average context, calls, total. -->
- 2026-12-04, phase 0.0 (5 sessions, window 200000): main 419 calls, 46.6M input, average context 105-121k per
  session, ceilings 150-167k; subagents 20.9M input. Compare the next phase against it.
- 2026-12-05, T4 chunk J session: main 60 calls, 5.25M input, average context 87.5k, ceiling 116k, no compaction;
  subagents 83 calls, 5.89M input. Retro `docs/records/retro-2026-12-05-t4.md`: dealer skill size, ledger handling in
  `merge-branch.sh` and the reviewer's nested agent are proposed to the workflow (Q-108, Q-109, Q-111).
- 2026-12-05, T5 session (design to chunk B fix): main 77 calls, 6.18M input, average context 80k, ceiling 116k,
  one compaction; subagents 98 calls, 4.28M input. Retro `docs/records/retro-2026-12-05-t5.md` (Q-125 to Q-130).
- 2026-12-05, T37 session (whole): main 96 calls, 7.45M input, average context 77.6k, ceiling 116k, one compaction;
  subagents 136 calls, 7.74M input. Retro `docs/records/retro-2026-12-05-t37.md` (Q-136 to Q-139).
- 2026-12-05, T6 (5 sessions, design to close): main 353 calls, ~28.9M input, average context ~82k, ceilings ~116k,
  6 compactions (budget 2); subagents ~23.6M input. Retro `docs/records/retro-2026-12-05-t6.md` (Q-158 to Q-163):
  `/clear` after a chunk past 80k, records read by section, one done-when group per chunk.
- 2026-12-06, T7 (last session, `d0391567`): main 174 calls, 14.7M input, average context 84.6k, ceilings 102-117k,
  2 compactions (budget 2); subagents 22 logs, 542 calls, 31.0M input (two thirds of the spend); total 45.7M.
  Chunk C2 alone 80 calls, 7.0M; 89 `Monitor` waits in workers. Retro `docs/records/retro-2026-12-06-t7.md`.
- 2026-12-08, T8 (10 sessions on `t8-approvals`, design to close): main 731 calls, ~61M input, average context
  ~84k, ceilings 94-117k, 7 compactions (budget 2); subagents ~55M input (workers 40-88 calls each at 62-76k);
  total ~116M. `docs/tasks/T8.md` re-read 7-12 times per session (85-169k dragged), `merge-branch.sh` 4 times
  (105k). Q-243..Q-245: `/clear` hook, chunk size and repeated-read warning, the last two parts sent to the workflow.
- 2026-12-10, T9 (5 sessions on `t9-diff`, design to phase 1): main 287 calls, 25.5M input, average context 80-93k,
  ceilings 105-117k, 2 compactions (budget 2); subagents 564 calls, 34.0M; total 59.6M. Workers 18-71 calls. Retro
  `docs/records/retro-2026-12-10-t9.md`.
- 2026-12-12, T11 (last session on `t11-git`, `10e22be8`): main 136 calls, 11.7M input, average context 86k, ceilings
  ~107k, 2 compactions; subagents 465 calls, 31.3M (73 % of 43M); fixed startup 23.4k per call (27 % of main input).
  Workers 31-88 calls; two opus `general-purpose` reviews instead of `gw-reviewer`. Retro in `docs/records/`.
- 2026-12-16, T10 (7 sessions on `t10-terminal`, design to phase 1): main 503 calls, 43.4M input, average context
  82-94k, ceilings 102-117k, ~6 compactions (budget 1); subagents 28 logs, 570 calls, 28.4M. Workers 31-61 calls; three
  nested `/code-review` forks, 2.35M. Retro `docs/records/retro-2026-12-16-t10.md`.
- 2026-12-20, T15 (`3c682abf`, whole task): main 71 calls, 5.73M input, average context 80.6k, ceiling 107k, no
  compaction; subagents 86 calls, 4.21M (one translation worker 59 calls, 3.36M); total 9.93M. Retro
  `docs/records/retro-2026-12-20-t15.md`.
- 2026-12-20, T16 (closing stretch of `39ffd957`, from 15:47 UTC): main 75 calls, 6.24M input, average context 83k,
  ceiling 111k, no compaction; fixed startup 24.5k per call (29 %); subagents 20 calls, 0.62M (one sonnet worker 16
  calls, one opus reviewer 4). In line with T15.
- 2026-12-20, T49 (`f287932b`, whole sweep): main 45 calls, 3.08M input, average context 68.5k, ceiling 81k, no
  compaction; fixed startup 24.5k per call (36 %); one sonnet worker 12 calls, 0.30M. Below T15/T16.
- 2026-12-21, T48 (closing stretch of `73384d4a`, from 07:02 UTC): main 33 calls, 2.57M input, average context 77.9k,
  ceiling 98k, no compaction; subagents 54 calls, 2.65M (one sonnet worker 27 calls, 1.47M; two opus review contexts
  27 calls, 1.18M); total 5.22M. Retro `docs/records/retro-2026-12-21-t48.md`.
