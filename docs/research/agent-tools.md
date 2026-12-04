# Research: driving agents, local models, GitHub and MCP from the ADE

Date: 2026-12-04. Scope: input for the F0 design of galivelop-ade.
Legend: **[V]** = checked this session against the cited primary page; **[U]** = from prior knowledge, not
re-verified this session (treat as a lead, verify before relying on it). Vendor pages change fast; versions matter.

## 1. Protocols to drive agent CLIs

### 1.1 Agent Client Protocol (ACP)
- Editor/client <-> agent protocol. Clients launch the agent as a subprocess from a command (for example
  `opencode acp`, `copilot --acp --stdio`, `grok agent stdio`), so the transport is JSON-RPC over stdio.
  The overview page does not state the transport; stdio is inferred from the launch commands. [V]
  https://agentclientprotocol.com/overview/agents
- Agents listed there [V]: Claude Agent SDK (adapter), Codex CLI, Gemini CLI, GitHub Copilot CLI, Goose, Cline,
  OpenCode, OpenHands, Cursor, Junie (JetBrains), Kiro CLI, Qwen Code, Kimi CLI, Mistral Vibe, Factory Droid,
  Augment Code, Docker Agent (cagent), fast-agent, Pi, Poolside, and many more. Some run through adapters.
- The site also mentions an ACP Registry (install agents from a catalog) and a clients page. [V, same URL]
- Message-level detail (session/new, session/prompt, session/update notifications, session/request_permission,
  fs/* and terminal/* client methods, diffs as tool-call content) is **[U]**: read
  https://agentclientprotocol.com/protocol/overview and the schema before designing the adapter layer.
- Value for the ADE: one client implementation covers most agent CLIs; permission requests, plans, tool calls and
  diffs are structured by the protocol [U]. Rust/TypeScript SDKs exist [U] (see the GitHub org
  `agentclientprotocol`).
- Subscription angle: ACP itself puts no constraint; the constraint is the agent's own terms (see 1.2-1.4). For
  Claude, ACP goes through an adapter around the Agent SDK, which raises the terms question in 1.2.

### 1.2 Claude Code: headless, stream-json, Agent SDK
- `claude -p` non-interactive; `--output-format text|json|stream-json`; stream-json is newline-delimited events,
  best with `--verbose --include-partial-messages` for token deltas. [V]
  https://code.claude.com/docs/en/headless
- What you get [V, same page]: `system/init` (model, tools, MCP servers, plugins, `capabilities` for feature
  detection), assistant/user messages, `tool_use`/`tool_result` blocks, subagent messages tagged by
  `parent_tool_use_id`, `system/api_retry` events, a final `result` message with session id, running cost
  (`total_cost_usd`, per-model breakdown; client-side estimate, may differ from the bill), `permission_denials`.
  `--json-schema` gives `structured_output`. `--resume <id>` / `--continue` continue sessions.
- Permissions [V]: `--allowedTools`, `--permission-mode` (auto, dontAsk, acceptEdits...), `--permission-prompt-tool`
  (an MCP tool that answers prompts), `PermissionRequest` hooks, and in the SDK a `canUseTool` callback. With
  `--permission-prompts none`, anything that would prompt is denied. `-p` starts in Manual mode when nothing sets
  one (v2.1.302+).
- `--bare` skips hooks, skills, CLAUDE.md, MCP discovery; reads no OAuth credentials, so it needs
  `ANTHROPIC_API_KEY`. [V] Without `--bare`, `-p` runs the project's hooks and `.mcp.json` servers with no trust
  dialog: the ADE must show that to the user. [V]
- Agent SDK (Python, TypeScript) gives native message objects, hooks callbacks, tool approval callbacks. [V pointer]
  https://code.claude.com/docs/en/agent-sdk/overview
- Stdin bidirectional mode (`--input-format stream-json`) exists for streaming multi-turn input. [V mention];
  control-request/response framing details **[U]**: follow the TypeScript SDK source/docs.
- **Terms [V]** https://code.claude.com/docs/en/legal-and-compliance
  - OAuth is "intended exclusively" for ordinary use of Claude Code and native Anthropic apps.
  - Developers building products "including those using the Agent SDK, should use API key authentication".
    Anthropic does not permit third-party developers to offer Claude.ai login in their apps, or to route
    requests through Free/Pro/Max/Ultra credentials for users; developers may not collect, store or intermediate
    Claude.ai credentials or session tokens.
  - Permitted: an end user signing in to the **unmodified Claude Code binary** with their own subscription,
    including where a platform hosts it. The binary must not be modified and no auth method may be disabled.
  - Plain-text mention "runs Claude Code" is allowed; no Claude/Anthropic names or logos in the product name.
  - Design consequence: the ADE spawns the user's installed `claude` and lets it own login; the ADE never reads
    `~/.claude` credentials or the keychain. Whether driving `claude -p`/stream-json from a third-party GUI with
    a subscription counts as "ordinary individual usage" is a gray area: **ask Anthropic or keep API-key mode as
    the safe path** (open risk R1).

### 1.3 OpenAI Codex CLI
- `codex exec --json`: JSONL on stdout; events `thread.started`, `turn.started`, `turn.completed` (token usage),
  `turn.failed`, `item.*` (agent messages, reasoning, command executions, file changes, MCP tool calls, web
  searches, plan updates), `error`. Flags: `--sandbox read-only|workspace-write|danger-full-access`,
  `--output-schema`, `resume`, `--ephemeral`. [V] https://learn.chatgpt.com/docs/non-interactive-mode
  (redirected from developers.openai.com/codex/noninteractive)
- `codex app-server`: bidirectional JSON-RPC (stdio, in-process, WebSocket) with threads
  (`thread/start|resume|fork|list|revert`), `turn/start`, `review/start`, `model/list`, `account/rateLimits/read`,
  MCP status, and server-initiated approval requests (for example `item/commandExecution/requestApproval`
  answered with accept/decline/cancel). Opt-in experimental API via `initialize`. [V]
  https://github.com/openai/codex/blob/main/codex-rs/app-server/README.md
  The fetched text did not describe diffs; diff/file-change items are **[U]**.
- MCP mode (`codex mcp-server`, Codex as an MCP server exposing tools to run a session) **[U]**; `codex mcp` manages
  MCP servers it consumes.
- Auth [V, noninteractive page]: API keys are "the right default for automation"; ChatGPT-managed auth in CI is
  "advanced", `auth.json` is a password, not for public repos. Codex is Apache-2.0 open source **[U]**.
  Subscription-through-third-party-app terms for ChatGPT plans: **[U]** not found in primary docs this session.
- App-server is the richest option for a GUI (it is what OpenAI's own editor integrations use [U]).

### 1.4 Gemini CLI
- Headless: `--output-format json` returns `{response, stats, error?}`; streaming JSONL events `init`, `message`,
  `tool_use`, `tool_result`, `error`, `result` (aggregated per-model token stats). [V]
  https://github.com/google-gemini/gemini-cli/blob/main/docs/cli/headless.md
- ACP: listed as an ACP agent. [V, ACP agents page]. Open source Apache-2.0 **[U]**.
- Auth options (Google login with free tier limits, API key, Vertex) and the terms on using Google-login quota
  through third-party tools: **[U]**, check https://github.com/google-gemini/gemini-cli (terms-of-service doc).

### 1.5 opencode
- Runs an HTTP server described by an OpenAPI 3.1 document (`/docs/openapi.json`, 200 operations, 570 schemas in
  the fetched version), session logs that follow live events, named events (`session.execution.*`,
  `shell.started/ended`, `filesystem.changed`), cookie/token auth. Page labels the surface "experimental". [V]
  https://opencode.ai/docs/server/ (page was truncated; SDK and SSE sections not read: **[U]**)
- Speaks ACP via `opencode acp`. [V, ACP agents page]. MIT license **[U]**.
- Provider-agnostic (many providers, local models): the ADE gets provider breadth through it for free **[U]**.

### 1.6 Others worth tracking
- GitHub Copilot CLI (`--acp --stdio`), Goose, Cline, Cursor, Kiro, Junie, Qwen Code, OpenHands: all on the ACP
  list. [V] Cursor CLI headless/stream-json, Copilot CLI terms: **[U]**.
- Pattern: ACP as the primary adapter, plus native adapters (Claude stream-json/SDK, Codex app-server) where they
  expose more (cost, rate limits, review) than ACP.

### 1.7 Comparison

| Agent | Best integration | Transport | Permissions | Cost/usage |
|---|---|---|---|---|
| Claude Code | stream-json / Agent SDK | stdio JSONL (+SDK) | canUseTool, permission-prompt-tool, hooks | `result.total_cost_usd` [V] |
| Codex | app-server | stdio/WS JSON-RPC | server requests | token usage, rateLimits/read [V] |
| Gemini CLI | stream-json or ACP | stdio JSONL | via ACP [U] | per-model tokens [V] |
| opencode | HTTP server / ACP | HTTP + events / stdio | server API [U] | [U] |
| Any ACP agent | ACP | stdio JSON-RPC | session/request_permission [U] | not in core protocol [U] |

## 2. Existing ADE-like apps (what to copy)

Everything in this section is **[U]** unless a URL is given: no primary page was fetched. Verify each before
quoting. Repos to read first are named.

- **Zed agent panel**: ACP client (Zed created ACP); inline diffs and per-hunk accept/reject; "review changes"
  multibuffer; follow-the-agent mode; tool permission settings per tool. Copy: diff review as a first-class view,
  per-tool always-allow rules. Source: github.com/zed-industries/zed (GPL/AGPL parts: licence matters if copying
  code, ideas are free).
- **Warp**: terminal with agent mode, "blocks" per command, agent management panel with notifications when an
  agent needs input. Copy: block-structured transcript, notification on "needs approval".
- **Conductor** (Mac app): runs many Claude Code/Codex agents each in its own git worktree, dashboard of
  workspaces, diff view and merge flow. Copy: workspace = worktree + agent + status; one-click PR.
- **Claude Squad** (github.com/smtg-ai/claude-squad): TUI, tmux sessions plus git worktrees, review/push from
  list, AGPL-3.0 [U]. Copy: session list with state, auto-yes mode toggle.
- **Vibe Kanban** (github.com/BloopAI/vibe-kanban): kanban board of tasks, each task runs an agent in a worktree,
  pluggable agents, diff review, PR creation. Copy: task board as the control surface, per-task attempt history.
- **Crystal / Nimbalyst-type worktree managers**: Electron apps with multiple sessions per project, each in a
  worktree, diff and commit panels, session history. Copy: session persistence and diff-then-squash flow.
- **Cline / Roo**: VS Code extensions; every tool call needs approval with auto-approve checklists, checkpoints
  (shadow git snapshots) to restore, plan/act modes, token and cost counters per task. Copy: checkpoints and the
  granular auto-approve matrix.
- **Goose** (Block, Apache-2.0): local agent, MCP-first extensions, desktop app and CLI, recipes (reusable
  workflows). Copy: recipes as shareable workflow definitions; MCP as the extension model.
- **opencode TUI / Crush** (Charm): TUI clients with session list, model switcher, LSP integration, permission
  prompts (allow once / always / deny), cost shown per session. Copy: compact permission prompt vocabulary.
- **Cursor background agents / Copilot coding agent / Jules**: cloud-run agents that work on a branch and open a PR;
  Copilot coding agent is driven by assigning an issue; progress is a draft PR with a session log. Copy: issue ->
  branch -> draft PR lifecycle and "session log linked from PR"; the ADE should mirror this locally and show
  remote agent runs next to local ones.
- Cross-cutting patterns to adopt: (1) session = worktree + agent + task id, (2) one pane for diff review with
  inline comments sent back to the agent as feedback, (3) approval queue across all sessions with OS
  notifications, (4) cost/limit badge per session and a day total, (5) checkpoint/restore, (6) kanban or list
  grouped by state (running, needs input, ready to review, done).

## 3. Local model control

- **Ollama API** [V] https://github.com/ollama/ollama/blob/main/docs/api.md
  - `GET /api/tags` list local models; `POST /api/pull` download (streams progress, resumable); `GET /api/ps`
    loaded models with `size_vram` (bytes in GPU memory; example in docs) ; `POST /api/show` model details;
    `DELETE /api/delete`; `keep_alive` on generate/chat (default 5m; `0` with empty prompt unloads).
  - `/v1/*` OpenAI-compatible endpoints: **[U]** (see https://docs.ollama.com/openai).
  - VRAM/RAM display: `size_vram` vs total `size` gives the GPU/CPU split per loaded model. System VRAM total is
    not in the API: read it from the OS (NVML/`nvidia-smi`, `rocm-smi`, sysfs on Linux, Metal on macOS) **[U]**.
- **llama.cpp server** (`llama-server`) **[U]**: OpenAI-compatible `/v1/chat/completions`, `/health`, `/props`,
  `/slots` (per-slot state), `/metrics` (Prometheus, opt-in). Models are chosen at launch (or router mode in newer
  builds, unverified). Repo: https://github.com/ggml-org/llama.cpp (tools/server README).
- **LM Studio** **[U]**: local server with OpenAI-compatible endpoints plus its own REST API for listing/loading
  models; `lms` CLI (`lms ls`, `lms ps`, `lms load`, `lms server start`). Docs: https://lmstudio.ai/docs.
  Closed-source app (SDKs are MIT [U]).
- **vLLM** **[U]**: `vllm serve` exposes OpenAI-compatible API plus Prometheus `/metrics` (KV cache usage, queue).
  Single model per process. https://docs.vllm.ai
- **Common denominator**: OpenAI-compatible `/v1/models` and `/v1/chat/completions` (+ streaming, tool calls
  quality varies by model/server) for chat; a per-backend "admin" adapter for load/unload/pull/VRAM. Agents that
  take an OpenAI-compatible base URL (opencode, Goose, Cline, Codex with custom provider [U]) can use local models
  without the ADE re-implementing the agent loop.
- How apps show memory [U]: Ollama (`ollama ps` column PROCESSOR "100% GPU" / "48%/52% CPU/GPU"), LM Studio
  (estimated GPU/RAM bar before load, "fully offload" toggle), Jan/others show a model size vs free VRAM
  estimate. Copy: before-load estimate (model file size + KV cache vs free VRAM), loaded-models table with
  unload button and idle countdown from `keep_alive`/`expires_at` (`/api/ps` returns `expires_at` [U]).

## 4. Multi-provider API layers (brief)

All **[U]** unless noted; check repos for current state.
- **OpenAI-compatible** API is the de facto wire format (OpenAI, Ollama, llama.cpp, LM Studio, vLLM, OpenRouter,
  many others). Anthropic Messages and Gemini have their own native shapes with some compat layers.
- **LiteLLM** (python proxy/SDK, https://github.com/BerriAI/litellm): one OpenAI-style interface to 100+
  providers, spend tracking, budgets, fallbacks. Heavy for a light desktop app; optional external sidecar.
- **OpenRouter**: hosted router, one key, unified billing; adds a third party in the data path.
- **Rust crates**: `genai` (https://github.com/jeremychone/rust-genai, multi-provider chat/stream client, light),
  `rig` (https://github.com/0xPlayground/rig, agent/RAG framework, larger), `async-openai` (OpenAI-only,
  usable against compat endpoints). If the stack is Rust/Tauri, `genai` is the closest fit for "plain API chat"
  mode; the agent loop itself should come from the CLIs, not be rebuilt.
- Cost data: keep a dated price table (the workflow already has one for metrics) rather than depend on a router.

## 5. GitHub control surface

Rate limits, verified [V] https://docs.github.com/en/rest/using-the-rest-api/rate-limits-for-the-rest-api:
unauthenticated 60/h per IP; user tokens (PAT, OAuth app, GitHub App user-to-server) 5,000/h per user; GitHub App
installation 5,000/h minimum (scales to 12,500 [non-Enterprise]); `GITHUB_TOKEN` in Actions 1,000/h per repo;
secondary limits: 100 concurrent requests, 900 REST points/min per endpoint, 2,000 GraphQL points/min,
content-creating requests about 80/min and 500/h; honor `x-ratelimit-reset` and `retry-after`. GraphQL has its own
point budget (5,000 points/h per user [U]); use ETags / conditional requests, which return 304 and are free
against the primary limit [U].

Auth options [U unless noted]:
- **Device flow** (OAuth app or GitHub App, no client secret needed, ideal for a desktop app):
  https://docs.github.com/en/apps/oauth-apps/building-oauth-apps/authorizing-oauth-apps#device-flow
- **Fine-grained PAT**: per-repo, per-permission, expiring; good default for a single-user local tool; some APIs
  not covered (for example certain org/Projects v2 and packages cases, check the permissions table).
- **GitHub App** (user-to-server tokens with expiry): best least-privilege story and higher limits; needs app
  registration and distribution of a client id. Recommended long-term for a shipped ADE.
- **`gh` CLI**: reuse the user's existing login (`gh auth token`) as a zero-setup path; `gh api` reaches REST and
  GraphQL, `gh` has porcelain for most areas below. Do not store tokens outside the OS keychain.

Coverage map (value for a local ADE):

| Area | REST / GraphQL / gh | Notes | Value |
|---|---|---|---|
| Repos | REST `/repos`, `gh repo` | clone, create, fork, visibility, topics, contents API | High |
| Branches, protection, rulesets | REST branches, `/branches/{b}/protection`, `/rulesets`; `gh api` (no porcelain for rulesets) | read to know whether a push to main will be refused; needs admin to write | High (read), Medium (write) |
| Pull requests | REST `/pulls`, GraphQL (review threads, merge queue, auto-merge), `gh pr` | core of the loop: create, diff, files, checks, merge | High |
| Reviews and comments | REST reviews + review comments, GraphQL `reviewThreads` (resolve/unresolve is GraphQL-only [U]) | inline comments mapped to diff lines; send to agent | High |
| Issues | REST `/issues`, GraphQL, `gh issue` | task source; assign to agent, link to branch | High |
| Projects v2 | GraphQL only (`projectV2`), `gh project` | boards/fields; fine-grained PAT support limited [U] | Medium |
| Actions runs, logs, artifacts | REST `/actions/runs`, jobs, `/logs` (zip), artifacts, workflow dispatch, rerun; `gh run`, `gh workflow` | CI status, failed-job logs for the agent, re-run | High |
| Checks and statuses | REST checks/statuses, GraphQL `statusCheckRollup` | gate for "ready to merge" | High |
| Releases | REST `/releases`, assets; `gh release` | publish flow | Medium |
| Packages | REST packages API | rarely needed locally | Low |
| Pages | REST `/pages` | rarely needed | Low |
| Security alerts | REST code scanning, Dependabot, secret scanning alerts; GraphQL vulnerability alerts | surface before merge; some need security_events scope | Medium |
| Codespaces | REST `/codespaces`; `gh codespace` | competes with local-first idea; useful for remote runs | Low |
| Notifications | REST `/notifications` (polling with `Last-Modified`/`X-Poll-Interval`), `gh api` | feed for the approval/attention queue; classic PAT or app scopes needed [U] | Medium |
| Discussions | GraphQL only, `gh` has no porcelain [U] | low value for coding loop | Low |
| Gists | REST `/gists`, `gh gist` | share logs/snippets | Low |
| Webhooks | REST `/hooks`; needs a public URL | a local app has no inbound address: use polling/ETag, or `gh webhook forward` (an extension, [U]), or a relay | Medium (via polling) |
| Copilot coding agent | assign issue to Copilot; agent tasks API **[U]** | mirror remote agent runs in the UI | Medium |
| Events, search, code search | REST `/events`, `/search/*` | search has a low separate limit (30/min authenticated [U]) | Low |

Reading order for details: https://docs.github.com/en/rest and https://docs.github.com/en/graphql .

## 6. MCP in the ADE

Spec [V] https://modelcontextprotocol.io/specification/2025-11-25 : JSON-RPC 2.0, stateful connections with
capability negotiation. Servers offer resources, prompts, tools; clients may offer sampling, roots, elicitation.
Spec mandates explicit user consent before tool invocation and for sampling, and says tool annotations are
untrusted unless from a trusted server.

- **ADE as MCP client (host)**: let the user attach MCP servers (GitHub MCP server, filesystem, browsers,
  docs) to API/local-model chats where the ADE owns the loop. For CLI agents, do not duplicate: pass MCP config
  through to the agent (`claude --mcp-config`, Codex `config.toml`, ACP `session/new` mcpServers [U]) and show what
  loaded (Claude `system/init` lists `mcp_servers` and `mcp_server_errors`). [V for the Claude part]
- **ADE as MCP server**: expose the workflow to the agents themselves: read/write the hand-off log, run the
  check, list branches/sessions, ask the human a question (maps to the log's numbered questions), request a review,
  record metrics. Claude's `--permission-prompt-tool` takes an MCP tool: the ADE can be the approval UI for
  headless Claude sessions through this path. [V for the flag; design is a proposal]
- **Elicitation** gives agents a standard way to ask the user for input; the ADE should render it. [V spec]
- Security: MCP tools are arbitrary code execution; project `.mcp.json` runs without trust prompts under `-p`
  [V Claude headless page]; the ADE needs its own trust gate per repository.
- Transport for the ADE's own MCP server: stdio (spawned per agent) for simplicity, or localhost HTTP with a
  token for shared state across sessions [U on exact spec transport names: stdio and Streamable HTTP].

## 7. Ideas for the ADE

1. **Adapter layer with three tiers**: ACP (default, broadest), native rich adapters (Claude stream-json/SDK,
   Codex app-server), and an OpenAI-compatible "bare model" loop for local/paid APIs. One internal event model:
   message, tool call, permission request, diff, plan, usage, error.
2. **Session = worktree + agent + task id + branch** (the workflow already uses one branch per session and
   task ids like F0/D12). The hand-off log (`docs/handoff.md`) is a first-class panel: show it, update it, and
   run the project checks (`ci-local`, `handoff preflight`) from the UI.
3. **Approval inbox**: all pending permission requests across sessions in one queue, with allow once/always rules
   stored per project, OS notifications, and deny-by-default when the app is closed.
4. **Review view**: diff per session with inline comments that are sent back to the agent; commit/push buttons
   respect the workflow's review mark and "to main only when confirmed".
5. **Usage strip**: per-session cost from Claude `result` / Codex `turn.completed` / Gemini `result` stats, a daily
   total from the existing metrics ledger, rate-limit status where the agent exposes it (Codex
   `account/rateLimits/read`), and local-model VRAM bar from `/api/ps` plus OS GPU stats.
6. **GitHub via `gh` first, device-flow GitHub App later**: start with the user's `gh` login, polling with ETags,
   a PR/CI/issues dashboard; add rulesets read, notifications feed, Projects v2 later.
7. **MCP server for the workflow** so any agent can read the log, ask numbered questions and report status
   without the ADE special-casing each CLI.
8. **Light**: native shell (Tauri/Rust or similar; stack decision is F0's), no bundled model runtime, no bundled
   agents; spawn what the user installed. Terminal view (PTY) kept as fallback for anything without a structured
   protocol.
9. **Checkpoints**: snapshot before each agent turn (git stash/ref in the worktree) for one-click rollback.
10. **Recipes**: reusable task templates (goose-style) mapped to the workflow's skills.

## 8. Open risks

- **R1 Subscription terms**: Anthropic says developers building products, including with the Agent SDK, should use
  API keys; end users may sign in to the unmodified binary. A GUI that spawns `claude` per user is closest to the
  allowed pattern, but is not explicitly blessed; do not touch OAuth tokens; consider asking Anthropic. [V]
  Same question for ChatGPT/Codex and Google login: **[U]**, unresolved.
- **R2 Protocol churn**: stream-json fields, Codex app-server (experimental flag), opencode's "experimental" HTTP
  surface and ACP all change; pin versions, feature-detect (Claude `capabilities`), keep adapters thin and tested
  against recorded transcripts.
- **R3 Untrusted repo content**: hooks, `.mcp.json`, skills and CLAUDE.md run under headless modes without a trust
  dialog [V]; the ADE must add a trust gate and show what will load.
- **R4 Permission semantics differ** between agents (modes, sandboxes, allow rules); a unified UI risks implying
  safety that a given agent does not enforce. Show the agent's native mode verbatim.
- **R5 Cost figures are estimates** [V for Claude]; subscription users have no per-token cost, only limits.
- **R6 GitHub limits**: secondary limits (content creation, 100 concurrent) can throttle a multi-session ADE
  that polls; use ETags, one shared poller, backoff on `retry-after`. [V]
- **R7 No inbound webhooks** on a local app: everything is polling or a relay.
- **R8 Windows/macOS/Linux differences** (worktree paths, PTY, keychain, GPU stats) cannot be declared tested from
  this machine; track as pending per the project rules.
- **R9 Licences**: copying code from Zed (GPL/AGPL parts), Claude Squad (AGPL) or others is a licence decision;
  copy ideas, read licences before reuse. **[U]**
- **R10 Unverified material** in this document (all **[U]** items, and all of section 2 and most of 3-4) must be
  confirmed against primary pages before it drives a decision.
