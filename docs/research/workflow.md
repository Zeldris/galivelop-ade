# Galivelop-workflow as seen by an ADE

Research for F0. Sources: `../Galivelop-workflow/README.md`, `docs/en/other-agents.md`, `docs/en/config.md`, script
`--help` output and docstrings, skill frontmatter, and this project's installed copy (`.claude/gw/scripts`,
`.claude/settings.json`, `.claude/gw.json`, `.githooks`). Workflow version 0.10.1. The workflow repo was only read.
Not every script body was read; items marked "unverified" come from help text only.

## 0. Shape of the workflow

Everything is files in the repo plus Python/bash scripts (stdlib only) plus git hooks plus Claude Code hooks.
There is no daemon and no API. The ADE's natural integration is therefore: read the files, run the scripts as child
processes, watch the repo. Config lives in `.claude/gw.json` (JSON Schema at `schema/gw.schema.json`, read only
through `.claude/gw/scripts/config.py`, which has `get KEY --json`).

## 1. Concepts, owners, machine output, ADE surface

| Concept | Owner | Machine-readable? | ADE could show / do |
|---|---|---|---|
| Hand-off log | `docs/handoff.md` (config `log`, `logSize` 20000); `handoff.py` (`check`, `done`, `archive`, `preflight`, `set-row`, `close-row`, `own-row`, `in-progress`, `clash`, `next-id`, `add-pending`, `move-pending`, `add-decision`) | Markdown table, state table with one row per branch when `logRows: true` (label "<x> · `<branch>`"). No JSON. | "Session state" panel: branch, task in progress, next step. Parse the first section. Button: preflight. Warn when the log nears `logSize`. |
| Recover state | `recover.py --state` / `--search TEXT` | Text, capped (`recover.outputCap` 9500). No JSON. | "Resume" card at session open: log state, git status, last 5 commits, ahead/behind, other worktrees, compactions. Search box over past transcripts (`--search`). |
| Pending | `docs/records/pending.md` (config `pendingFile`); `handoff.py add-pending/move-pending`; `pendingClosedIdCheck` | Markdown checkboxes `- [ ] \`version\` text`. No JSON. | Backlog panel; tick items. |
| Questions (Q-n) | `questions.py add/list/count/answer/accept-risk/notice`; file `docs/questions.md` (`questions.path`); guard `questions-guard.py` | File format, one block per question: `## Q-<n>` then bullets `Refs:`, `Status:` (open / answered / accepted-risk), `Asked:`, `Question:`, `Recommendation:`, plus `Answer:` and date when answered (format documented in the header of `questions.py`). `count` prints a bare number. `list` is text. | Inbox of questions with the recommendation preselected; answer form that calls `questions.py answer "5. a, 6. ok"`; badge from `count`; per-task `accept-risk` button. Best-fit feature for a GUI: a human-in-the-loop queue. |
| Checks | `check.sh` (runs and records green), `ci-local.py` (`--validate`, `--record`), `generated-check.py`, `tests-after-main.py`, `agent-map.py`, `handoff.py preflight`, `related-tests.sh`, `check-green.sh`; project command in `gw.json` `check` | Exit codes; text. `doctor.py --json` gives `[{status, check, message, fix}]`. | Traffic-light "Check" panel with a run button; per-script rows; show the fix line from doctor. Cache: a green check is recorded per tree, so show "already green on this tree". |
| Doctor | `doctor.py [--json]` (no AI, no network) | JSON list | Health panel of the setup, one-click fix hints. |
| Review mark | `reviewed.sh` writes `docs/records/reviewed.txt` and commits it; `review-before-main.sh` (hook) and `.githooks/pre-push` check it; `review-scope.py` (`--trivial`, `--workflow`) lists reviewed files | `reviewed.txt` text; `review-scope.py` exit code for trivial. | "Ready for main" checklist: three phases (code review, environment/retro, close). Show whether the mark matches HEAD. |
| Three phases before main | `AGENTS.md`; skills `retro`, `gw-opt-tokens`, `pr` | Docs | Wizard: phase 1 diff + findings, phase 2 retro presented to the person, phase 3 mark and push. The retro decision must be the human's: the ADE must never auto-confirm it. |
| Retro | skill `retro`; files `docs/records/retro-<date>-<scope>.md` with `**Status:** pending` until decided | Markdown, status line | Retro viewer with per-proposal accept/reject, writes the Status. |
| Metrics ledger | `metrics.py record` (Stop hook), `price`, `report --period day|week|month|quarter [--date] [--write]`, `compare`, `alert`, `quality`, `stage-ledger`; ledger `docs/metrics/ledger.jsonl`; prices in `metrics.prices` | JSONL, one row per session/agent/model: `{agent, branch, cacheRead, cacheWrite, input, output, date, model, recorded, refs[], session}`. `report` is text (no JSON flag seen). | Spend dashboard by model, agent, branch, task id; money from the dated price table; alerts from `metrics.py alert`. The ADE can read the JSONL directly. Gap: only Claude Code transcripts are parsed. |
| Subagent cap | `subagent-cap.py` (PreToolUse `Agent|Task`); config `subagentCap`, `subagentCapStep` (10), `subagentCapAction` warn/deny; `models.disabled`, `models.agentFields` | Hook JSON `hookSpecificOutput.permissionDecision` ask/deny. Counter state is internal. | Live fan-out counter per session, prompt when the cap is reached, per-brief model/effort warning. For other CLIs the ADE must count itself. |
| Models allowed | `models.py list/check/disable/enable/session-check`; `models.disabled` | exit code, text | Settings toggle list of allowed models; warn when the session model differs from the selector's recommendation (`session-check`). |
| Modes | `mode.py list/line/set`; `gw.json` `modes.careful`, `modes.questions`, `carefulExempt`, `carefulWorktrees`; `careful.py` hook | `mode.py line` -> `Modes: careful on, questions restrictive`; JSON config | Two toggles in the toolbar. `set` edits `gw.json`; `config-guard.py` asks the user before an agent runs it, so only the ADE UI (a human action) should call it. |
| Selector lines | skill `gw-selector` (start of every task: says which skill and model the case calls for); `gw-selector.md` per project | Free text line in the transcript. Last line is compared with the session model. | Show "recommended skill + model" next to the task; one-click switch of the session model. Gap: no structured format (see section 4). |
| Subagent dealing | skill `gw-orchestrate-dealer`; agents `gw-worker`, `gw-reviewer` under `.claude/agents/` | Briefs are free text | Orchestration view: tree of subagents with model, effort, status, cost. |
| Compaction budget | `.claude/settings.json` env `CLAUDE_CODE_AUTO_COMPACT_WINDOW` (200000); `recover.py` reports compactions this session and since merge base; `context_guard.py`, `whole-read.py` (warn at `wholeReadWarnBytes` 20000) | Env + text | Context gauge, compaction counter, "ask for /clear" prompt on task close (`clearOnTaskClose`). |
| CI status | `ci-status.py [--branch|--sha] [--repo] [--ignore] [--failed [--lines]] [--wait [--wait-timeout]] [--json]` | `--json`: `{repo, sha, state: green|red|pending|none|error, problems[], ignored[], unstarted, unstarted_cancelled[], error}`, plus `failed[]`. Exit 0 green, 1 not green, 2 unreadable. Uses `gh api` or `GITHUB_TOKEN`/`GH_TOKEN`. | CI badge per branch, failed-job log viewer, "CI did not start" alert (counts as red; local check needs the person's confirmation). Best machine interface in the workflow. |
| Push with retries | `push.sh <branch>`; config `pushRetryDelays`; "pushed" means confirmed by `git ls-remote`; `.githooks/pre-push` | exit code, text | Push button with progress and retry state; never claim pushed without ls-remote confirmation. Long pushes run with a 90 min timeout. |
| Merge main | `merge-main.py [--refs ID]` (fetch, commits ledger, refuses with other dirty changes, `git merge origin/main`; never rebase) | exit code, text | "Update from main" button; conflict screen that stops and asks when both sides touch the same logic. |
| Branch merge | `merge-branch.sh <branch> <message>`; `merge-main.py`; one branch per session; `claude/<topic>`, `agent/<id>-...` | exit code | Worktree/branch-per-session manager: create, show row, merge back, clean worktree. `recover.py` already lists worktrees (path, branch, row). |
| Task id and current task | `task.py current [<id>|--clear]`; branch name `agent/<id>-...`; mark file | text | Task selector bound to the branch; shows `Current task: <id>`. |
| Task record | `task.py new/log/resolve/deviations`; `<taskRecord.path>/<id>.md` contract and `<id>/` decision-log entries (immutable); `scope-guard.py` | Markdown; `deviations` list text | Contract editor, decision log timeline, deviation list. |
| Trace | `trace.py ID [--json] [--limit] [--no-docs]` | `--json` one object with every source for the task id | "Task page": commits, docs, ledger rows, questions for an id. Ready for an app. |
| Roadmap | `roadmap.py show/done/list/check` over `roadmapFiles` (all languages); `docs/roadmap.md` | text; Markdown tables | Kanban of roadmap rows by version/status. |
| Changelog fragments | `changelogFragments: true`, dir `changelog.d/`, file `<branch with / -> ->.md` with `### ES` and `### EN`; `version.py X.Y.Z`, `--fold`, `--release` | Markdown | Per-branch release-note editor; fold at release. Avoids worktree clashes, so the ADE should write fragments, never `CHANGELOG.md`. |
| Decisions / ADR / glossary | skills `domain-modeling`, `grill-with-docs`; `handoff.py add-decision`; `docs/` ADRs, `GLOSSARY.md` | Markdown | ADR list and glossary browser. |
| Agent map | `docs/agent-map.md`, `agent-map.py` (every cited path must exist) | text | Navigable map for agents and people. |
| Config / profiles | `config.py get KEY --json`; `profile.py list/new/assign/role/show` (people stored as e-mail SHA-256 only); `gw.json` layers default, role, person | JSON | Settings UI generated from `schema/gw.schema.json`; profile switch. Respect: never write plain e-mail into the repo. |
| Update / harvest | skills `gw-update`, `gw-harvest`, `gw-scout-updates`; `harvest.py --json PROJECT...`; `apply.py`, `version.py` | `harvest.py --json` | "Workflow outdated" banner (installed copy version vs `../Galivelop-workflow`), update diff review. |
| Media content | skills `gw-media-content` (up to 10 proposals), `gw-media-content-now` (one dated piece with texts per channel and images), `gw-seo`; `docs/mkt/`, `mkt-sheet.py` | Markdown, sheet | Content calendar: proposals, drafts per channel, image preview. Low priority for an ADE core. |
| Privacy / commit rules | `commit-message.py`, `agent-signatures.py`, `private-check.py`, `names-check.py`, `change-size.py`; `.githooks/commit-msg`, `pre-commit`, `pre-push` | exit codes | Commit composer that fills `type(id):`, `Refs:`, `Findings:`, `Retries:`, final `Next:` line; inline lint before commit. This project sets `agentSignatures: false`, so no Claude trailers (the environment's attribution reminder loses to AGENTS.md). |
| Session start notice | `session-start.sh` | text (questions notice, modes line, model warning) | Same content as the ADE's session-open card. |
| Other repos / big reads | `other-repo-read.py`, `whole-read.py` | hook JSON | Read-only guard for sibling repos; the workflow repo is read through a subagent summary. |

## 2. Output formats worth parsing

- `docs/metrics/ledger.jsonl`: JSONL, keys listed above, all token counts are integers, `refs` is an array of task ids.
- `docs/questions.md`: blocks `## Q-<n>` with `- Key: value` bullets. Stable, regular; safe to parse and to rewrite
  only through `questions.py` (the `questions-guard.py` hook blocks direct edits under the restrictive mode).
- `ci-status.py --json`, `doctor.py --json`, `trace.py --json`, `harvest.py --json`, `config.py get KEY --json`.
- Claude Code hook protocol: stdin JSON in, `{"hookSpecificOutput": {"hookEventName", "permissionDecision":
  "ask"|"deny"|..., "permissionDecisionReason", "additionalContext"}}` out.
- `gw.json`: JSON with schema; `schemaVersion` 2.

## 3. Hooks

### Claude Code hooks (`.claude/settings.json`)

| Event / matcher | Script | Enforces |
|---|---|---|
| SessionStart `startup|resume|clear` | `session-start.sh` | Shows log state, open questions, modes line, model-vs-selector warning |
| SessionStart `clear|compact` | `recover.py --state` | Restores log state and last commits after context loss |
| PreToolUse `Bash` and GitHub MCP write tools | `review-before-main.sh` | No push to main or PR create/merge without the review mark of the same commit and green CI |
| PreToolUse Edit/Write/MultiEdit/NotebookEdit/Bash | `config-guard.py` | Asks the user before the agent edits `.claude/gw.json`, settings, hooks, or runs `mode.py set` |
| PreToolUse `Bash` | `careful.py` | Careful mode: asks before risky commands (`carefulExempt`, `carefulWorktrees`) |
| PreToolUse Edit/Write family | `questions-guard.py`, `scope-guard.py` | Questions must be answered before editing (restrictive mode); edits outside the task's contract are logged as deviations |
| PreToolUse Bash and GitHub MCP comment/PR tools | `agent-signatures.py` | Blocks Claude signatures/links in commits, PRs, comments |
| PreToolUse `Agent|Task` | `subagent-cap.py` | Fan-out cap, disabled models, missing model/effort warnings |
| PreToolUse Read/Grep/Glob/Bash | `other-repo-read.py` | Other repos are read through a subagent, never modified |
| PreToolUse Read/Bash | `whole-read.py` | Warns on reading whole big files |
| Stop | `before-stop.py` | Refuses to end with unpushed commits or changes the log does not mention; can ask to wait for CI with Monitor |
| Stop | `metrics.py record` | Appends token usage to the ledger |

### Git hooks (`.githooks`, `core.hooksPath`)

`pre-commit` (carries the ledger), `commit-msg` (format, trailers, signatures, size warnings), `pre-push` (check on the
exact pushed commit for main or environment changes, related tests for other branches, private data, id clashes,
review mark). These belong to git, so they apply to every agent and to the ADE's own commits. They are the portable
enforcement layer.

### Driving Codex, Gemini, opencode

`docs/en/other-agents.md` states what works outside Claude Code: `AGENTS.md` (read by opencode and Codex), skills
copied to `.agents/skills` (opencode; Codex uses `~/.codex/skills`), git hooks, and the scripts. What does not work:
Claude Code hooks (so no SessionStart notice, no Stop guard, no permission guards), subagent dealing with
per-brief model/effort, and the ledger (reads only Claude transcripts). Gemini is not mentioned there; assume the
opencode/Codex row applies (unverified).

Recommended ADE behaviour for those CLIs: the ADE becomes the hook runner.
1. Session open: run `session-start.sh`/`recover.py --state` itself and inject the output into the first prompt.
2. Before and after each agent turn, run the Stop-equivalent: `git status`, unpushed commits, `handoff.py preflight`,
   and refuse "done" in the UI while it fails (reuse `before-stop.py` if it can run without the Claude payload; unverified).
3. Guard equivalents in the ADE: confirm dialogs for `gw.json` edits, protected-branch pushes (also covered by
   `pre-push`), and edits to `docs/questions.md` by hand; honour `careful` mode with its exempt list for shell commands
   only if the CLI exposes tool-call approval, otherwise run the agent in a worktree/sandbox.
4. Subagent cap: count spawns from the CLI's event stream and apply `subagentCap`.
5. Ledger: parse each CLI's own usage output and append rows in the same JSONL schema (with an `agent` field that
   names the CLI); needs a `metrics.py` entry point that accepts rows (gap).
6. Keep the Claude hooks active for Claude sessions; never disable or duplicate them, and never edit
   `.claude/settings.json` or `.githooks` from the ADE without asking the person.

## 4. Ranked: 15 most valuable features for the ADE

1. Question inbox (Q-n) with recommendations and answer-by-number. Pure human-in-the-loop, GUI-native.
2. Session state and resume card (log row, next step, `recover.py --state`, ahead/behind, worktrees).
3. Hook-parity layer for non-Claude CLIs (session start, stop guard, guards run by the ADE).
4. Check panel (the project check, doctor, cached green per tree) with run and fix hints.
5. CI status badge per branch with failed-log viewer and "CI never started" alert (`ci-status.py --json`).
6. Branch and worktree per session manager (one branch per session, merge-branch, merge-main, conflict stop).
7. Push with retries and ls-remote confirmation; commit composer with the commit-msg format and `Next:` line.
8. Before-main wizard: review mark, three phases, retro with human decision, protected branch guard.
9. Token and cost dashboard from `ledger.jsonl` (by model, agent, branch, task), alerts.
10. Task page: `trace.py --json`, task record, contract, decision log, deviations.
11. Modes toggles (careful, questions) via `mode.py set`, human-initiated only.
12. Subagent tree and cap counter, per-brief model/effort, disabled models.
13. Selector recommendation and model switch, session-vs-recommended mismatch warning.
14. Context and compaction gauge, `/clear` prompt on task close, whole-read warning.
15. Changelog fragments, roadmap kanban and pending list (release housekeeping).

Lower: harvest/update banner, media content, ADR/glossary browser, profiles, SEO.

## 5. Gaps: changes the workflow would need to be driven by an app

Listed as proposals for `../Galivelop-workflow` (never edit it from here; they go to the proposals flow of `gw-harvest`).

1. JSON output for `questions.py list/count`, `handoff.py check/preflight/in-progress`, `recover.py --state`,
   `metrics.py report/alert/compare`, `roadmap.py list`, `task.py resolve/deviations/current`, `mode.py list`,
   `models.py list`. Today only `ci-status`, `doctor`, `trace`, `harvest`, `config get` have it. Workaround: the ADE parses
   the Markdown/JSONL formats itself, which couples it to formats the workflow may change.
2. A documented, versioned schema for `ledger.jsonl`, `questions.md`, the log's state table, `reviewed.txt` (a `schema/`
   entry beside `gw.schema.json`).
3. A `metrics.py` ingest command (or a pluggable transcript reader) for Codex, Gemini, opencode so their spend lands in
   the ledger; `agent` already distinguishes sources, but `record` reads only Claude transcripts.
4. A structured selector line (for example `Selector: skill=X model=Y effort=Z`) that is written to a file or event so
   the ADE can show it without scraping the transcript.
5. Hook scripts decoupled from the Claude Code payload: `before-stop.py`, `subagent-cap.py`, `careful.py`,
   `questions-guard.py`, `scope-guard.py` currently read Claude's stdin JSON (`subagent-cap.py` without it says it
   "could not use the hook event"). An entry point such as `--check` with plain arguments would let the ADE call the same
   rules for other CLIs.
6. A single "state snapshot" command emitting JSON: branch, current task, log row, open questions, check status, CI,
   unpushed commits, modes, worktrees. The ADE would poll one command instead of ten.
7. Events: a file-watch friendly change marker or a `--wait` mode (as `ci-status --wait`) for questions and log changes,
   so the ADE can notify without polling.
8. Non-interactive confirmation contract: guards answer `ask` through Claude's permission prompt. A documented way for
   another front-end to answer (an env var or a response file), still requiring a human action, since no agent
   message may count as consent.
9. Windows and macOS: scripts are bash and Python; `push.sh`, `check.sh`, `merge-branch.sh`, `.githooks` need bash
   (Git Bash on Windows). Linux first fits Q-1's recommendation; other platforms are unverified.

## 6. Design constraints for the ADE that follow

- Treat the repo files as the single source of state; run scripts, do not reimplement their rules.
- Humans decide: retro, merging to main, mode changes, config edits, risk acceptance.
- No agent signatures in commits (`agentSignatures: false`); `commit-msg` rejects them.
- Commit and push at every stable point; surface "unpushed for N minutes" (rule: never more than 30-45 minutes).
- Work in the repo as working folder, otherwise `.claude/settings.json` hooks do not load; the ADE should always
  launch agents with the repo as cwd.
- Never open token, `.env` or credential files; CI status needs `gh` or a token in the environment, which the ADE should
  pass through, not store in the repo.
