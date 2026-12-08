# Approvals: how each agent stops before an edit or a shell command (T8)

Research for T8. Question: how can the ADE stop an agent before every file edit and shell command, answer through ACP
`session/request_permission`, and run the repo's guard scripts first? Date: 2026-12-07. Primary sources only.
Marks: **[V]** verified against the URL given, **[U]** not verified. The Claude stream framing, `can_use_tool` fields and
response shapes are in `acp-and-claude-stream.md` section C and are not repeated here.

## Summary

| Agent | Setting that makes every edit and shell command ask | Caveat |
|---|---|---|
| Claude Code | Default mode (`-p` starts in it since v2.1.302), no allow rules, plus explicit `ask` rules `Edit`, `Write`, `Bash` (or a PreToolUse hook) | Read-only Bash and reads inside the working dirs never ask; project allow rules resolve before the prompt tool |
| Gemini CLI | Mode `default` (via `session/set_mode` or `general.defaultApprovalMode`); `tools.confirmationRequired` as a backstop | No `rawInput` in its permission request |
| opencode | Rules `edit` -> ask and `shell` -> ask (default policy allows everything) | Exact config syntax [U]; last matching rule wins |
| Codex (codex-acp) | None exists. `read-only` mode asks for edits; sandboxed commands run unasked | The ADE needs its own gate for commands |

## Q1. Claude Code headless (`-p`, stream-json, `--permission-prompt-tool stdio`)

### Order of evaluation [V] https://code.claude.com/docs/en/agent-sdk/permissions

1. PreToolUse hooks (a hook `allow` does not skip deny/ask rules).
2. Deny rules (deny even in `bypassPermissions`; the prompt tool is not called).
3. Ask rules (go to the prompt tool, even in `bypassPermissions`).
4. Permission mode.
5. Allow rules (include auto-approved reads in the working dirs and read-only Bash).
6. `canUseTool` / `--permission-prompt-tool`, only if nothing before resolved the call.

Answers:
- **Rules and hooks are applied before the prompt tool**: yes [V]. Also https://code.claude.com/docs/en/permissions
  ("deny, then ask, then allow").
- **`can_use_tool` is called on "ask" only**, meaning an ask-rule match or an unresolved call. Auto-approved calls never
  reach it [V]. `AskUserQuestion` and `ExitPlanMode` always reach it [V].
- **Hook decisions** [V] https://code.claude.com/docs/en/hooks: PreToolUse returns `permissionDecision`
  allow/deny/ask/defer in `hookSpecificOutput`. Exit code 2 blocks even if the JSON says allow. Across hooks:
  deny > defer > ask > allow. A hook `allow` cannot approve `rm`/`rmdir` on critical paths and has no effect on edits in
  plan mode. `defer` works only in `-p` with one tool call.
- **Hook input fields** [V]: Bash `command, description, timeout, run_in_background`; Edit `file_path` (absolute),
  `old_string, new_string, replace_all`; Write `file_path, content`.

### Do project hooks run in `-p`? Yes [V] https://code.claude.com/docs/en/permissions

Section "What runs before you trust a folder": with the folder never trusted, `claude -p` still uses settings hooks, `env`
and `.mcp.json` servers (connected without asking). It does NOT use project `permissions.allow` or `additionalDirectories`.
It does not use project subagent frontmatter hooks, `@skills-dir` plugins, `extraKnownMarketplaces` or `headersHelper`.
A "workspace has not been trusted" warning goes to stderr. Trust by hand: `projects["<path>"].hasTrustDialogAccepted=true`
in `~/.claude.json`. Mitigations: `--setting-sources user`, `--bare`, `--settings '{"disableAllHooks":true}'`.
Consequence: the project's own hooks are the ADE's first line only if the ADE trusts them; they are code from the repo.

### Modes [V] https://code.claude.com/docs/en/agent-sdk/permissions

| Mode | Effect |
|---|---|
| `default` (alias `manual`) | Needs approval unless a rule, hook or prompt tool approves. `-p`/SDK starts here from v2.1.302 |
| `acceptEdits` | Auto-approves Edit/Write/NotebookEdit and mkdir/touch/rm/mv/cp/sed inside the working dirs |
| `plan` | Edits go to the prompt tool even if an allow rule matches |
| `auto` | Classifier decides |
| `dontAsk` | Auto-denies, never calls the prompt tool |
| `bypassPermissions` | Approves all except explicit ask rules, AskUserQuestion, critical-path rm |

**Guarantee that every Edit/Write/Bash reaches a rule or the prompt tool**: `default` mode with no allow rules, never
`acceptEdits`/`bypassPermissions`. Exceptions: read-only Bash and in-dir reads run unasked; a project allow rule resolves a
call first (not applied in `-p` on an untrusted folder, but applied once trusted). Strongest form: explicit `ask` rules for
`Edit`, `Write`, `Bash` (honored even in bypass) or a PreToolUse hook the ADE injects (runs in every mode). Using
`--setting-sources`/`--bare` changes which allow rules apply.

### `updatedPermissions` [V] https://code.claude.com/docs/en/agent-sdk/user-input

An allow response may carry `updatedPermissions`; the "approve and remember" pattern echoes `permission_suggestions` whose
destination is `localSettings`. Entry types (https://code.claude.com/docs/en/hooks): addRules, replaceRules, removeRules,
setMode, addDirectories, removeDirectories; rules are `{toolName, ruleContent?}` with behavior allow/deny/ask.
Destinations: `session` (memory), `localSettings` (`.claude/settings.local.json`, at the git root), `projectSettings`
(`.claude/settings.json`), `userSettings` (`~/.claude/settings.json`). `bypassPermissions` is never saved as `defaultMode`.
Interactive "don't ask again" for Bash is saved to `.claude/settings.local.json`; file-edit approvals last for the session
only [V] https://code.claude.com/docs/en/permissions. Acceptance of `updatedPermissions` over the stdio CLI path: [U]
(same open item as `acp-and-claude-stream.md`). The ADE should use `session` destination or none, and keep "always" in its own store.

### TodoWrite [V] https://code.claude.com/docs/en/tools-reference

Permission required: No. It is off by default in favor of TaskCreate/TaskGet/TaskList/TaskUpdate (also No);
`CLAUDE_CODE_ENABLE_TASKS=0` re-enables it. Observed `can_use_tool` for TodoWrite contradicts the docs [U: version or
non-interactive host quirk]. Recommendation: auto-allow TodoWrite and Task* in the client.

## Q2. Gemini CLI, opencode, codex-acp

### Gemini CLI (`gemini --acp`) [V] https://github.com/google-gemini/gemini-cli/blob/main/docs/cli/acp-mode.md

- Modes (source `packages/cli/src/acp/acpUtils.ts`, `buildAvailableModes`) [V]: `default` (prompts), `auto_edit`
  (auto-approves edits), `yolo` (all), `plan` (read-only, only if plan enabled). Set with `session/set_mode`.
- Settings [V] docs/reference/configuration.md: `general.defaultApprovalMode` (default/auto_edit/plan), flag
  `--approval-mode`, `security.disableYoloMode`, `tools.allowed` (skips confirmation), `tools.exclude`,
  `tools.confirmationRequired` (always confirm, takes precedence).
- Policy engine [V] docs/reference/policy-engine.md: allow/deny/ask_user; read-only tools allowed, `write_file` and
  `run_shell_command` default to ask_user. The workspace policy tier `.gemini/policies` is currently disabled.
- Which calls send `request_permission` [V, source `acpSession.ts`]: any tool whose `shouldConfirmExecute` returns details
  (edit, shell, MCP). The request carries `toolCallId, status, title, content` (diff with path/oldText/newText for edits),
  `locations, kind`, and `_meta['gemini-cli'].mcp {server_name, tool_name}`.
- **No `rawInput`** in Gemini's request [V, source]. The shell command is only in `title`/description (exact title [U]).
  Options come from `toPermissionOptions`; `enablePermanentToolApproval` controls "always".
- Every edit and shell command asks: mode `default` [V]. Read-only mode: `plan`.

### opencode (`opencode acp`) [V] https://opencode.ai/docs/acp/ , https://opencode.ai/docs/permissions/

- Permissions are an ordered list of `{action, resource, effect}`; effects allow/deny/ask; no match means ask; last
  matching rule wins; a deny from any matching resource blocks. Actions: read, edit (write and patch too), glob, grep,
  shell, webfetch, websearch, external_directory, subagent, skill, question, execute, MCP `<server>_<tool>`. V1 names
  were `permission`, `bash`, `task`; the fetched config page names the key `permissions` [V].
- Default base policy allows `*` (asks only for `*.env*`), so the default does NOT ask for edits or commands [V].
  To ask for everything: `edit` -> ask and `shell` -> ask (V1: `bash`). Exact syntax and a `*`-ask rule placed last: [U].
- ACP options: `once`, `always`, `reject` (kinds allow_once, allow_always, reject_once); "always" only when `ask.save` is
  non-empty; diff content when previewable; cancelling a prompt rejects pending requests [V docs].
- Source (`cli-rs/crates/acp/src/permission.rs`, `tools.rs`, anomalyco/opencode `dev`) [V]: `raw_input` is the tool input.
  Shell: `command` (or `cmd`), `cwd` added if no `cwd`/`workdir`; title is the command. Edit/write/read: `file_path`;
  patches use hunks. Kinds: shell->execute, edit/patch/write->edit, webfetch->fetch, read->read, grep/glob->search.
  Other rawInput key names: [U].
- Read-only: the `plan` agent denies edits [V docs].

### codex-acp [V] https://github.com/zed-industries/codex-acp (archived; now agentclientprotocol/codex-acp, npm `@agentclientprotocol/codex-acp`)

| Mode id | Approval policy | Sandbox |
|---|---|---|
| `read-only` | on-request | read-only |
| `workspace-write` | on-request | workspace-write |
| `agent` (default, "Auto review") | on-request, reviewer auto_review | workspace-write |
| `agent-full-access` | never | danger-full-access |

- Source `src/AgentMode.ts` [V]. Custom `permission-profile:<id>` modes also exist. Set with `session/set_mode` or
  `session/set_config_option` (`mode`) in ACP v1, config option only in v2; initial mode via env `INITIAL_AGENT_MODE`
  [V] docs/permission-profiles.md.
- Policies [V] https://learn.chatgpt.com/docs/agent-approvals-security: `on-request`, `never`, `granular`; `untrusted`
  is retired and can stop the client from starting.
- **No mode makes every shell command ask**: with on-request, sandbox-allowed commands run unasked; edits ask only in
  `read-only`. Execpolicy rules might add asks [U, not fetched]. The ADE must gate commands by other means (for example
  hooks, once verified) or treat Codex as a weaker guarantee.
- Request shape [V] docs/air-extensions.md: command approvals are kind `execute` with `rawInput {command, cwd}`; file
  changes are kind `edit` with diff in `content`, paths in `locations`, no file text in rawInput (its keys [U]); options
  come from Codex `availableDecisions` and the client must return an advertised `optionId`.

## Q3. Repo files each agent loads (what a trust gate must list)

| Agent | Files loaded from the repo | Own trust gate |
|---|---|---|
| Claude Code | `CLAUDE.md` [U: not re-verified], `CLAUDE.local.md`, `.claude/CLAUDE.md`, `.claude/rules/` (Q-223) [U, 2026-12-07], `.claude/settings.json` (rules, hooks, env, helpers, additionalDirectories), `.claude/settings.local.json`, `.mcp.json`, project skills (`allowed-tools`, hooks), project subagents `.claude/agents` (hooks, `mcpServers`, Q-214) [U, 2026-12-07], the script a hook command line runs, from these settings or `~/.claude/settings.json`, which get `CLAUDE_PROJECT_DIR` (Q-222) [U, 2026-12-07: https://code.claude.com/docs/en/hooks not re-fetched], `@skills-dir` plugins, `extraKnownMarketplaces`, `headersHelper` | Interactive dialog; in `-p` it never shows. Hooks, env and `.mcp.json` are used anyway; allow rules are skipped [V] |
| Gemini CLI | `.gemini/settings.json`, `.env`, MCP servers, extensions, `.gemini/extensions`, custom `.toml` commands in `.gemini/commands` (Q-214) [U, 2026-12-07], `GEMINI.md` and the files `context.fileName` (older `contextFileName`) names in the workspace's, the user's or the system's settings (Q-223) [U, 2026-12-07: https://github.com/google-gemini/gemini-cli/blob/main/docs/reference/configuration.md not re-fetched], the script a hook command line runs, from these settings or `~/.gemini/settings.json`, which get `GEMINI_PROJECT_DIR` (Q-222) [U, 2026-12-07: gemini-cli docs/hooks not fetched], `.gemini/policies` (disabled) | `security.folderTrust.enabled`; untrusted skips all of that. Headless + untrusted + enabled throws `FatalUntrustedWorkspaceError`; bypass `--skip-trust` or `GEMINI_CLI_TRUST_WORKSPACE=true`. Default of the flag conflicts across two docs [U]. ACP behavior [U] [V for the rest] https://github.com/google-gemini/gemini-cli/blob/main/docs/cli/trusted-folders.md |
| opencode | `opencode.json(c)` or `.opencode/opencode.json(c)` (searched up to the root), `.opencode/{agents,commands,skills,plugins}`, `AGENTS.md` (every one up the tree; `CLAUDE.md` where none), `instructions` globs/URLs, `mcp.servers`, skills from `.opencode/skills`, `.claude/skills`, `.agents/skills`; `~/.claude/CLAUDE.md` if no global AGENTS.md [V] | No trust prompt found [U]. Disable: `OPENCODE_DISABLE_PROJECT_CONFIG=1`, `OPENCODE_DISABLE_CLAUDE_CODE=1` (CLAUDE.md and `.claude` skills) [V] https://opencode.ai/docs/config/ , /rules/ , /skills/ |
| Codex | `.codex/config.toml` (root down to cwd, closest wins; sets approval, sandbox, MCP), project hooks and rules in `.codex/`, `AGENTS.md` [U: page not fetched], skills [U] | Project `.codex/` layers load only if the project is trusted; `trust_level = "untrusted"` skips config, hooks and rules; may start in `read-only` until trusted [V] https://learn.chatgpt.com/docs/config-file/config-basic . ACP skip behavior [U]; codex-acp has `CodexHookTrust.ts` [U, filename only] |

Trust-gate recommendation: list, for all four agents whichever are offered (Q-216), every path above that exists in the repo (only inside the workspace, Q-215; a symlink or hook script leaving it is listed as "outside the workspace: <target>, its content is not checked", Q-222, Q-224), show it with its hash, and require
the person's confirmation before the first session; re-ask when a hash changes. Run Claude with `--setting-sources user`
plus ADE-injected settings when the repo is not trusted.

## Open items

- [U] Claude `updatedPermissions` on the stdio wire; the TodoWrite observation.
- [U] opencode exact config syntax for ask-all; other rawInput keys.
- [U] Codex execpolicy asks, AGENTS.md and skills loading; trust behavior in ACP.
- [U] Gemini shell title format; folderTrust default; ACP trust behavior.
