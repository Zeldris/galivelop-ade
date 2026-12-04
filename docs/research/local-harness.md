# Research: the agent harness for local models

Date: 2026-12-04. Scope: input for the F0 design of the galivelop-ade harness (local-first, "no black boxes").
Legend: **[V]** = checked this session against the cited primary page; **[U]** = prior knowledge, not re-verified
(a lead only). Leaderboards and model cards move monthly: every number carries its date or page version.

## 0. Findings in one screen

1. The harnesses that work with weak models make the **model's job smaller**: plain-text edit formats, bash only,
   linter-gated edits, a ranked repo map, and a second model for formatting. They do not rely on clever prompts.
2. For local models the most common failure is **not intelligence but plumbing**: a 2k-4k default context that
   silently truncates, a chat template without tool support, or an over-quantised KV cache. The ADE must detect these.
3. Best open models at the 24-35B size are now **MoE with ~3B active parameters** (Qwen3.6-35B-A3B, Qwen3-Coder-30B-A3B),
   which fit a 24 GB GPU at 4-bit and run fast; dense 24B Devstral Small is the older agentic baseline.
4. Aider's public leaderboard has **no recent small-model rows** (last update 2025-11-20), so the ADE must measure
   its own pairs. Aider's benchmark harness is runnable locally; a custom small suite is cheaper and more relevant.

## 1. How open harnesses are built

### 1.1 Aider (edit-format and repo-map reference design)
- Edit formats [V] https://aider.chat/docs/more/edit-formats.html
  - `whole`: model returns each changed file in full. Simplest, slow and costly in output tokens.
  - `diff`: SEARCH/REPLACE blocks, file path before the fence; efficient.
  - `diff-fenced`: path inside the fence; mainly for Gemini models that break `diff` fencing.
  - `udiff`: simplified unified diff, made for GPT-4 Turbo "lazy coding".
  - `editor-diff` / `editor-whole`: slimmer prompts used by the editor model in architect mode.
- Why udiff: GPT-4 Turbo went from 20% to 61% on aider's refactoring benchmark; the article's four lessons for edit
  formats are **familiar** (seen in training), **simple** (no JSON escaping, no line numbers), **high-level** (rewrite
  whole blocks), **flexible** (fuzzy application; disabling it raised edit errors 9x). [V]
  https://aider.chat/docs/unified-diffs.html
- Small models and formats: on aider's older code-editing leaderboard the Qwen2.5-Coder 7B/14B/32B rows reach 100%
  well-formed edits with `whole`, while `diff` rows for 32B drop to 94.7% and 84.2% (provider-dependent);
  granite3-dense:8b is at 78.9%. Takeaway: **`whole` is the safest format for small models on small files;
  `diff` saves tokens at some cost in malformed edits.** [V] https://aider.chat/docs/leaderboards/edit.html
- Repo map [V] https://aider.chat/2023/10/22/repomap.html: tree-sitter parses files into definitions and references;
  a graph ranking (files as nodes, dependency edges) picks the most-referenced identifiers; output is fitted to a
  token budget (`--map-tokens`, default 1k).
- Architect/editor [V] https://aider.chat/2024/09/26/architect.html: architect solves in free text, editor emits the
  formatted edit. Self-pairing helped even without a stronger model (Sonnet 77.4 -> 80.5, GPT-4o-mini 55.6 -> 60.2).
- Loop: not an autonomous tool loop. A chat turn yields edits, then lint/test feedback and reflection retries. Context:
  user-chosen files plus the repo map. Edits are parsed from text, so **no native tool calls are needed** [U beyond the
  edit-format page]. This is why aider works with models whose tool support is poor.
- Ollama note [V] https://aider.chat/docs/llms/ollama.html: Ollama's default context there is stated as 2k and it
  drops overflow silently; aider sizes `num_ctx` to the request plus 8k for the reply, or you set `num_ctx` in
  `.aider.model.settings.yml`.

### 1.2 SWE-agent and mini-SWE-agent (ACI design)
- ACI = toolset plus interaction format; interface design matters as much as prompting. Concrete choices [V]
  https://swe-agent.com/latest/background/aci/ : edits are linted and rejected if syntactically invalid; a 100-line
  file viewer with scroll/search instead of `cat`; search lists files only (more context confused the model); empty
  output is replaced by an explicit "ran successfully, no output" message.
- mini-SWE-agent [V] https://mini-swe-agent.com/latest/ : about 100 lines of core Python, **bash only, no native
  tool-calling interface** (works with essentially any LM), linear history (trajectory = what the model saw), each
  action a separate subprocess (easy sandboxing). Reports ">74% on SWE-bench Verified" (with a strong model; the page
  does not say which). The docs recommend it over SWE-agent as default. Lesson: a minimal text protocol is a serious
  baseline that a local-model harness should be compared against.

### 1.3 smolagents (code agents)
- Actions written as Python snippets instead of JSON tool calls, citing composability, object management, generality
  and training-data presence; points to the CodeAct paper (https://huggingface.co/papers/2402.01030) and others. [V]
  https://huggingface.co/docs/smolagents/conceptual_guides/intro_agents
- Loop: memory list, `while` the model should continue: get action, execute, append observation; with error logging
  and retry. The "fewer steps" figure from the CodeAct paper was not re-checked here [U].
- Implication: needs a sandboxed interpreter; good fit for small models that are strong on code but weak on JSON schema.

### 1.4 Tool-calling harnesses (OpenAI-style `tools`)
| Harness | Local-model facts verified | Source |
|---|---|---|
| opencode | Auto-discovers Ollama (127.0.0.1:11434), LM Studio, vLLM; vLLM models start with tools **disabled** since support cannot be inferred; manual models declare `capabilities` and `limit` (context/input/output). | https://opencode.ai/docs/providers/ [V] |
| Goose | "Extensively uses tool calling, so models without it can only do chat completion" (must disable extensions); Ollama default 4096 context may break extensions, raise `OLLAMA_CONTEXT_LENGTH`; works best with Claude 4 models; multi-model config for subagents. | https://goose-docs.ai/docs/getting-started/providers [V] |
| Cline | Local page: enable "Use Compact Prompt" for local inference, keep tasks small, new task when context grows; page does not say what compact prompt changes. Cline historically used an XML-in-text tool format before native tool calls [U]. | https://docs.cline.bot/running-models-locally/overview [V] |
| OpenHands | Ollama context at least 22k (default 4096 "far too small"); recommends Qwen3.6-35B-A3B; reports failures as "plain chatbot / failed tool calls" when the model is weak; community alternatives named. | https://docs.openhands.dev/modules/usage/llms/local-llms [V] |
| Qwen Code | Fork of Gemini CLI v0.8.2, now independent; supports OpenAI/Anthropic/Gemini/Qwen APIs and local models via Ollama/vLLM; MCP for tools. Tool format and compression not documented on the page. | https://github.com/QwenLM/qwen-code [V] |
| Crush | Custom OpenAI- or Anthropic-compatible providers, LSP for extra context, MCP over http/stdio/sse, model switch mid-session keeping context, client/server mode with HTTP API. | https://github.com/charmbracelet/crush [V] |
| Continue | Chat role recommends 400B+/frontier models; local suggestions are Llama 3.1 8B / DeepSeek Coder 2 16B (dated advice); Edit/Apply fall back to the chat model. Behaviour for models without native tools not found [U: it injects tools into the system message]. | https://docs.continue.dev/customize/model-roles/chat [V] |
- Loop in all of these: ReAct-style while-loop, model emits tool calls, harness executes, appends results; context
  management is mostly "new task" or automatic compaction (details per tool not verified [U]).
- Common thread: **context default of the runtime is the first thing that breaks them** (Goose, OpenHands, aider).

## 2. Techniques that make small models reliable

### 2.1 Constrained decoding
- llama.cpp GBNF: grammars over Unicode code points, can also match tokens by id or text (useful for think tags);
  JSON schema is converted to GBNF per request (`json_schema`, `response_format`, CLI `-j`). Caveats [V]
  https://github.com/ggml-org/llama.cpp/blob/master/grammars/README.md : the schema is **not** added to the prompt
  (describe it yourself, except for tools); unsupported schema features are skipped silently (check the generated
  grammar); gaps include `anyOf` mixed with `properties`, nested `$ref`, `patternProperties`, `uniqueItems`; `x{0,N}`
  instead of `x? x? ...` to avoid slow sampling; known grammar performance issues (issue 4218).
- Ollama: `format` accepts `"json"` or a JSON schema; the page advises also putting the schema in the prompt and
  temperature 0; cloud models do not support it. It does not state the enforcing engine [V]
  https://docs.ollama.com/capabilities/structured-outputs
- XGrammar: claims near-zero overhead, general CFG support, default in vLLM, SGLang, TensorRT-LLM, MLC-LLM; the page
  does not list llama.cpp [V] https://github.com/mlc-ai/xgrammar . Outlines: not fetched [U].
- Design use: grammar-constrain only **small structured decisions** (tool name + args, verdicts, plan steps). Do not
  grammar-constrain free reasoning or whole file bodies: it can fight the model's thinking format [U].

### 2.2 Tool-call templates per family
- llama.cpp server needs `--jinja` and a tool-aware template; it has native parsers for Llama 3.x, Functionary, Hermes
  2/3, Qwen 2.5 / Qwen 2.5 Coder, Mistral Nemo, Firefunction, Command R7B, GPT-OSS (Harmony); DeepSeek R1 "reluctant";
  unknown templates fall back to a **Generic** handler (more tokens, less reliable). Parallel calls are off unless
  `parallel_tool_calls` is true. Extreme KV quantisation (`-ctk q4_0`) "can substantially degrade" tool calling [V]
  https://github.com/ggml-org/llama.cpp/blob/master/docs/function-calling.md
- Model cards name parsers: Qwen3.6 uses `qwen3_coder` (vLLM/SGLang), recommends thinking-mode sampling presets [V]
  https://huggingface.co/Qwen/Qwen3.6-35B-A3B ; Devstral uses Mistral function-calling format [V]
  https://huggingface.co/mistralai/Devstral-Small-2507 ; gpt-oss is post-trained on the Harmony format [V]
  https://openai.com/index/introducing-gpt-oss/
- Design use: the harness must record the **rendered prompt and the parsed tool call** and show "Chat format: Generic"
  as a warning. A text fallback (mini-SWE-agent style bash blocks, or aider edit blocks) must exist for models that
  fail tool-call parsing.

### 2.3 Edit formats, repo maps, retrieval
- Small models: prefer `whole` (files under a size threshold) or search/replace with fuzzy matching and linter gating
  (sections 1.1 and 1.2). Return precise failure messages ("search block matched 0 times; nearest match is ...") [U].
- Repo map: tree-sitter + ranking within 1-2k tokens (aider) is the proven baseline; LSP symbols (Crush) are an
  alternative source. Embedding retrieval is optional and not evidenced here [U].

### 2.4 Context budgeting
- Ollama default context depends on VRAM: under 24 GiB 4k, 24-48 GiB 32k, 48+ GiB 256k; the page advises at least 64k
  for agents/coding; `OLLAMA_CONTEXT_LENGTH` or per-request `num_ctx`; `ollama ps` shows allocated context and CPU
  offload [V] https://docs.ollama.com/context-length . Parallel requests multiply context memory [V]
  https://docs.ollama.com/faq
- Qwen3.6 card advises keeping at least 128K context to preserve thinking quality; OpenHands needs ~22k minimum [V].
- Budgeting rules to adopt: fixed system+tools budget, repo map budget, hard cap on tool-result size (truncate with
  explicit marker, as ACI does), summarise or drop oldest tool results first, and **count tokens with the model's own
  tokenizer** (`/tokenize` on llama-server) [V server README].
- Always compare prompt tokens sent vs. `num_ctx`: refuse to run if the request would be truncated.

### 2.5 KV-cache reuse and prompt caching
- llama-server: `cache_prompt` default true (reuses the common prefix; may cause slight nondeterminism);
  `--cache-reuse N` (default 0) enables KV shifting for reused chunks; `--cache-ram`, `--slot-save-path`, per-slot
  `id_slot`, `--slot-prompt-similarity` default 0.10, context checkpoints [V]
  https://github.com/ggml-org/llama.cpp/blob/master/tools/server/README.md
- Design use: keep the prompt **prefix stable** (system, tools, repo map first; volatile content last), append-only
  history (mini-SWE-agent's linear history helps), pin one slot per session. Any compaction invalidates the cache, so
  compact rarely and in large steps. Cache hit rate should be a visible metric.

### 2.6 Speculative decoding
- llama.cpp: `--spec-type` with draft model (`draft-simple`), EAGLE-3, and draft-free n-gram variants; n-gram suits
  repetitive output "such as rewriting source code"; MoE targets need long drafts; the doc gives no typical
  acceptance rates and points to SPEED-Bench [V]
  https://github.com/ggml-org/llama.cpp/blob/master/docs/speculative.md . Sample logged acceptance 0.58-0.70.
- Design use: n-gram speculation is free (no VRAM) and fits edit-heavy output; measure it per model, since gains on
  MoE with CPU offload are unverified [U].

### 2.7 Architect/editor, verification, retries
- Split plan (large model, possibly a paid API) from edit (small local model with a narrow prompt): evidence in
  section 1.1. A second local model as architect also helped: QwQ-32B + Qwen2.5-Coder architect scored 26.2% vs 20.9%
  solo on the polyglot board (2025-03) [V] https://aider.chat/docs/leaderboards/
- Self-verification: run tests/linters after each edit and feed back the failure text; SWE-agent rejects edits that
  fail lint [V]. Retries: bounded (for example 2-3), each with the specific error, then escalate to a bigger model.
- Sampling: use the model card's presets (Qwen3.6 thinking-coding: temp 0.6, top_p 0.95, top_k 20; Qwen3-Coder:
  temp 0.7, top_p 0.8, top_k 20, repetition_penalty 1.05) [V cards above]; store presets per model in config.

## 3. Models and runtimes

### 3.1 Benchmarks, how to read them
- Aider polyglot: 225 Exercism exercises in C++, Go, Java, JavaScript, Python, Rust; page last updated 2025-11-20.
  Open models up to ~35B listed there (run dates): Qwen3 32B 40.0% diff (2025-05-08); QwQ-32B 20.9% (2025-03-06);
  Qwen2.5-Coder-32B 16.4% whole (2024-12-26); openhands-lm-32b 10.2% (2025-04-19); gemma-3-27b 4.9% (2025-03-15) [V]
  https://aider.chat/docs/leaderboards/ . **Stale for this purpose: no 2026 small models.**
- SWE-bench: leaderboards Verified, Multilingual, Multimodal, Lite, Full, plus a "Bash Only" view (fixed
  mini-SWE-agent-style scaffold); live page content could not be scraped, so open-model rows are **unverified** [V that
  the tabs exist] https://www.swebench.com/ . Vendor numbers use vendor scaffolds, so they are not comparable.
- BFCL V4 ("holistic agentic evaluation"; overall accuracy is the unweighted mean of sub-categories), page dated
  2026-04-12; table not captured here [V] https://gorilla.cs.berkeley.edu/leaderboard.html
- LiveCodeBench: problems tagged with release dates so a model can be scored only on problems after its cutoff;
  scenarios include generation, self-repair, test output prediction, code execution [V]
  https://livecodebench.github.io/ . Scores in vendor cards use varying versions (v5/v6).

### 3.2 Candidate model families at 7-35B (vendor-reported unless stated; check before adopting)
| Model | Facts | Source |
|---|---|---|
| Qwen3.6-35B-A3B (Apache-2.0, April 2026) | MoE 35B/3B active, 262k native context; vendor: SWE-bench Verified 73.4, LiveCodeBench v6 80.4, Terminal-Bench 2.0 51.5. Recommended by OpenHands for local use (needs 24 GB VRAM for quantised). | https://huggingface.co/Qwen/Qwen3.6-35B-A3B [V] |
| Qwen3-Coder-30B-A3B-Instruct | MoE 30.5B/3.3B active, non-thinking only, 262k context, OpenAI-style tools; card gives no scores. | https://huggingface.co/Qwen/Qwen3-Coder-30B-A3B-Instruct [V] |
| Devstral Small 1.1 (2507) | 24B dense, Apache-2.0, SWE-bench Verified 53.6% with OpenHands scaffold; Mistral tool format. | https://huggingface.co/mistralai/Devstral-Small-2507 [V] |
| gpt-oss-20b / 120b (2025-08-05) | MXFP4 native, 20b needs ~16 GB, 120b fits 80 GB; Harmony format; blog gives Codeforces/TauBench, no SWE-bench. | https://openai.com/index/introducing-gpt-oss/ [V] |
| Qwen2.5-Coder 7B/14B/32B | Older, but very reliable edit-format rates (above); fits small GPUs and APUs. | aider edit leaderboard [V] |
- Not covered this session (no primary page fetched): newer Devstral or Mistral releases, DeepSeek, GLM, Gemma 4, Granite,
  anything between 2026-04 and today. Re-run a search before the F0 decision [U].
- Steam Deck-class APU (16 GB shared memory) practical range is 7-14B dense or small MoE at 4-bit with short context;
  no source checked [U]. Measure tokens/s with the ADE's own benchmark.
- Quantisation: the llama.cpp doc warns about KV `q4_0`; Ollama says `q8_0` KV halves memory "with some loss in
  precision" [V]. Weight-quant effect on tool-call accuracy is **not evidenced here**; measure per quant.

### 3.3 Ollama vs llama.cpp server
| Aspect | Ollama | llama-server |
|---|---|---|
| Defaults | Context by VRAM tier (4k/32k/256k); silently truncates [V] | `-c` explicit; you choose [V] |
| Tools | `tools` on `/api/chat`, parallel calls, streaming `thinking/content/tool_calls` [V]; templates bundled per model (not verified [U]) | `--jinja` + chat template; native parsers listed above; Generic fallback [V] |
| Structured output | `format` = JSON schema [V] | `grammar` (GBNF), `json_schema`, `response_format`, per request [V] |
| Sampling | options per request (not re-verified [U]) | full set: temp, top_k, top_p, min_p, typical, DRY, XTC, Mirostat, logit_bias, sampler order, `n_probs` [V] |
| Multi-model | `OLLAMA_MAX_LOADED_MODELS` (default 3 per GPU), `keep_alive`, queue, `OLLAMA_NUM_PARALLEL` [V] | router mode `--models-dir/--models-preset`, `--models-max` default 4, LRU unload [V] |
| KV / caching | `OLLAMA_KV_CACHE_TYPE`, flash attention auto [V]; prefix-cache behaviour [U] | slots, `--cache-reuse`, `--cache-ram`, slot save/restore [V] |
| Speculative | not found in the pages read [U] | draft model, EAGLE-3, n-gram [V] |
| APIs | native + OpenAI-compatible [V] | OpenAI, Responses, Anthropic Messages-compatible routes, `/tokenize` [V] |
| Install/UX | pull/run catalogue, simplest | manual GGUF handling, most control |
- Recommendation: support **both behind one OpenAI-compatible adapter**, with per-backend capability probing;
  default to llama-server for power users (grammars, spec decoding, slots), Ollama for onboarding.

## 4. Evaluating a harness+model pair locally

1. **Aider polyglot harness** [V] https://github.com/Aider-AI/aider/blob/main/benchmark/README.md : Docker only
   (it runs LLM code unreviewed); `benchmark.py <name> --model ... --edit-format ... --threads N --num-tests N
   --keywords ...`; outputs a dated results directory and `--stats` YAML with `pass_rate_#`, error counts, cost and
   settings; commit before a run (a "dirty" marker flags irreproducible runs). Good for edit-format selection per model.
   Limitation: it measures aider's loop, not the ADE's.
2. **SWE-bench Lite / Verified subset** with the ADE's own agent: slow and Docker-heavy; use 20-50 pinned instances as
   a nightly or on-demand check, not per change. Details of the evaluation harness not fetched [U].
3. **Own small suite (primary)**: 20-40 tasks drawn from the user's own repos plus a few synthetic ones (rename across
   files, fix failing test, add endpoint, edit a large file, tool-heavy shell task). Each task = repo snapshot, prompt,
   machine-checkable verifier (tests/linter), time and token caps. Replay is deterministic where possible
   (seed, temperature from preset, recorded model/quant/template hash).
4. **Metrics per (harness, model, quant, config)**: pass rate with confidence interval over >= 3 repeats (sampling
   noise is large with small n); well-formed edit rate; tool-call parse failures; steps; prompt/completion tokens;
   prefill and decode tokens/s; cache hit rate; wall time; peak VRAM; retries and escalations; cost if paid API.
5. **Contamination**: prefer tasks newer than the model's cutoff or private (LiveCodeBench's date-window idea) [V].
6. **Decision rule**: route a task class to the cheapest pair whose lower confidence bound on pass rate meets a
   threshold; otherwise escalate to the paid fallback. Store results with the configuration so the choice is auditable.

## 5. Design requirements for the ADE harness

### Must
1. **Backend adapter** with capability probe: context actually allocated, tool template detected (native vs Generic),
   grammar support, KV type, flash attention, loaded models. Refuse or warn when context is below a minimum (suggest
   >= 32k, 64k preferred) or the prompt would be truncated.
2. **Two tool protocols**: native OpenAI-style tool calls, and a text protocol (bash blocks or edit blocks, no JSON)
   selected per model by evidence from the eval suite, not by guess.
3. **Edit pipeline**: `whole` and search/replace (and optionally udiff) formats, fuzzy application, lint/syntax gate
   before accepting an edit, explicit error messages with nearest-match hints, auto-retry bounded and logged.
4. **Context manager** with explicit budgets (system, tools, repo map, history, tool output), model-tokenizer
   counts, truncation markers, summarisation only at block boundaries, stable prompt prefix for KV reuse.
5. **Repo map** via tree-sitter with ranking and a token budget; user-visible and editable.
6. **Per-model profiles** in plain files: sampling preset, context, edit format, tool protocol, grammar usage, quant,
   speculative settings. Profiles carry the eval evidence that justified them.
7. **Transparency**: a trace of every turn showing rendered prompt (post-template), token counts, sampling params,
   raw model output, parsed action, tool result, timing and cache stats; exportable as JSONL; replayable offline.
8. **Verification loop**: run project tests/linters after edits; feed back concise failures; stop conditions on
   steps, tokens, time, and repeated identical failures (loop detection).
9. **Routing and escalation**: architect/editor roles may map to different models (local or API); escalate to the
   paid API only on declared triggers (retries exhausted, context overflow, eval says class is out of reach), with
   visible cost and a user confirmation setting.
10. **Sandboxing** of commands (container or restricted subprocess) and an approval policy; the benchmark harness
    requires Docker for the same reason.

### Should
11. Grammar-constrained decoding for tool arguments and verdicts on llama-server; schema-checked fallback on Ollama.
12. Built-in eval runner (section 4) with an Aider-benchmark adapter and result store; model-comparison view.
13. n-gram speculative decoding and slot pinning as opt-in settings, with measured effect shown.
14. Hardware profile detection (VRAM, unified memory, APU) that proposes model, quant, context and KV type, then
    verifies by a short benchmark rather than trusting the estimate.
15. Multi-model lifecycle: warm the architect and editor together when they fit, else sequence with explicit
    load/unload cost shown.

## 6. Open risks and unknowns

- **Benchmark staleness**: aider's board ends 2025-11; SWE-bench and BFCL open rows were not captured; vendor numbers
  use vendor scaffolds. Mitigation: own suite first, public numbers only as shortlist filter.
- **Template and parser drift**: tool-call formats change per model release; llama.cpp and Ollama parsers lag or
  differ; a model can silently fall to the Generic handler. Mitigation: parse-failure metric and text-protocol fallback.
- **Silent degradation**: truncation by context, KV quantisation, aggressive weight quants, CPU offload. Mitigation:
  probe at start and show it in the UI.
- **Reasoning models**: thinking tokens inflate latency and context; interaction with grammars and with cache reuse
  is unverified [U]. Needs a per-model "thinking on/off" setting and a budget.
- **MoE on small hardware**: speed on Steam Deck-class APUs, expert offload and speculative decoding gains are
  unmeasured [U].
- **Eval noise and cost**: small n and sampling variance can mislead model choice; repeated runs on a Deck-class
  machine are slow. Mitigation: confidence intervals, nightly scheduling, caching of verified tasks.
- **Scope creep**: building an agent loop, repo map, eval runner and two backends is large. Option: reuse mini-SWE-agent
  or opencode/aider as engines behind ACP (see `agent-tools.md`) and put the ADE's value in the probe, trace and eval layers.
- **Licences**: model licences (Apache-2.0 for the cards read) and benchmark data licences were not reviewed.
- **Not covered**: Outlines, vLLM and LM Studio as backends, Roo Code, Cline's tool format change, prompt-compression
  methods, embeddings-based retrieval, security of tool-call injection from repository content.
