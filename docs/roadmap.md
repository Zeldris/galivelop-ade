# Roadmap

Versions of Galivelop ADE, from the F0 design (`docs/questions.md` Q-1 to Q-45, `GLOSSARY.md`, `docs/adr/`,
`docs/marca.md`). Each version is a goal line and a table of tasks; the order inside a version is the order of work.

## Identifiers

- `F0` is the design phase. Tasks are `T<n>`, numbered across versions and never reused; each task that gets code
  has its record in `docs/tasks/T<n>.md`.
- Work that belongs to another repo is listed under "External blockers" with that repo's name, never as a `T` task.

## Version rule

- Semver; while in `0.x`, a breaking change bumps the minor version. Tags are `vX.Y.Z`.
- Branch flow: work branch → pull request → `version/<x.y.0>` → pull request → `main`. The version branch is cut
  from `main` when its version starts.
- A task's status is `pending`, `in progress`, `done (YYYY-MM-DD)`, `postponed` or `dropped`, with the reason for
  the last two.

## `0.0` — Design and spike

Decide the stack by measuring it, and leave the project ready to build.

| Id | Task | Status |
|---|---|---|
| F0 | Domain-driven design: research, questions Q-1 to Q-45, glossary, ADRs 0001-0005, brand sheet, this roadmap | done (2026-12-04) |
| T1 | Footprint spike: the same minimal shell (window, file list, text view, terminal pane, a streamed text pane) in Freya, iced and Tauri; idle RAM (limit 180 MB), start time and frame time measured on the Steam Deck in desktop mode and on Windows; the petrol accent seen on screen ([record](tasks/T1.md), [figures](research/footprint.md)) | done (2026-12-04) |
| T2 | ADR with the stack chosen from T1's figures; build, test and lint commands in the check (`check` in `.claude/gw.json`) and in CI for Linux and Windows ([record](tasks/T2.md), [ADR 0006](adr/0006-rust-and-freya.md)) | done |
| T3 | Tokens from `docs/marca.md` in a format-neutral JSON, and the brand check (colours only from tokens, no blur, gradients or rounded corners) ([record](tasks/T3.md)) | done (2026-12-04) |

## `0.1` — Shell

Open any repo, see its workflow state and work in it with one Claude Code session, with approvals, diffs, git and
the basics of GitHub.

| Id | Task | Status |
|---|---|---|
| T4 | Workspaces: open any git repo, recent list, repos folders, file tree and a read-only file view, on every desktop resolution from a 960x600 window ([record](tasks/T4.md)) | done (2026-12-05) |
| T5 | Workflow card: branch, task, next step, check, open questions and the number of pending items, read from the workflow's files ([record](tasks/T5.md)) | done (2026-12-05) |
| T37 | Answering a workflow question from the ADE: the open questions of the card answered by number, written to the questions file as `questions.py answer` does (left out of T5, Q-117) ([record](tasks/T37.md)) | done (2026-12-05) |
| T6 | ACP client core and the Claude Code adapter (`stream-json` to ACP) ([ADR 0001](adr/0001-acp-as-the-agent-model.md), [ADR 0003](adr/0003-claude-access.md), [record](tasks/T6.md)) | done (2026-12-05) |
| T7 | Agent sessions: one worktree and branch each, created and cleaned by the ADE, cleanup view ([ADR 0005](adr/0005-one-session-one-worktree.md)). Settles the T6 wave-close observation in `docs/records/pending.md`: the two adapters behave differently behind `Agent` (Q-162) | done (2026-12-07) |
| T8 | Approvals and guard parity: rules from `.claude/settings.json`, the workflow's guards run for every agent action ([ADR 0004](adr/0004-guard-parity.md)); the trust gate for repos, since headless agents load a repo's hooks, MCP servers and instructions without asking (Q-146). Settles the T6 wave-close note in `docs/records/pending.md`: a `TodoWrite` asks permission for a tool call never announced (Q-162) ([record](tasks/T8.md)) | done (2026-12-08) |
| T9 | Diff view of a session's changes, with accept, reject and commit ([record](tasks/T9.md)) | done (2026-12-10) |
| T10 | Terminal pane with the GVTerm palette ([record](tasks/T10.md)) | done (2026-12-16) |
| T11 | Git basics: status, branches, commit, push and merge through the workflow's scripts ([ADR 0007](adr/0007-git-through-the-workflow.md), [record](tasks/T11.md)) | done (2026-12-14) |
| T12 | GitHub through the person's `gh`: login, pull requests (list, create, view) and CI status ([ADR 0008](adr/0008-github-through-gh.md), [record](tasks/T12.md)) | done (2026-12-17) |
| T13 | Secrets: API keys in the system keyring, a warned `0600` file where there is none | done 2026-12-19 |
| T14 | Session transcripts in the app data folder (`gvade.session/1`); spend per session and per task from the ledger | done |
| T15 | Interface in Spanish and English, following the system language ([record](tasks/T15.md)) | done |
| T16 | Releases on GitHub for Linux and Windows; no telemetry; idle RAM checked against the 180 MB limit; the size and idle RAM measurement saved under `tools/` with a pointer in `docs/build.md`, from `docs/records/measure-draft-T16.md` (Q-138) | done |
| T46 | Opening or adding a folder that is not a repository but holds some adds it as a repos folder(asked by the person 2026-12-19) | done |

## `0.2` — Local models

Local models through `gvc` as the harness, with the GPU shared fairly between tools. This is the ADE's main goal.

| Id | Task | Status |
|---|---|---|
| T17 | `gvc` adapter over ACP, model picker from `gvc`'s measured catalogue and the machine level ([ADR 0002](adr/0002-gvc-is-the-local-harness.md)) | pending |
| T18 | GPU lock view: who holds it and who waits, read from `grun status --json` (`grun.status/0`: holders of `gpu` and `cpu` and their slots, waits, registered apps, warnings such as `ollama_without_gpu`) rather than the `grun.lock/1` lock alone; warning before starting heavy work while it is held (Q-257, request `P-pqw2yy`) | done (2026-12-21) |
| T19 | Model call trace: rendered prompt, token counts, sampling settings, actions and their results per model call (`gdev.event/1`) ([record](tasks/T19.md); prompt, tokens and sampling wait for T17, Q-337) | done (2026-12-22) |
| T50 | `gvrun`, the new name of `grun` in galivelop-runtime 0.10: tried first, `grun` as fallback, both schemas read (Q-341, notice `A-3pqq8z`, [record](tasks/T50.md)) | done (2026-12-22) |
| T20 | Local provider health: Ollama and llama-server status, loaded models, context size against what the session needs (Ollama's silent 4 k cut) | done (2026-12-21) |
| T36 | State persistence sweep: the six open T4 minors of `crates/gvade-core/src/state.rs` and its failure tests in `docs/records/pending.md` | pending |
| T38 | Workflow card sweep: the six open T5 minors of `crates/gvade-core/src/workflow.rs`, its tests and `crates/gvade/src/views/workflow_band.rs` in `docs/records/pending.md`, and the three T37 minors listed there under T38 (Q-139) | pending |
| T39 | Claude adapter sweep: the three T6 minors of `crates/gvade-core/src/agent/claude*` and `tests/agent_claude.rs` (the write-denied replay reads a real host path, the symlink guard of `text_before` has no test, an unknown `control_request` gets no answer, Q-154) and the observed behaviour listed under T39 in `docs/records/pending.md` (Q-163) | pending |
| T40 | Session model sweep: the ten open T7 minors of `crates/gvade/src/model.rs` in `docs/records/pending.md` (worktree tree never refreshed, prompt echoed twice, `request_close` on a root not open, unreadable removal offered «Remove anyway», a panicking Remove job, the ticket races of Unlock and Forget, the folder that comes back before Forget answers), and the misplaced doc comment of `unlocking` (T10); the stdin writes went to T44; the T4 ones stay (Q-204); and the T8 minors of `model.rs` (Q-248: `Model::trust` and the test builders default to `TrustGate::Off`, D2b leftovers, E2a) | pending |
| T41 | Hook guard sweep: the T8 minors of `crates/gvade-core/src/guard.rs` and `crates/gvade/src/sessions.rs` in `docs/records/pending.md` (Q-248: hooks run one after another, the undated 60 s timeout, `regex` against JS RegExp, `continue`/`decision` outputs, missing stdin fields, user and local settings, unbounded output buffers, `try_wait` error, process tree kill, guard queue dropped late, production wiring test, a hanging hook blocking the session, Claude detected by string, NotChecked hiding the guard's message, hook scripts not re-hashed) | pending |
| T44 | State writes and agent stdin off the UI thread: `REVIEW.md` forbids blocking I/O under `model.write()`, and `crates/gvade/src/model.rs` breaks it in the state file (every `self.save()`, `set_terminal_height` among them), the rules file (an Always press) and the agent's stdin (`send_prompt`, `cancel_turn`, `select`). Starts with design: a send queue for the agent, the order of state writes and what a failed one says (T10 retro P4) | pending |
| T51 | Closing sessions off the UI thread: ending a session, a workspace or the app waits for each agent in turn, up to 5 s per session, and freezes the window meanwhile (Q-347; right after T44) | pending |
| T52 | Mount the video skill `gw-media-video` 0.3.1 (request `P-8kf67v`, accepted by the person 2026-12-22): copied whole and unchanged, with `CREDITS.md` and `LICENSE-brag.txt`, from `zeldris/galivelop-social-manage` at `6d6d8e1ffead43613b3d7ce1ffba8a3212facf74`, and a `## Motivo` section in `docs/marca.md` (panels that fit together: what it is, what it stands for, what it must not suggest); no video now. After T44; closes with `gvsd deliver` | pending |
| T48 | Interface text sweep: the seven `strings.rs` minors of `docs/records/pending.md` chosen by the person on 2026-12-20 (singular arms of `history_trimmed` / `history_lines_skipped`, `session_cost` decimals and unit, the forced-remove "detached HEAD" text, the `cleanup_stale` wording, hardcoded text in `model.rs` and `StartError`, text built in `session_pane.rs` and `changes.rs`) (T15 retro P3) | done (2026-12-21) |

## `0.3` — GitHub

The rest of what GitHub offers for daily work, in the ADE's own views.

| Id | Task | Status |
|---|---|---|
| T21 | Pull request review: files, comments, suggestions, review submit, merge with the workflow's guards | pending |
| T22 | Issues: list, filter, create, comment, link to a task id | pending |
| T23 | Actions: runs, failed jobs with the failing lines only, re-run | pending |
| T24 | Releases and tags; notifications | pending |
| T45 | GitHub login without `gh`: own device flow with an OAuth app the person registers, token in the system keyring (needs T13; left out of T12, Q-321) | pending |

## `0.4` — Ecosystem

What each Galivelop repo exposes, shown and run from the ADE without its code running inside.

| Id | Task | Status |
|---|---|---|
| T25 | Repo manifest (`gvade` namespace): schema, reading and validation | pending |
| T26 | Declarative panels from the manifest: a file or a command's output as a table, list or log | pending |
| T27 | Services: start, stop and watch the processes a manifest declares (queues, servers, watchers), output visible; their state read from `grun status --json` (`grun.status/0`: registered apps `grun.app/0` with their ports, warnings) and `grun doctor --json` for problems (Q-257, request `P-pqw2yy`) | pending |
| T28 | Evaluations: `gve` runs and their results per model and task | pending |

## `0.5` — More agents

Several agents and sessions side by side.

| Id | Task | Status |
|---|---|---|
| T29 | Adapters for Codex, Gemini CLI and opencode, and any agent that speaks ACP | pending |
| T30 | API models through `gvc`'s OpenAI-compatible engine | pending |
| T31 | Parallel sessions: several at once, their state and spend in one view | pending |

## External blockers

| Repo | Needed for | What | Status |
|---|---|---|---|
| galivelop-developer | `0.2` (T17) | ACP mode for `gvc` (request `P-053t31`, sent 2026-12-21) | in progress |
| galivelop-runtime | `0.2` (T18) on Windows | a Windows implementation of `grun.lock/1` | to ask |
| galivelop-developer | `0.5` (T30) | an OpenAI-compatible engine in `gvc` | to ask |
| Galivelop-workflow | `0.1` (T5, T8) when a panel needs it | `--json` output of the scripts the ADE reads; guards callable outside Claude Code's hook runner | to ask |
| galivelop-terminal | `0.1` (T10) | the ANSI palette as a shared data file | to ask |
| galivelop-image-generator | brand | the GVA monogram | to ask |

## Later

- macOS.
- Steam Deck game mode and gamepad.
- Installing the ADE also from the Galivelop marketplace installer (the ADE's own installer is T32).
- T49, after `0.1` (sweep, T16 retro P3): clear the T16 minors of `docs/records/pending.md`: `tools/measure.py` (`ProcessLookupError` in `finally` when the binary exits early; `--runs 0` must be a usage error), `release.yml` (`-rc` tags as `--prerelease`, a re-run when the draft exists), the release runner pinned to `ubuntu-24.04` (glibc ≤ SteamOS 2.43) and `#![windows_subsystem = "windows"]` for release builds
- T47, before `1.0.0`: a version for accessibility and a clearer, more visual-friendly interface; the person found the session pane hard to follow (2026-12-19). Not started: the interface stays as it is until then.

### Moved out of `0.1` (2026-12-17)

Left out so `0.1` closes after T13-T16 (process study, `docs/records/study-process-2026-12-17.md`). Each keeps its id and goes back into a version when its turn comes.

| Id | Task | Status |
|---|---|---|
| T32 | Installer, as galivelop-terminal has: a small desktop app for Linux and Windows that installs, updates and removes the ADE from its GitHub releases, shows the installed and the published version, and uses the brand of `docs/marca.md`. The AppImage lives in `~/Desktop/galivelop-apps/` (created if missing); the menu entry, icon and updates point there, and an update replaces the file in place (request `P-enf5n8`, Q-334) | pending |
| T33 | Brand scan sweep: the five open minors of `crates/gvade/tests/brand.rs` in `docs/records/pending.md`, each with its must-flag and must-pass samples | pending |
| T34 | `tools/tokens.py` sweep: tests first (one per `validate` message, the `compare` parsers), then the five open minors in `docs/records/pending.md` | pending |
| T35 | Fuzzy quick open (Ctrl+P) over the active workspace's files (left out of T4, Q-96) | pending |
| T42 | Syntax highlighting with `freya-code-editor` (tree-sitter) in the file view and the diff view, with the binary size and idle RAM it adds measured against the limits (moved out of T9, Q-255) | pending |
