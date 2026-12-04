# Retro: phase 0.0 (T1, T2, T3)

**Status:** approved and applied (P1, P2, P5, P6, P7); P3 and P8 decided, sent to the workflow (below); P4 decided,
done by the person in the client.

Measured with `gw-opt-tokens` (`measure.py --hours 0`) over the five sessions of the phase. Main sessions: 419 calls,
46.6M input (69 % of the phase), average context 105-121k per session, ceilings 150-167k against a 160k cut-off.
Subagents: 20.9M input. Deviations log: empty. Review findings: T2 5, T3 16 (two passes) plus 10 minors open.

## Proposals and decisions

| # | Question | Proposal | Outlet | Decision |
|---|---|---|---|---|
| P1 | Q-69 | Auto-compaction window 200000 → 150000 (cut-off ~120k): ~25 % of main input | project, `.claude/settings.json` | applied |
| P2 | Q-70 | Read long docs by section or through `Explore`; brand values from `design/tokens.json` (~1.5M dragged in the phase) | project, `AGENTS.md` | applied |
| P3 | Q-71 | Warn on reading `.claude/gw.json` or the whole log; name `config.py get` and `recover.py --state` | workflow | sent below |
| P4 | Q-72 | Disconnect the MCP connectors this project does not use (fixed startup 18-33k per call) | the person, in the client | decided |
| P5 | Q-73 | T33 in 0.1: sweep of the five brand-scan minors | project, roadmap and pending | applied |
| P6 | Q-74 | T34 in 0.1: tests for `tools/tokens.py`, then its five minors | project, roadmap and pending | applied |
| P7 | Q-75 | Scanner checks list must-flag and must-pass samples in the task record; the test runs each | project, `REVIEW.md`; general form below | applied |
| P8 | Q-76 | `handoff.py set <field> "text"` for the state table, instead of ad-hoc `re.sub` on the log | workflow | sent below |

Quality risk of P1: more compactions may drop a detail; the log, `recover.py --search` and the compaction budget
cover it. Measure the next phase against the baseline in `.claude/gw/gw-opt-tokens.md`.

## For Galivelop-workflow

- A `PreToolUse` hook (or a `context_guard.py` warning) when a session reads `.claude/gw.json` or the whole log with
  `cat`/`Read`: it names `config.py get <key>` and `recover.py --state`. Phase 0.0 dragged ~300k per session on these.
- `handoff.py set <field> "text"`: rewrite one cell of the log's state table (Branch, Phase / task, Next step…) without
  `logRows`; sessions rewrote cells with ad-hoc Python `re.sub` several times.
- Task template: a task that builds a check scanning source text lists its must-flag and must-pass samples in the
  record, and its test runs every one; a matching judgement rule in the template `REVIEW.md`.
