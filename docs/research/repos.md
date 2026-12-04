# Sibling repos: what the ADE could control or show

Survey date: 2026-12-04. Read-only, cheap read (README, handoff, roadmap, manifests, `git log`). Facts not verified in
code are marked "(unverified)". Paths are relative to this file. Skipped: Galivelop-workflow, `WMF-*` copies,
`node_modules`, scratch.

Common traits: nearly every Galivelop repo is Python >= 3.10 stdlib-only, bilingual (es/en), carries the same
workflow files (`docs/handoff.md` log, `docs/roadmap.md`, `docs/questions.md`, `docs/metrics/`, `docs/records/`,
`AGENTS.md`, `REVIEW.md`). So a generic "workflow card" per repo (branch, task, next step, check, open questions,
pending PRs) works for all of them with one parser.

## 1. Per-repo notes

### galivelop-runtime (`grun`)
- Purpose: common local-execution core for the generators: queue, worker, shared machine lock, Ollama turn.
- Stack: Python stdlib, POSIX only (`fcntl.flock`). Public, MIT + CC BY-NC-SA content.
- State: `0.1.0` published; `main` reaches 0.4 and protocol `grun.lock/1`; branch adds `grun.run/1`.
- Exposes: `grun doctor`; protocols `grun.lock/1` (Ollama turn), `grun.run/1` (for the evaluator); a shared
  `gpu.lock` file (`MachineLock`, exclusive flock); a local server base and optional launcher (`maybe_launch`).
  Schemas in `../galivelop-runtime/schemas/`. Any shell tool can use plain `flock(1)` on the lock.
- ADE could: show who holds the GPU lock and the Ollama turn (read-only first), show queue depth per service, run
  `grun doctor`, warn before starting a heavy job while the lock is held.
- Refs: `../galivelop-runtime/README.md`, `../galivelop-runtime/docs/roadmap.md`, `../galivelop-runtime/docs/design/ddd.md`.

### galivelop-models (`gmod`)
- Purpose: Model Atlas, a versioned, verifiable catalogue of local AI models and of the machines running them.
- Stack: Python stdlib; package `gmod` (CLI `gmod`) plus `gart` copy. Data as JSON.
- State: working, released (0.3.1 on main, 0.3.2 in PR #7 per the log). 260 tests.
- Exposes: `gmod` CLI (including `gmod manifest --publish`); data in `../galivelop-models/catalog/`
  (`models/`, `machines/`, `memory-rules.json`, `licenses.json`, `manifest.json`, `published.json`); fit rules
  ("does model X fit machine Y").
- ADE could: show the model catalogue and per-machine fit (the Deck profile first), drive the model picker for
  local-model sessions, show licence of a model before use.
- Refs: `../galivelop-models/README.md`, `../galivelop-models/catalog/README.md`, `../galivelop-models/docs/handoff.md`.

### galivelop-developer (`gdev`, CLI `gvc`; README title "galivelop-code")
- Purpose: local coding agent: Aider over a local model (Ollama) as the "third relay" next to Claude Code
  sessions, on branch `local/<task>`, never touching the log, protected branch or `.claude/`. Steam Deck is the
  minimum profile.
- Stack: Python stdlib, drives Aider and Ollama/llama-server.
- State: design plus benches. F0 skeleton done, README says it does not run tasks yet; many bench gates (N24.*) done.
- **Correction (see `developer.md`):** the README is stale. It is now `galivelop-code` with its own harness (fixed
  actions, text tool mode, SEARCH/REPLACE edits, repo map), an orchestrator and real task execution since 0.5.0.
- Exposes: `python3 -m gdev install [--profile --ollama --systemd]`; `gvc` subcommands: `install`, `bench speed`,
  `bench cache`, `bench stability`, `bench llama`, `bench verdict`; machine-profile and config JSON schemas;
  watch logs (temperatures, memory, swap, cooling pauses, cuts) in the format owned by `gdev/inference/watch.py`.
- ADE could: launch a local-model task as a third agent kind, run benches, show bench verdicts per model, show
  thermal/memory state during a run, enforce the same guards.
- Refs: `../galivelop-developer/README.en.md`, `../galivelop-developer/docs/plan.md`,
  `../galivelop-developer/docs/adr/0001-ollama-compartido.md`.

### galivelop-terminal (GVTerm)
- Purpose: Claude Code plugin ("Mod"): status line (project, branch, model, context, limits, temperatures, unpushed
  commits), `/gvterm` panel, subagent table (type, model, effort, tokens, state, time, cost), current task, CI state
  of the branch (via `gh`, every 5 min), colour labels. Terminal themes. An installer folder exists without code.
- Stack: TypeScript/TSX plugin (`mod/hooks/register.tsx`), Claude Code marketplace at repo root pointing to `./mod`.
- State: released 0.1.0; roadmap continues (T-ids).
- Exposes: no CLI or port; it is a Claude Code plugin. Colour semantics: green done, cyan running, yellow
  waiting/needs attention, red fail; blue/purple/light/grey are not state.
- ADE could: reuse the data model and colour/icon vocabulary for its own status bar and agent table; show the same
  fields without Claude Code. The data sources (task marker `gw/current-task`, branch `agent/<id>-...`, `gh` CI
  status) are plain git and `gh`, reusable.
- Refs: `../galivelop-terminal/README.md`, `../galivelop-terminal/mod/`, `../galivelop-terminal/themes/README.md`.

### galivelop-evaluator (GVE, `gve`)
- Purpose: evaluator of AI systems (agents, local models, prompts): registers, validates, compares and decides;
  pass@k / pass^k with intervals, failure classification, mutants, agent bench, evidence registry.
- Stack: Python (pyproject, CLI `gve`), web UI in `front/` plus `gve/ui`, `gve serve` on 127.0.0.1 (default 8765).
- State: working; v0.4.1 on main, `version/0.5.0` in progress; waits on Tarkor runs (T16-T19).
- Exposes: `gve` CLI (`gve compare --strict`, `gve serve`, others unverified), `./start.sh [port]`, registry schema
  `gve.agent-run/1`, evidence JSON under `../galivelop-evaluator/docs/evidence/`. Consumes `grun.run/1`.
- ADE could: start/stop `gve serve`, embed or link its view, run an eval against a baseline, show pass@k and
  regressions per agent or model, write agent-run records from ADE sessions.
- Refs: `../galivelop-evaluator/docs/handoff.md`, `../galivelop-evaluator/docs/roadmap.md`,
  `../galivelop-evaluator/docs/design/A-banco-agentes.md`, `../galivelop-evaluator/start.sh`.

### galivelop-forge (`gforge`)
- Purpose: data factory and fine-tuning for local models: app data to versioned licensed datasets, baseline from GVE,
  then climbs the ladder prompt -> Modelfile -> SFT/LoRA -> DPO only when the lower rung fails; publishes with a card.
- Stack: Python (pyproject), MIT code, CC BY-NC-SA content.
- State: working at 0.2.0 (candidate run being relaunched/stopped per log), design in `../galivelop-forge/docs/ddd.md`.
- Exposes: `gforge` CLI (commands unverified); long training/eval runs; datasets with licence and provenance.
- ADE could: show a long-running run (start, pause, stop, progress), show the rung each model is on, show dataset
  versions and licences, queue a run behind the GPU lock.
- Refs: `../galivelop-forge/docs/ddd.md`, `../galivelop-forge/docs/handoff.md`.

### galivelop-artifacts (`gart`)
- Purpose: schema language, canon, references and copy kit; the `KindId` form `<namespace>.<name>/<version>`
  (e.g. `gart`, `gdev`, `gforge`, ...); each repo publishes only its own namespace.
- Stack: Python (`gart/cli.py`, `canon.py`, `migrate.py`, `namespaces.json`), 564 tests.
- State: working, v0.2.0 line; PR #13 in flight.
- Exposes: `gart` CLI (unverified subcommands), `../galivelop-artifacts/docs/namespaces.md` (generated table).
- ADE could: validate and render any `grun.*`/`gve.*`/`gmod.*` JSON it reads; use the namespace table to route a
  file to the right viewer.
- Refs: `../galivelop-artifacts/docs/namespaces.md`, `../galivelop-artifacts/docs/handoff.md`.

### galivelop-image-generator (GVIG, `gimg`)
- Purpose: local AI image generation as one service per machine shared by projects; stable-diffusion.cpp engine.
- Stack: Python stdlib, `sd-cli`, `instalar.sh`, `arrancar.sh`; Steam Deck reference machine.
- State: released 0.8.0 (F0-F4 done); manual Deck checks and pilot (F5) pending.
- Exposes: CLI `python3 -m gimg` (`project`, `order`, queue, `doctor [--verify]`, `brand`, `ui`);
  `gimg serve` HTTP on `127.0.0.1:8737` (`--detach --status --stop --port --idle-min`) plus browser UI; persistent
  queue; engine `low_memory` wait/pause of the queue.
- ADE could: start/stop/status the service, show queue and per-order attempts/chosen image, thumbnails, run
  `doctor`, open the UI, submit an order from a project.
- Refs: `../galivelop-image-generator/README.md`, `../galivelop-image-generator/docs/`.

### galivelop-voice-generator (`gvoice`)
- Purpose: local voice generation service per machine, domain-agnostic (voices, effect chains, phrases); qwentts.cpp.
- Stack: Python stdlib, `instalar.sh` (CPU and Vulkan builds, Flatpak SDK on SteamOS).
- State: 0.2.0 in development; core, real engine, `gvoice bench` and web UI on main; Portal audio gl/en done.
- Exposes: CLI `python3 -m gvoice` (`project add`, `order submit/show`, `voice clone`, `work`, `choose`,
  `attempt`, `undo`, `queue list/cancel`, `bench`), env `GVOICE_ENGINE`, web UI (port unverified).
- ADE could: show queue and takes per order, play audio takes, trigger `work`, show bench results; same machine-lock
  awareness as gimg.
- Refs: `../galivelop-voice-generator/README.md`, `../galivelop-voice-generator/docs/plan.md`.

### galivelop-watch (`gvwatch`)
- Purpose: read-only reporter of the watch logs `gvc` writes (duration, temperatures, memory, swap, cooling pauses,
  cuts, by model and folder). Nothing depends on it.
- Stack: Python stdlib, package `gvwatch`.
- State: design plus skeleton (H1 done; next H2: `read_log`, `WatchLog`, `BrokenLine`).
- Exposes: planned CLI `gvwatch` (unverified). Format source: `gdev/inference/watch.py` in galivelop-developer.
- ADE could: show thermal/memory timeline of a local-model run; overlaps with GVTerm temperatures. Better to import
  its reader once it exists than to parse the logs separately.
- Refs: `../galivelop-watch/docs/ddd.md`, `../galivelop-watch/docs/handoff.md`.

### galivelop-worlds (`gworld`)
- Purpose: kit for living fiction worlds with local AI: turn-based world engine, seeded map generator, lore RAG,
  canon checker.
- Stack: Python (pyproject, package `gworld`), MIT code; each world package has its own licence.
- State: design / early (RAG-7 measurement closed; "en diseno" in README).
- Exposes: library and CLI (unverified); RAG measurements in docs.
- ADE could: low priority: show world packages and canon-check results; a run-a-turn button for demos.
- Refs: `../galivelop-worlds/README.md`, `../galivelop-worlds/docs/handoff.md`.

### Portal-Galivelop
- Purpose: public brand site of Galivelop (open workshop), published on GitHub Pages; Galician/English/Spanish.
- Stack: Vite/JS (`package.json`, `front/`, `dist/`), static.
- State: released (public site).
- Exposes: `npm` scripts (dev/build, unverified). Gets audio from gvoice.
- ADE could: run dev/build, show project status cards (the portal shows each project "as it is").
- Refs: `../Portal-Galivelop/README.md`, `../Portal-Galivelop/package.json`.

### GVW-Presentation
- Purpose: presentations on the workflow (general and technical, es/en), with token-spend analysis and
  `data/figures.json`. No git history found and no README (state file `../GVW-Presentation/ESTADO-v2.md`).
- Stack: static HTML, dated analysis folders.
- State: v2 done (2026-11-19). ADE could: feed it figures from `docs/metrics/ledger.jsonl`; show spend per version.

### Labs-Log-Detective
- Purpose: product repo, scenario-based learning/QA ("escenario 001"); documents in `docs/producto`, `docs/qa`,
  `tools/roadmap/cobertura.py`. Workflow v0.3.0 installed.
- State: design / product docs. ADE could: show roadmap coverage; otherwise workflow card only.
- Refs: `../Labs-Log-Detective/docs/producto/21-roadmap.md`.

### World-Maker-Fantasy (Tarkor)
- Purpose: private fantasy game "Tarkor": backend, frontend, map/image/voice generators, DPO dataset script,
  Ollama modelfiles, `opencode.json`.
- Stack: Node/TypeScript backend (`npm run seed-catalog`), Postgres, Ollama, frontend; shell launchers
  `iniciar-tarkor.sh/.bat`, `detener-tarkor.sh`, `actualizar-mundo.sh`, `generar-dataset-dpo.sh`.
- State: working alpha (tag `v0.0.0-alpha`); local-model rounds.
- Exposes: launcher scripts (start Postgres, Ollama, backend, frontend), `ollamaQueue.ts` (target of the
  `grun.lock/1` flock integration), the main consumer of gimg/gvoice/GVE/forge.
- ADE could: start/stop the Tarkor stack, show process health (Postgres, Ollama, backend), run GVE evals against it,
  show the Ollama queue. Likely the most concrete "app under control" case.
- Refs: `../World-Maker-Fantasy/iniciar-tarkor.sh`, `../World-Maker-Fantasy/docs/`.

### Instalador-WMF-Tarkor
- Purpose: desktop installer for Tarkor (`.exe` / `.AppImage`), Tauri v2 wrapper, first-run wizard, process
  management, own Ollama as sidecar, SQLite template DB.
- State: design complete, implementation phase 0. Public repo; build from the private game repo.
- Relevance: same problem class as the ADE (a Tauri desktop shell that manages child processes and Ollama). Reuse
  design notes on process supervision; do not rebuild a separate approach.
- Refs: `../Instalador-WMF-Tarkor/README.md`, `../Instalador-WMF-Tarkor/docs/01-arquitectura-general.md`.

### VeriNews_AI (toVeriAI)
- Purpose: web platform scoring news credibility (7 dimensions, IMI index 0-100); degree final project by another
  author; rotating AI APIs and a local model.
- Stack: Java 21 / Spring Boot 3 / MySQL 8 backend; React 18 + Vite frontend (`localhost:5173`); `render.yaml`,
  Postman collection. Needs an untracked `application-dev.properties` and API keys (never read them).
- State: working app, ongoing maintenance (MT-xx).
- ADE could: start backend and frontend, show CI/deploy (Render) status; API key handling stays outside the ADE log.
- Refs: `../VeriNews_AI/README.md`, `../VeriNews_AI/render.yaml`.

### galivelop-marketplace
- Empty folder, not a git repo. Nothing to read.

## 2. Cross-repo findings

### Shared pieces to reuse, not rebuild
1. Machine lock and Ollama turn: `grun` (`gpu.lock` flock, `grun.lock/1`). The ADE must take the same turn before
   any local-model or generator job; never invent a second lock.
2. Model catalogue and fit rules: `gmod` data in `../galivelop-models/catalog/` (JSON, read directly or via CLI).
3. Status data and vocabulary: GVTerm fields and colour semantics.
4. Local agent: `gvc`/Aider flow in galivelop-developer (branch `local/<task>`, guards).
5. Schemas: `gart` KindIds as the contract language; ADE viewers keyed by namespace.
6. Workflow log parser: one reader of `docs/handoff.md`, `docs/roadmap.md`, `docs/questions.md` for all repos.
7. Evaluation: GVE registry and `gve serve` instead of a new eval UI.
8. Process supervision and Ollama sidecar design: Instalador-WMF-Tarkor (Tauri).

### Overlaps and tensions
- GVTerm (status line, subagent table) vs ADE status bar: same data. Decide that the ADE owns the desktop view and
  GVTerm stays the Claude Code terminal view, both fed by the same sources.
- gvwatch vs GVTerm temperatures vs `gdev` watch: three consumers of one log format; gvwatch should be the reader.
- gimg and gvoice each have a queue, CLI and web UI, duplicated by `grun` extraction (the vendoring is in progress).
  The ADE should talk to each service API, not to their queues' files.
- Instalador (Tauri) and ADE both manage processes and Ollama.
- GVE and forge both measure; forge asks GVE for the baseline, so ADE should show them as one pipeline.
- Spend analysis in GVW-Presentation vs `docs/metrics/ledger.jsonl` in every repo.

### Ranked integrations (top 10)
1. Workflow card per repo from log/roadmap/questions (all 20 repos, one parser, cheap, highest coverage).
2. GPU lock and Ollama turn viewer, then "wait for turn" on ADE-launched jobs (`grun`).
3. Model catalogue and machine-fit browser (`gmod`), used by the model picker.
4. Start/stop/status of local services: `gimg serve` (8737), `gve serve` (8765), gvoice UI, Tarkor stack.
5. Local coding agent as a third agent kind (`gvc`/Aider on Ollama) with bench verdicts.
6. Agent/status table and CI status of the branch (GVTerm data model, `gh`).
7. Evals: run `gve`, show pass@k, compare against baseline, store agent-run records.
8. Generator queues: gimg/gvoice orders, attempts, thumbnails, audio playback.
9. Long-run monitor for forge training and gvc benches, with thermal/memory timeline (gvwatch reader).
10. Spend/token metrics view from `docs/metrics/ledger.jsonl` across repos (feeds GVW-Presentation figures).

### Risks to note
- Read-only first for lock and queue state; mutations only through each tool's own CLI.
- `privado/`, `.env`, `application-dev.properties`, tokens: the ADE must exclude them from any
  file index shown to agents.
- POSIX-only locks: Windows and macOS need a decision (runtime is POSIX only; Instalador targets Windows too).
- Several repos disagree on CLI maturity (developer "does not run tasks yet", watch is a skeleton): show state
  honestly instead of assuming commands work.

## 3. Synthesis for F0 (main session, 2026-12-04)

Checked against `gh repo list`: every `galivelop-*` repo on GitHub is cloned locally; `galivelop-marketplace`,
`GVW-Presentation` and `galivelop-ade` itself have no GitHub repo.

1. **The local-model loop already exists in pieces.** `gmod` (which model fits this machine) → `grun` (machine lock,
   Ollama turn) → `gvc` (harness) → `gvwatch` (thermal and memory log) → `gve` (pass^k, regressions) → `gforge`
   (prompt → Modelfile → LoRA → DPO when the lower rung fails) → back to the catalogue. Nothing shows or drives the
   loop as a whole. The ADE can be that cockpit, which matches the person's core goal (local models used as well as
   possible).
2. **Integrate by contract, not by code.** The repos talk through versioned JSON KindIds (`grun.lock/1`,
   `grun.run/1`, `gve.agent-run/1`, `gmod` catalogue, `gdev` watch logs). The ADE should read and write those
   contracts and own a `gade.*` namespace in `gart` (for example a session record and an event stream), so GVE can
   evaluate ADE runs and forge can take ADE sessions as datasets with licence and provenance.
3. **Repo manifest instead of 20 hand-written integrations.** An operations catalogue "for agents",
   generalised: each repo declares its services, commands, ports and panels in
   one file (a `gade.repo/1` KindId or a key in `.claude/gw.json`), and the ADE builds its panels from it. Needs a
   decision and changes in other repos and in the workflow.
4. **Harness: engine or source of lessons.** `gvc` has the only measured evidence (only `qwen3.5:9b` edits; text tool
   mode; thermal guard). Either the ADE drives `gvc` over a structured protocol (ACP or a `gdev.*` event stream), like
   any other agent CLI, or it rebuilds the harness with those lessons. First decision of the F0 grilling.
5. **Windows is in the MVP but the shared lock is POSIX-only** (`fcntl.flock` in `grun`). A Windows implementation of
   `grun.lock/1` is a cross-repo prerequisite; `gimg`, `gvoice` and `gvc` Windows support is unverified.
6. **Process supervision is shared with Instalador-WMF-Tarkor** (Tauri, child processes, Ollama sidecar, phase 0). If
   both end up in Rust, a shared crate for supervising local services is worth considering.
7. **`gart` is Python.** A Rust ADE needs either a Rust validator of the `gart` schema subset or to call the `gart`
   CLI; the first keeps the ADE self-contained.
8. **Cross-repo spend.** Every repo has `docs/metrics/ledger.jsonl`; the ADE can aggregate API spend and add the local
   cost `gvc` measures (time, watts), feeding GVW-Presentation's figures.
9. **`galivelop-marketplace`** (empty folder) will be the installer from which Galivelop's tools are downloaded
   (the person, 2026-12-04). The ADE and that installer share the problem of discovering, installing and updating
   the tools: the repo manifest of point 3 could serve both.
