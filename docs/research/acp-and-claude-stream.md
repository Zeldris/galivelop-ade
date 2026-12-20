# Research: ACP client core and the Claude Code stream-json adapter (T6)

Checked 2026-12-05 against primary sources. [V] = verified on the cited page or file; [U] = not verified.
Complements `docs/research/agent-tools.md` 1.1, 1.2, 8 (turns its [U] items into [V] where possible).

## A. ACP protocol

- Transport [V]: JSON-RPC 2.0 over stdio; client launches the agent as a subprocess. UTF-8; messages delimited by `\n` and
  MUST NOT contain embedded newlines; stdout carries only ACP messages, stderr is free-form logs; shutdown = close stdin then
  terminate the process. Streamable HTTP is "still being specified in a separate RFD". https://agentclientprotocol.com/protocol/transports
- Overview [V]: paths are absolute, line numbers 1-based. https://agentclientprotocol.com/protocol/overview
- Protocol version [V]: a single integer (MAJOR); stable value is `1` (`protocolVersion: 1`). Client sends the latest it
  supports; agent echoes it or answers its own latest; client must close if it cannot speak the answer.
  https://agentclientprotocol.com/protocol/initialization . A draft v2 exists (docs site has `/protocol/v2/...`; Rust SDK
  README: "Draft protocol v2" behind `unstable_protocol_v2`) [V] https://github.com/agentclientprotocol/rust-sdk . Build for v1.
- Agent methods [V] (overview page): baseline `initialize`, `authenticate`, `session/new`, `session/prompt`; optional
  `session/load` (needs `loadSession`), `session/resume` (needs `sessionCapabilities.resume`), `session/close`, `session/set_mode`,
  `logout`; notification `session/cancel` (client -> agent).
- Client methods [V]: baseline `session/request_permission`; optional `fs/read_text_file`, `fs/write_text_file`
  (capabilities `fs.readTextFile`/`fs.writeTextFile`), `terminal/create|output|wait_for_exit|kill|release` (capability
  `terminal`), `elicitation/create`; notification `session/update`.
- Initialize [V]: request `{protocolVersion, clientCapabilities, clientInfo{name,title,version}}`; result
  `{protocolVersion, agentCapabilities, agentInfo, authMethods}`. Client caps (all optional, omitted = unsupported):
  `auth.terminal`, `fs.*`, `terminal`, `elicitation{form,url}`, `plan`, `session.configOptions.boolean`, `session.compaction`,
  `session.notices`, `subagents`. Agent caps: `loadSession`, `promptCapabilities{image,audio,embeddedContext}` (text and
  resource_link mandatory), `mcpCapabilities{http,sse}`, `auth.logout`, session caps (`delete`, `additionalDirectories`,
  `systemPrompt`).
- Authenticate [V] https://agentclientprotocol.com/protocol/authentication : `authMethods` entries have `id` and `type`
  (`agent` default; `terminal`). `agent`: client calls `authenticate {methodId}` -> `{}`. `terminal`: client itself runs the
  agent program interactively with the entry's `args`/`env`, then reconnects and re-initializes (no `authenticate` call).
  `session/new` may fail with `auth_required` until done. An `env_var` type is mentioned but undefined on that page [U].
- session/new [V] https://agentclientprotocol.com/protocol/session-setup : `{cwd (absolute), mcpServers[]}` -> `{sessionId}`.
  mcpServers: stdio required (`name,command,args,env`), http/sse optional. `session/load`: `{sessionId,cwd,mcpServers}`; agent
  replays history as `session/update` (`user_message_chunk`, `agent_message_chunk`...) and answers only after replay.
- session/prompt [V] https://agentclientprotocol.com/protocol/prompt-turn : `{sessionId, prompt: ContentBlock[]}` ->
  `{stopReason}`. Stop reasons: `end_turn`, `max_tokens`, `max_turn_requests`, `refusal`, `cancelled`.
- session/update variants [V] (same page): `user_message_chunk`, `agent_message_chunk`, `agent_thought_chunk`, `tool_call`,
  `tool_call_update`, `plan` (+ `plan_update`, `plan_removed` if client advertises `plan`), `available_commands_update`,
  `current_mode_update`, `config_option_update`, `session_info_update`, `usage_update`, plus capability-gated `notice`,
  `compaction_*`, `subagent_update`, `session_message*`. Updates can arrive outside a turn (history replay, commands).
- Cancel [V]: client sends `session/cancel {sessionId}`; must mark unfinished tool calls cancelled and answer every pending
  `session/request_permission` with outcome `cancelled`; agent finishes with stop reason `cancelled` (not an error); client
  keeps accepting late tool_call_updates.
- Tool calls [V] https://agentclientprotocol.com/protocol/tool-calls : `tool_call` requires `toolCallId`, `title`; optional
  `name, kind, status (default pending), content[], locations[], rawInput, rawOutput`. `tool_call_update`: only `toolCallId`
  required; `content`, when sent, replaces the whole array. Kinds: `read edit delete move search execute think fetch
  switch_mode other`. Statuses: `pending in_progress completed failed`.
- Diffs [V]: content item `{type:"diff", path (absolute), oldText (null for new file), newText}`. Other content items:
  `{type:"content", content: ContentBlock}`, `{type:"terminal", terminalId}`, `{type:"session", sessionId}`. `locations`:
  `{path, line?}` display-only.
- Permission [V]: agent -> client `session/request_permission {sessionId, toolCall: ToolCallUpdate, options: PermissionOption[]}`;
  option `{optionId, name, kind: allow_once|allow_always|reject_once|reject_always}` (kind = UI hint only; agent owns
  remembering). Response `{outcome:{outcome:"selected", optionId}}` or `{outcome:{outcome:"cancelled"}}`.
- fs [V] https://agentclientprotocol.com/protocol/file-system : `fs/read_text_file {sessionId,path,line?,limit?}` -> `{content}`;
  `fs/write_text_file {sessionId,path,content}` -> `{}` (client must create the file). Client should check paths against the
  session root set and ask before writing config-like files.
- terminal [V] https://agentclientprotocol.com/protocol/terminals : `create {sessionId,command,args?,env?,cwd?,outputByteLimit?}`
  -> `{terminalId}` (immediate); `output` -> `{output,truncated,exitStatus?}`; `wait_for_exit` -> `{exitCode,signal}`; `kill`
  (terminal stays valid); `release` (kills if running, id invalid).

## B. Rust crates (crates.io API + Cargo.toml, 2026-12-05)

- `agent-client-protocol` **5.6.1**, 2026-11-25, Apache-2.0, MSRV 1.88, ~7.1M downloads (95 versions, old ones from 2025-07).
  Repo https://github.com/agentclientprotocol/rust-sdk (Zed authors). Ships schema types re-exported AND a connection layer:
  roles (`Client`, `Agent`, `Proxy`, `Conductor`), connection builders (`Client.v1().on_receive_notification(..)
  .on_receive_request(..)`), handlers, `AcpAgent::from_str("cmd args")` spawn helper. [V] README + `examples/yolo_one_shot_client.rs`.
- Runtime [V, Cargo.toml]: NOT tied to tokio. Runtime deps are `futures` (std, async-await) and `futures-concurrency`;
  spawning via optional `process` feature uses `async-process` + `async-io` (+ `rustix`/`windows-sys`); optional `stdio`
  feature uses `blocking`. `tokio` is a dev-dependency only (examples use `#[tokio::main]` but the library does not need it).
  Features default = []; `unstable*` features gate draft surfaces; `schemars` optional. Companion crates: `-http` (HTTP/SSE,
  WebSocket, axum/reqwest/tokio side), `-rmcp`, `-derive` (exact version pin), `-conductor`, `-polyfill`, `-test`.
- Weight [V]: 10 required direct deps: `agent-client-protocol-derive`, `agent-client-protocol-schema`, `anyhow`, `futures`,
  `futures-concurrency`, `rustc-hash`, `serde`, `serde_json`, `tracing`, `uuid`; plus up to 7 optional (`async-io`,
  `async-process`, `blocking`, `rustix`, `schemars`, `shell-words`, `windows-sys`). Needs a proc-macro crate (derive).
- `agent-client-protocol-schema` **1.22.0**, 2026-11-23, Apache-2.0, MSRV 1.88. Types only (stable v1 + draft v2 modules;
  workspace has `schema/v1`, `schema/v2`). Repo https://github.com/agentclientprotocol/agent-client-protocol. 7 required direct
  deps: `anyhow`, `derive_more`, `indexmap`, `serde`, `serde_json`, `serde_with`, `strum`; optional `schemars`, `uuid`.
  `#![warn(clippy::exhaustive_enums)]` lints suggest enums are `#[non_exhaustive]` [U: not confirmed in source].
- Project MSRV check: repo toolchain 1.100.1 (AGENTS.md) >= 1.88 [V].
- Design note: crate semver moves fast (5.x in 5 months); pin exactly and wrap behind the ADE's own ACP trait.
- docs.rs not fetched (crates.io metadata + GitHub sources used instead).

## C. Claude Code stream-json bidirectional mode

Sources: Python SDK (MIT, https://github.com/anthropics/claude-agent-sdk-python `_internal/query.py`, `subprocess_cli.py`,
`types.py`) and https://code.claude.com/docs/en/headless , https://code.claude.com/docs/en/agent-sdk/streaming-vs-single-mode .
The TS SDK ships minified in the npm package; not read.

- Command the SDK builds [V, subprocess_cli.py]: `claude --output-format stream-json --verbose [...opts] --input-format stream-json`.
  Relevant flags seen: `--include-partial-messages`, `--permission-mode`, `--permission-prompt-tool <name>`, `--resume <id>`,
  `--continue`, `--session-id`, `--fork-session`, `--allowedTools`, `--disallowedTools`, `--mcp-config`, `--model`,
  `--max-turns`, `--max-budget-usd`, `--setting-sources`, `--settings`, `--add-dir`, `--include-hook-events`.
- User input line [V, SDK docs + client.py]: one JSON object per line on stdin:
  `{"type":"user","message":{"role":"user","content":"text" | [{type:"text",text},{type:"image",source:{type:"base64",media_type,data}}]},"parent_tool_use_id":null,"session_id":"default"}`
  (`session_id` optional in the docs example; optional `uuid`, `priority`, `client_composed`). Closing stdin ends input.
- Permission prompts to stdio [V, types.py `_configure_can_use_tool`]: when a `can_use_tool` callback exists the SDK passes
  `--permission-prompt-tool stdio`; the CLI then sends permission requests as control requests on stdout. It is mutually exclusive
  with a real MCP prompt tool name. Without it, in `-p` Manual mode a prompt-needing call is denied. `--permission-prompts none`
  (v2.1.259+) denies instead of asking [V] headless doc.
- Control protocol framing [V, query.py]:
  - SDK -> CLI request: `{"type":"control_request","request_id":"req_N_xxxx","request":{"subtype":...}}`; CLI answers
    `{"type":"control_response","response":{"subtype":"success"|"error","request_id":..,"response":{..}|"error":"msg"}}`.
  - Subtypes SDK sends: `initialize` (fields `hooks, agents, excludeDynamicSections, systemPromptSnapshot, skills,
    forwardSubagentText`; default timeout 60 s), `interrupt` (docs also mention `cancel_queued: true`), `set_permission_mode
    {mode}`, `set_model {model}`, `mcp_status`, `get_context_usage`, `rewind_files {user_message_id}`, `mcp_reconnect`,
    `mcp_toggle`, `stop_task`.
  - CLI -> SDK request subtypes: `can_use_tool`, `hook_callback`, `mcp_message`. Also CLI -> SDK `control_cancel_request
    {request_id}` when it abandons a pending request.
  - `can_use_tool` request fields: `tool_name, input, tool_use_id, permission_suggestions, blocked_path, decision_reason, title,
    display_name, description, agent_id`. Response body: allow `{"behavior":"allow","updatedInput":{..},"updatedPermissions"?:[..]}`;
    deny `{"behavior":"deny","message":"..","interrupt"?:true}`.
- Documentation status: the control protocol is NOT documented as a wire spec on code.claude.com. The TS reference only mentions
  the shape in passing (`{type:"control_request", request_id, request}`, `initialize`, `interrupt` with `cancel_queued`) and says
  "a client that drives the CLI's control protocol directly" is possible [V]
  https://code.claude.com/docs/en/agent-sdk/typescript . The authoritative definition is the SDK source (Python is readable).
  Treat as semi-public and version-churning: gate on `system/init.capabilities` and `claude_code_version`.
- stdout events [V]:
  - `system` / `init`: `uuid, session_id, claude_code_version, cwd, tools[], mcp_servers[], model, permissionMode, slash_commands[],
    skills[], plugins[], output_style, apiKeySource, capabilities[] (e.g. interrupt_receipt_v1, interrupt_cancel_queued_v1,
    mcp_read_resource_v1, ask_user_question_unanswered_v1), agents?, plugin_errors?, mcp_server_errors?`. Other system subtypes:
    `api_retry` (fields in headless doc), `plugin_install`, `permission_denied`, `session_state_changed`, `task_*`, hook events.
  - `stream_event` (needs `--include-partial-messages`): `{uuid, session_id, event: <raw Anthropic API stream event>,
    parent_tool_use_id}`; text deltas at `.event.delta.text` when `.event.delta.type == "text_delta"`.
  - `assistant` / `user`: Anthropic message objects with `tool_use` / `tool_result` blocks; subagent messages carry
    `parent_tool_use_id` (null = main thread). `user` also carries `tool_use_result`.
  - `result`: `subtype` (`success` or error subtypes such as `error_during_execution`), `is_error, duration_ms, duration_api_ms,
    num_turns, session_id, stop_reason, total_cost_usd, usage, modelUsage, result, structured_output, permission_denials[],
    errors[], terminal_reason` [V, ResultMessage in types.py]. Cost is a client-side estimate and cumulative across `--resume`.
  - Find results by `type`: a task notification can follow a result and start another turn [V headless].
- Interrupt [V]: send `control_request {subtype:"interrupt"}`; the response in flight ends with a `result` of subtype
  `error_during_execution` (`terminal_reason` `aborted_streaming`/`aborted_tools`); session stays open for the next user line.
  SIGINT also ends the turn; SIGTERM leaves it unfinished and writes no result (exit 143) [V headless]. Closing stdin cancels a
  pending permission prompt.
- Resume [V]: `--resume <session_id>` (or path to the .jsonl transcript), `--continue`; session id is on `init` and `result`.
- Untrusted repos [V]: `-p` / stream-json without `--bare` loads project hooks and `.mcp.json` with no trust dialog (R3 stands).
  `--bare` ignores OAuth/keychain, needs `ANTHROPIC_API_KEY`.

## D. zed claude-code-acp and successor

- `zed-industries/claude-code-acp` redirects (HTTP 301) to https://github.com/agentclientprotocol/claude-agent-acp [V]. npm
  `@agentclientprotocol/claude-agent-acp` 0.115.0; Apache-2.0; active (pushed 2026-12-05). TypeScript, depends on
  `@anthropic-ai/claude-agent-sdk` pinned (0.3.333) [V package.json].
- It uses the Agent SDK, which spawns the `claude` CLI [V]: binary chosen by `CLAUDE_CODE_EXECUTABLE`, else a CLI shipped next to
  the standalone executable (release archives hold `claude-agent-acp` + `claude`), else the SDK's platform package (`src/claude-cli.ts`).
  A user-supplied CLI must be >= 2.1.328 because MCP servers/settings travel in the `initialize` control request.
- Tool mapping [V, `src/tool-calls/reporters/*.ts`]: Read -> `read`; Edit/Write/NotebookEdit -> `edit`; Bash -> `execute`;
  Grep/Glob -> `search`; WebFetch/WebSearch -> `fetch`; Task/agent -> `think`; plan-mode tools -> `switch_mode`; rest `other`.
  Write -> `{type:"diff", path, oldText:null, newText:content}`; Edit -> `{type:"diff", path, oldText:old_string||null,
  newText:new_string}`; a PostToolUse hook later replaces it with the real diff; an extra git-patch extension is opt-in.
- Permissions [V, `src/permissions/*`]: SDK `canUseTool` callback -> `client.requestPermission` (ACP `session/request_permission`)
  with options built per tool (`buildEditPermissionOptions`, ...); the selected `optionId` is decoded back into a SDK
  `PermissionResult` (allow/deny + updated permissions). Matches the stdio control-protocol mechanism in C.
- Implication for T6: Rust adapter can either (a) spawn this npm package/binary as an ACP agent (needs Node or its bundled
  executable; licence Apache-2.0) or (b) re-implement the mapping natively over `claude --input-format stream-json` using the
  table above. Option (b) is the ADR 0001 plan; this repo is the reference implementation to read, not to copy blindly.

## E. Terms (https://code.claude.com/docs/en/legal-and-compliance, fetched 2026-12-05) [V]

- Unchanged in substance from agent-tools.md: OAuth is for ordinary use of Claude Code and native Anthropic apps; developers
  building products "including those using the Agent SDK" should use API-key auth; no Claude.ai login in third-party apps, no
  routing through Free/Pro/Max/Ultra credentials, no collecting/storing/intermediating Claude.ai credentials or tokens.
- New explicit section "Can customers offer Claude Code in their products?": running Claude Code in your product requires the
  Commercial Terms; binary must be unmodified and no auth method removed/disabled; customers may not pay for/resell/intermediate
  usage; each end user authenticates with their own API key, Claude subscription or 3P provider credential. "Nor does it prevent
  an end user from signing in to the unmodified Claude Code binary with their own Claude subscription, including where a platform
  hosts Claude Code." Plain-text "runs Claude Code" allowed; no Claude Code/Anthropic names or logos in product name or logo.
- Net for ADR 0003: consistent. Spawning the user's own unmodified `claude` (which owns login) with the user's own plan fits the
  explicit "platform hosts Claude Code" language more clearly than before; still not an express blessing of a GUI driving
  `-p` stream-json. Keep API-key mode as the safe path.

## Open (not verified)

- Exact TS-SDK wire types (`SDKUserMessage`, `SDKResultMessage`, `SDKPermissionDenial`) from the TS reference; `permission_denials`
  entry shape; `permission_denied` system message fields. Only the Python SDK source and prose docs were read.
- The `initialize` response fields (commands, models, account). Answered for the other half (T6, 2026-12-05, `claude`
  2.1.337): `can_use_tool` needs no `initialize` control request first
  ([recordings](../../crates/gvade-core/tests/fixtures/claude/README.md)); none was sent, so no response was seen.
- Whether `control_response` for `can_use_tool` accepts `updatedPermissions` in all CLI versions (needs a recorded transcript).
- `env_var` ACP auth method definition (named, not defined on the authentication page); `session/set_mode`, `logout` details.
- Non-exhaustiveness of schema enums (matters for forward-compatible matching); docs.rs API pages not read.
- Behaviour of `AcpAgent`/connection builder under a non-tokio executor (library has no tokio dependency; only examples use it).
  Prototype before committing to Freya's runtime choice.
- Whether Anthropic accepts a GUI driving stream-json with subscription login as "ordinary individual usage" (still R1; ask Anthropic).
