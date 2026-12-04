# Research note: galivelop-developer (`galivelop-code`, `gvc`, package `gdev`)

Read-only survey of `../galivelop-developer`, state of its log on 2026-12-03 (branch `version/0.8.0`). Its docs are in
Spanish; quotes below are translated. Files read: `../galivelop-developer/README.en.md`, `GLOSSARY.md`,
`docs/handoff.md`, `docs/plan.md` (decisions D1-D48), `docs/diseno-galivelopcode.md`, `docs/adr/0001..0003`,
`docs/investigacion/*` (4 notes), `docs/tasks/N22.md`, `N24.md`, `docs/records/*` (bench records, `fallos-ia-local.md`,
`pending.md`, `dependencias-claude.md`), `gdev/catalog.json`, `gdev/machine_profiles/steam-deck.json` and the
docstrings of `gdev/core/loop.py`, `edit_format.py`, `repomap.py`, `gate.py`. No private or credential files opened.

Correction to the earlier survey: the product is now **`galivelop-code`, command `gvc`** (alias `gdev` until 0.8.0;
GitHub repo and Python package keep the name `galivelop-developer` / `gdev`). It is no longer "just Aider": it has its
own harness (`gdev/core/`), an orchestrator and a bench suite. The README is stale (still says "F0 done, runs no task");
the log and `docs/plan.md` are the truth. Real local task execution exists since 0.5.0 (`gvc task`, `gvc run`).

## 1. What it is and how it is built

**Purpose** (`docs/diseno-galivelopcode.md`): "the executor of the Galivelop-workflow with local models". Each workflow
role (orchestrator, worker, reviewer) is covered by the model that does it best on that machine, picked from a
*measured* catalogue. Goal is quality at what fits, not speed. Steam Deck (16 GiB unified memory) is the minimum and
only tested machine. Python stdlib only in the core (D38).

**Layers** (package `gdev/`):

| Layer | Modules | Notes |
|---|---|---|
| Engine adapters | `inference/ollama.py`, `inference/llama_server.py`, `inference/guard.py`, `inference/watch.py`, `engine.py`, `download.py` | Own engine interface, two adapters (R14). Ollama is the default, tarball pinned 0.40.17 with sha256; `llama-server` is the challenger (GBNF, `json_schema`, KV save/load) |
| Harness core | `core/loop.py`, `core/actions.py`, `core/edits.py`, `core/permissions.py`, `core/events.py`, `core/limits.py`, `edit_format.py`, `repomap.py` | Linear round loop, no shell, fixed actions, SEARCH/REPLACE parsed in Python |
| Orchestrator | `core/orchestrator.py`, `core/milestone.py`, `run_*.py`, `runstore.py`, `planner.py`, `mix.py` | Python state machine over a milestone; models only fill small schema-validated steps |
| Selector/catalogue | `catalog.json`, `catalog.py`, `catalog_confirm.py`, `levels.py`, `machine_levels/`, `machine_profiles/` | role x machine-level cells with evidence; bench proposes, the person confirms |
| Benches | `bench_*.py` (speed, ladder, worker, reviewer, orchestrator, role, structured, cache, llama, stability, propose, gate) | JSONL records, `gdev.*/0` schemas, `bench/ladder`, `bench/milestones`, `bench/reviewer`, `bench/roles` |
| Aider wrapper | `aider.py`, `conventions.py`, `branches.py` | Original v1 path; kept as one `--harness aider` engine to compare against the own loop |
| Workflow glue | `project_init.py`, `repo_start.py`, `ddd*.py`, `pr.py`, `interventions.py`, `gve_run.py` | Bootstraps a repo with the workflow, drafts DDD, writes `gve.agent-run/1` records |

**How it ran Aider (v1, still available):** `gvc task <name>` checks hooks are active and tree clean, creates
`local/<name>` (D3, D20), unloads other loaded models with confirmation (D5), starts Ollama with
`OLLAMA_IGPU_ENABLE=1`, `OLLAMA_KV_CACHE_TYPE=q8_0`, one parallel request, one loaded model (D12), picks the model by
`MemAvailable` against profile thresholds (D21), launches Aider non-interactively (`--message`, `--yes-always`,
`--read` of a generated conventions page of at most 60 lines, `.aiderignore` for forbidden paths). Context and
`keep_alive` are per request, never server env vars, so Tarkor's Ollama is not disturbed (ADR 0001).

**Own loop (0.5.0+, D41-D45)**, one loop used by both `gvc task` and the benches so the bench measures the code that
works:
- Input is a **brief** (`gdev.brief/0`): statement, files, mandatory `commands.check`, language, commit data. A ladder
  milestone is a valid brief.
- Per turn the model may only emit: `read` (by line range), `grep`, `ls`, `edit`, `done` (`gdev.action/0`). No shell.
- Three interchangeable **tool modes**, measured per model: `text` (SEARCH/REPLACE blocks plus one-line commands
  `READ path 10-80`, `GREP`, `LS`, `DONE`), `json` (`{"actions":[...]}` with schema), `native` (tool calls).
  `text` is the default and the only one that works with the models tested.
- After each turn with edits Python runs the brief's check; green ends the task without waiting for `done`; `done` on
  red returns the reason and the last 40 lines; cap of 12 turns.
- Context is built by the harness, not the model: files named by the brief shown whole (to be changed, see lesson F2),
  a tree, a **repo map with a token budget** (`repomap.py`: built from a git commit, deterministic, sorted, one line
  `path: class A, def f`, chars/4 token estimate, omitted-count line, denied paths removed), and a stable prompt prefix
  (lever 1, for KV prefix cache).
- Permissions allow/ask/deny per role, action and glob, with a **deny-only layer** on top (forbidden paths, the log,
  `.claude/`, protected paths); without a terminal `ask` = `deny`.
- Events `gdev.event/1` (message, action, permission, diff, check, end, each with the model that produced it) in a
  JSONL trace per task, outside the repo. Provenance per record; traces with Claude text never enter training data.
- Deterministic guards inside the loop, each added after a measured failure: stall cut (same check error N rounds),
  missing-import detection before running the check, retry note carrying the previous failure, error text proposing
  the nearest valid path, "write whole file" fallback for a fenced block headed by a path comment.

**Handoff with Claude Code via the workflow log:** it is the "third relay" (ADR 0002). It works only on a
`local/<name>` branch, never touches `docs/handoff.md`, the protected branch or `.claude/`; refuses to start without
the repo's git hooks active; rejects its own task if a commit touches forbidden paths. Work returns by `git merge`
after review (`/code-review` or the person); the reviewer writes the log. For orchestrated runs, Python writes the log
with fixed fields (R2): "everything that can be deterministic, Python does". Claude Code can launch `gvc` and fill
orchestrator steps by `gvc run submit` (R1: no Anthropic API inside `gvc`, Claude orchestrates under the person's
subscription). Commits are written by Python (subject from brief, body with model/engine/mode/turns/check, trailers
including `Model:`, `Gdev-Review: none` when no model reviewer, a `Next:` trailer added if the brief has none because
the target's `commit-msg` hook demanded it).

## 2. Lessons recorded

Hardware for all numbers: Steam Deck, 16 GiB unified, AMD iGPU on Vulkan, Ollama 0.34.2 (not the pinned 0.40.17),
KV cache q8_0, 16k context, TDP 10-15 W (later capped to 12 W). Mostly k = 1 and small samples; the log itself says
several are "tested only with doubles".

**Models measured** (sources: `docs/tasks/N24.md` table, `docs/records/n21k2-h6-2026-11-25.md`, `n24-*.md`):

| Model | Role tried | Result |
|---|---|---|
| `qwen3.5:9b` (Q4, ~6.1 GiB weights, 34/34 layers on GPU) | worker, planner, ddd | Only model that edits and closes tasks. ~10.5 tok/s generation, ~160 tok/s prompt read at 16k. H1 single run: 14 min, 23k input / 7k output tokens, not solved. H6 milestone (3 tasks, no model reviewer, 12 W): after four deterministic fixes (N24.i-m) **pass^3 = 100 %**, 28 min. Planner `gdev.plan-tasks/0` structured output: pass^3 = 100 % on two cases, 15-27 s. As reviewer it rejects correct work (same dubious finding twice) |
| `qwen3.5:4b` | worker | Does not edit: answers with ```bash blocks (`mkdir -p`, `ls`) for 12 rounds. Discarded, but still a fallback cell in the catalogue (open item) |
| `qwen2.5-coder:7b` | worker | Repeats the same explanation / same edit each round, diff empty, until context fills; 90 min with no closed attempt. Discarded |
| `granite4.2:8b` | reviewer | 2 of 8 mutants found, 3 missed, 3 no valid format (1024-token cap), 1 false positive in 2 controls. Discarded. Run was cut twice by the thermal guard |
| `ministral-3:8b` | reviewer | 2 false positives in 2 controls, 1 of 6 mutants. Discarded |
| `Mellum 2.1 12B MoE` (GGUF import) | worker | Does not edit in H1 in any of the three modes. Discarded |
| `gemma4:12b` | any | Did not start on Ollama 0.34.2 (`Gemma4Assistant requires ctx_other`) |
| `ministral-3:14b` | any | 8.5 GiB, does not fit on GPU with margin; deleted unmeasured |

**What failed, by theme:**
- **Edit format and tool calling.** The format is a first-order decision. Tool-calling quality in <=14B depends on
  family, chat template and server, not size (Docker eval: qwen3 8B/14B F1 0.92-0.97, qwen2.5 7B 0.75; Qwen3.5 has open
  Ollama parser bugs #18872/#19040). `text` SEARCH/REPLACE avoids that failure point. Prompt examples with
  `path/to/x.py` made the 9b produce `missing_file` for 12 rounds; fixed by using a real path from the brief and
  explaining that an empty `search` creates a file (N22).
- **Models that do not edit** are a hard ceiling, not a format bug: 4b, 7b and Mellum all fail the entry gate. Wrong-path
  blocks and "explain instead of edit" were the typical shapes.
- **Same input, same output.** At `temperature: 0` a retry with identical input repeats the failure; k > 1 only
  measured time until the retry carried the previous failure (N24.k). Retries must change the input.
- **Context.** Whole-file display of two ~17k-char files plus an uncompacted last round (reply, diff, check output)
  overflowed 16384 minus 4096 of `numPredict` after one round (F2). Candidate: file extracts with head, tail and edited
  lines, a per-file cap, and a milestone-level `numCtx`. Effective window of a small model is a fraction of nominal.
- **Brief loses requirements.** The orchestrator's "one clear sentence" statement dropped `__version__ = "0.0.0"` and
  the `unittest` class rule; the worker then wrote functions and 0 tests ran. Fixed by keeping the milestone statement
  verbatim (N24.l). Lesson: a model-written brief must be validated against the source requirements by code.
- **Reviewer role is the weak one.** Small reviewers either miss seeded bugs or flag clean code; criteria are
  recall >= 0.7, precision >= 0.7, false positives <= 0.2, `control_unread` 0, per language (D46). No model met them.
  `--reviewer none` (verdict by the check and hidden tests) is the working configuration today.
- **Free-text structured steps fail on small details.** In `ddd ask` the model named open points `8.1..8.6` instead of
  `1..6`; the retry message did not list valid keys so it repeated itself; a decision step with free-text section names
  always pointed to one section. Fixes were deterministic: list exact keys in the prompt, `enum` of headings, code
  that replaces the "to confirm" marker itself. Seven such failures are logged in `docs/records/fallos-ia-local.md`
  with a "deterministic candidate" column; one seen twice becomes its own measured task.
- **Hardware limits.** Sustained 15 W load held the Deck near 86 C: two runs were cut by the 85 C / 30 s guard. Fixes:
  cool-down pause before each monitored block (wait for CPU/GPU < 70 C, cap 300 s), power cap 12 W, load guard before
  every model load (weights + KV at context + 1.5 GiB margin vs free GPU memory; a model that failed to load is vetoed in
  `load-failures.json`), swap cut at 2 GiB, `MemAvailable` cut at 1 GiB. Memory at 9b/16k: 7.9 GiB needed vs 8.5 free.
  Loading a model cold costs ~12 s; Qwen3.5 thinks by default so `think` is off for edit and on for ask.
- **Quantisation.** Only q8_0 KV cache and Q4_K_M weights were used; no comparative quantisation measurement exists.
  Docker's eval found Q4_K_M vs F16 not significant for tool selection. The `llama_server` path found Ollama's GGUF for
  `qwen3.5:9b` rejected by llama.cpp b12359, so GGUF sharing between engines is not guaranteed (Q-222).
- **Engine decision still open.** `llama-server` vs Ollama is to be decided by an ADR with criteria R15 (<=10 % slower
  read/gen, >=50 % saved on first turn after a model swap with a >=6000-token prefix, zero hangs in 200 requests).
  No successful `llama_server` measurement yet.
- **Environment bugs masquerade as model failures.** A missing `--config`, a commit-msg hook rejecting the commit, an
  inherited `LD_LIBRARY_PATH`: each made a model look worse. Rule adopted: environment failure gives verdict `error`,
  never "does not fit/does not pass" (`gate.py`).

**Decisions and their reasons (selected):**
- D3/ADR 0002: limits by script, not by convention, because a 9-14B model cannot read `AGENTS.md`/`REVIEW.md` whole.
- D26/D27/D48: roles activate worker -> reviewer -> orchestrator; orchestrator is a Python state machine, as there is
  no evidence of <=14B planning code; two failures on a rung climb to the next model in the `mix`.
- D30: group turns by model (all worker, then all reviewer); only one model fits.
- D32: improvement ladder (base model -> schema/grammar -> verifier with n tries -> prompt optimisation -> Modelfile ->
  own-data weights). No training on the Deck; closed-model output never used as training data.
- D37: evaluation by milestones mined from own git history, seeded-mutation bugs for the reviewer, pass@k and pass^k, k = 3.
- D39: independence from Claude phase by phase; every phase has a local role with a deterministic validator and a
  measured ceiling; Claude/cloud is a measured rung, never a fixed step. `dependencias-claude.md` inventories the steps
  and marks each `local` / `external` / `sin empezar`.
- D46: bench proposes catalogue cells, the person confirms with `gvc catalog confirm <role> <level> <model>`; evidence
  JSON stored under `docs/evidence/catalog/`.

## 3. Domain terms to share or align

Own-term list is in `../galivelop-developer/GLOSSARY.md`. Candidates for the ADE vocabulary:

| gvc term | Meaning | ADE stance |
|---|---|---|
| Relevo (relay) / third relay | A session that hands off through the log; the local agent is the third | Share; the ADE harness is effectively a fourth, in-process, relay or replaces `gvc` |
| Brief (`gdev.brief/0`) | Statement + files + mandatory check + language + commit data | Adopt the shape; ADE UI creates briefs |
| Action (`gdev.action/0`) | The only things a model may ask per turn: read/grep/ls/edit/done | Adopt as base action set |
| Turn / round | One model reply and what Python does with it | Align naming (turn) |
| Event / trace (`gdev.event/1`) | A loop fact with the producing model; JSONL per task | Adopt as the ADE event stream; frozen at /1 for GVE |
| Permission, deny layer | allow/ask/deny by role, action, glob; deny layer cannot be opened | Adopt |
| Machine profile / machine level | Per-machine engine, thresholds, model per level; `steam-deck` rank 0, `gpu-12gb` | Align with `galivelop-models` machine entries (see section 6) |
| Catalogue cell | role x level -> model, tool mode, `minFreeGiB`, evidence, `confirmed` | Align with Model Atlas; keep the `confirmed` human gate |
| Milestone / run / step / wave | Orchestrator input, execution, advance unit, tasks without pending deps | Adopt if the ADE gets an orchestrator view |
| Bench task / ladder | Bounded task decided by a test; escalating milestones | Share with GVE |
| Tool mode | `text` / `json` / `native` | Adopt |
| Intervention (`external`) | A step a stronger model or person did instead of the local role | Adopt for the "% done locally" metric |
| Local task | Always with its qualifier; plain "task" is the workflow `taskId` | Keep the discipline |

Namespaces published: `gdev.brief/0`, `gdev.action/0`, `gdev.event/1`, `gdev.milestone/0`, `gdev.run/0`,
`gdev.catalog/0`, `gdev.catalog-proposal/0`, `gdev.plan-tasks/0`, `gdev.gate/0`, `gdev.worker/0`, `gdev.reviewer/0`;
writes `gve.agent-run/1`. The ADE should treat `gdev.*` as a read-only namespace it validates and renders.

## 4. Reuse, learn from, avoid

**Reuse directly (read or vendor, subject to licence/stack decision; the code is Python, ADE stack not yet chosen):**
- JSON schemas in `../galivelop-developer/gdev/schemas/` (`action`, `brief`, `edit`, `edit.gbnf`, `catalog`, `run`,
  `milestone`): language-neutral contracts and a ready GBNF grammar for the edit format.
- Bench assets: `bench/ladder/H1-H6.json`, `bench/milestones/H4,H6.json`, `bench/reviewer/H1-H5.json` (seeded
  mutants with controls), `bench/roles/`. Reusable as eval tasks for any harness.
- Prompt text in `core/loop.py` (`_INSTRUCTIONS`, failure messages, `_ROUND_REASONS`) as a starting corpus; English
  by decision R10, output in the project language.
- `edit_format.py` parsing rules (path line tolerance: quotes, backticks, bold; unique-match rule; empty search =
  create; fenced-file fallback), `repomap.py` budgeting approach, `core/permissions.py` semantics.
- Machine-guard logic: `inference/guard.py` (fit check), `inference/watch.py` (hwmon temp, swap, `MemAvailable`, power;
  cut and cool-down), `gate.py` entry-gate criteria.
- Run record formats: `gve_run.py` output and `docs/records/gve-agent-run-ejemplo.json`.

**Learn from (do not copy as is):**
- The "deterministic fix per measured failure" loop (`fallos-ia-local.md`) and the measure -> propose -> person
  confirms cell flow.
- Orchestrator as a state machine with schema-validated model steps; interventions ledger.
- Provenance rules for training data.
- The plan/decision tables: D1-D48 with a reason column are a good decision-record format.

**Avoid:**
- Aider as the core: unmaintained risk (last release 0.86.2, Feb 2026), flaky non-interactive config, errors shown as
  "agent changed nothing". Keep at most as a comparison harness.
- Heavy reliance on a single qwen3.5 9b as proof: results are k = 1..3 on 3 tasks, one machine, one thermal regime.
- Python-stdlib-only constraint and its hand-written JSON-schema validator (`schema.py`, with listed edge-case bugs);
  `galivelop-artifacts` was started to replace four copies of it. Use the shared library or a real validator.
- Free-text steps for structured decisions; unlogged environment assumptions; unbounded whole-file context.
- 2038-line `docs/questions.md` and very long task cards: heavy process cost for a light ADE.
- Unverified claims: several of its candidate-model rows are marked "to verify" from web guides.

## 5. Requirements this implies for the ADE's own harness

1. **Per-model profile, not a score.** A model entry carries: tool mode that works (`text`/`json`/`native`), edit
   format, think on/off per action, context size usable, `numPredict`, temperature, load time, memory need at that
   context, thermal behaviour, language results, and a "does not edit" gate flag. "A model has a profile, not a
   single note" (N24).
2. **Entry gate before a model gets a role:** load-fit, speed floor (min tok/s and max attempt time), then format,
   real edit on a known task, scope (only brief files and tests), and for reviewers valid format and no false
   positive on controls. Stop at the first failure; environment errors never count as model failures.
3. **Edit format first-class and swappable.** SEARCH/REPLACE with whole-file for new/small files, parsed by code with
   tolerant path handling, plus a GBNF/`json_schema` variant when the engine supports it. Native tool calling only for
   model+engine pairs that pass the gate.
4. **Context budgeting owned by the harness.** Stable prefix first (KV prefix cache), repo map with a token budget,
   file extracts instead of whole files above a cap, compaction of old rounds, last-round truncation, reserve for
   output, per-task `numCtx` override. Show the budget in the UI.
5. **Retries must change the input:** previous check output, nearest-path hints, stall detection (same error N
   rounds), empty-diff detection, import-exists check before running the check.
6. **Constrained decoding for every structured step** (plans, briefs, verdicts, DDD questions), with schema validation
   and a deterministic repair step; free text only where a human reads it.
7. **Brief integrity by code:** statement carried verbatim from the milestone; model may only add a short commentary.
8. **Fallback ladder with evidence:** two failures on a rung climb to the next model in a `mix`, then to a larger local
   model or an external one, logged as an intervention with the trace. Local/cloud mixable per role.
9. **Evaluation loop built in:** every run emits a trace and a `gve.agent-run/1` record; the ADE can replay the ladder
   with pass@k and pass^k (k = 3), per language, and propose catalogue changes for the person to confirm.
10. **Safety as a layer that can only deny:** forbidden paths, log, `.claude/`, protected branch; no shell for small
    models; work in a throwaway worktree/branch; a single commit written by code with model provenance trailers.
11. **Machine guard as a service:** memory fit, swap, temperature, power cap, cool-down between heavy blocks, load
    veto list; one model resident, turns grouped by model.
12. **Reviewer is optional:** default to check + hidden tests as the verdict, with the model reviewer enabled only
    once its cell is confirmed.
13. **Language policy:** prompts in English, outputs in the project language, measured per model in both.

## 6. Overlap and conflict with sibling repos

Source for siblings: `./repos.md`. `galivelop-developer` does not mention `galivelop-runtime`, `galivelop-models`
or `galivelop-forge` by name (checked by search); it predates or ignores them. It does name GVE.

- **galivelop-runtime (`grun`, GPU lock and Ollama turn): conflict.** `gvc` keeps its own coexistence logic: D5
  (list models loaded in Ollama and unload them with confirmation), `OLLAMA_MAX_LOADED_MODELS=1`, `keep_alive: 0`
  after a task, a "loading" mark and a veto file, and the memory guard. None of it takes `grun.lock/1`. Two
  uncoordinated mechanisms would fight over the same GPU. In the ADE: one owner. The ADE harness should acquire the
  `grun` lock before loading and drop the unload-others prompt, keeping the fit guard and thermal watch as
  pre-checks. Also `gvc` starts its own Ollama server with its env when none runs, and the runtime may also manage
  one; decide who starts the engine.
- **galivelop-models (`gmod`, Model Atlas): overlap.** `gvc` has `catalog.json` (role x level cells), machine levels
  (`steam-deck`, `gpu-12gb`), `minFreeGiB`/`reservedGiB` thresholds and its own fit rule. Atlas has models, machines,
  `memory-rules.json`, licences, manifest. Memory rules and machine descriptions should come from `gmod`; what
  stays harness-specific is the *role evidence* (which model passed which gate in which mode). Do not duplicate
  `minFreeGiB`; derive from `gmod` fit rules and add role cells referencing a model id.
- **galivelop-evaluator (GVE): intended partner, already integrated.** D35: GVE is judge and later workshop;
  `gvc` works without it at run time and exchanges schema'd artefacts: it writes `gve.agent-run/1` records with
  `gdev.event/1` traces (N25, tested only with a fake engine) and consumes task sets from GVE when published.
  Its own `bench/` overlaps with GVE's agent bench (`design/A-banco-agentes.md`); the ADE should run benches through
  GVE where possible and keep `gvc`'s ladder tasks as inputs. Open items on GVE side: N25.d-f.
- **galivelop-forge: no reference** in `gvc` except D32 (weights levers deferred, "workshop" = GVE/forge later;
  traces with provenance are recorded so forge can use them, Claude text excluded). Align forge's dataset licence
  and provenance rules with R11.
- **galivelop-artifacts:** `gvc` chose it as its from-scratch experiment (DDD in `docs/records/`) and as the future
  shared schema/validator library; the ADE should consume it rather than its own schema code.
- **Claude Code / workflow:** `gvc` depends on workflow 0.10.1 scripts (hooks, `commit-msg`, `privateCheck`) and has
  reported pending bugs for the workflow repo (`push.sh` race). The ADE harness must not assume the workflow's hooks
  exist in every repo; guard by script as `gvc` does.

## 7. Open questions for the ADE decision

1. Does the ADE embed `gvc` (call it as a service, parse `gdev.event/1`) or reimplement the loop? The loop is about
   100-300 lines of logic plus many guards; reusing its schemas and benches while re-owning the loop looks cheapest.
2. Engine default: Ollama or `llama-server`. `gvc` has no verdict (R15 criteria unmet for lack of a measurement).
3. Stack: the harness core is Python stdlib; the ADE UI stack is chosen in `./ui-stack.md`. A Python sidecar is
   plausible, a rewrite loses the guards unless the schemas and fixtures are kept as tests.
4. Who owns catalogue confirmations: the ADE UI (person clicks confirm) writing `gdev.catalog/0` cells, or `gmod`.
5. Hardware coverage: only a 16 GiB Steam Deck is evidenced; `gpu-12gb` has no cells. Results do not transfer.
