# Recordings of `claude`

Made by [`tools/record-claude.py`](../../../../../tools/record-claude.py) for T6 (done-when 14 of
[`docs/tasks/T6.md`](../../../../../docs/tasks/T6.md)).

- **Version:** `claude` 2.1.337
- **Date:** 2026-12-05, Linux; model `claude-haiku-5-5` (alias `haiku`)
- **Command:** `python3 tools/record-claude.py` (all cases; name some to record only those). For each case, in a new
  throwaway git repo holding `notes.txt`, it runs:

  ```
  claude --output-format stream-json --verbose --input-format stream-json --include-partial-messages \
    --permission-prompt-tool stdio --setting-sources project --strict-mcp-config --safe-mode \
    --disable-slash-commands --no-session-persistence --permission-mode manual --model haiku
  ```

  The flags up to `stdio` are the adapter's; the rest only keep the person's setup out of the recording. `todo` adds
  `--tools Read,TodoWrite` and sets `CLAUDE_CODE_ENABLE_TASKS=false`. The variables of an enclosing Claude Code
  session (`CLAUDECODE`, `CLAUDE_CODE_*`) are removed.

## Format

One JSON object per line: `{"dir":"in"|"out","line":{…}}`. `in` is written to claude's stdin, `out` read from its
stdout, in the order the script sent and received them.

| File | Case |
|---|---|
| `text.jsonl` | a text reply |
| `read.jsonl` | a `Read`, which asks no permission inside the folder |
| `edit_allowed.jsonl` | a `Read`, then an `Edit` allowed |
| `write_denied.jsonl` | a `Write` of a new file denied |
| `bash.jsonl` | a `Bash` allowed |
| `todo.jsonl` | a `TodoWrite` |
| `interrupt.jsonl` | `interrupt` sent after the second text delta |

## Replaced or left out

Paths (`/work/repo`), UUIDs and API ids (numbered per file, equal ids stay equal), thinking signatures and
timestamps hold placeholders; streamed deltas of a block that held one are split again, so their boundaries differ.
`system/init` keeps `cwd`, `session_id`, `uuid`, `tools` (no MCP ones), `model`, `permissionMode`,
`claude_code_version`, `capabilities` and `apiKeySource`; its lists of the setup are empty and its other keys are
left out. `rate_limit_event.rate_limit_info` keeps only a fixed `status`; `result.credential_expires_at` is removed.
What follows a replaced Windows path takes forward slashes, and long base64 runs become `opaque-placeholder`. The
script's samples are in [`tools/test_record_claude.py`](../../../../../tools/test_record_claude.py), run by
`claude_fixtures.rs`.

## What the wire does, beyond the research (2.1.337, 2026-12-05)

Compared with section C of [`docs/research/acp-and-claude-stream.md`](../../../../../docs/research/acp-and-claude-stream.md):

- No `initialize` control request is needed: `can_use_tool` arrives after a bare user line. None was sent, so no
  `initialize` response is recorded.
- The adapter's flags work without `-p` when stdin and stdout are pipes.
- `can_use_tool` carries `tool_name`, `display_name`, `input`, `description`, `permission_suggestions`
  (`setMode`, `addRules`, `addDirectories`) and `tool_use_id`; `Bash` adds `blocked_path`. No `title`,
  `decision_reason` or `agent_id` appeared. Its `request_id` is a UUID. It arrives after the `assistant` line of the
  call and that message's `message_stop`.
- `interrupt` is answered `{"subtype":"success",…,"response":{"still_queued":[]}}`; then come an `assistant` line
  with `"aborted":true`, a `user` line with the text `[Request interrupted by user]`, `content_block_stop`,
  `message_delta`, `message_stop` (with `abandoned_blocks`) and a `result` with subtype `error_during_execution`,
  `is_error` true, `terminal_reason` `aborted_streaming`, `stop_reason` null, an `errors` list and **no `result`
  text**. After stdin closes, `claude` then exits with status 1 (0 in the other cases).
- Lines the research does not list: `system` with subtype `status` (`"status":"requesting"`) and
  `rate_limit_event`.
- Extra fields: `assistant.wire_tool_inputs`, `assistant.request_id`, `stream_event.api_message_id` and
  `thinking_display`, `user.tool_use_result` and `tool_result_meta` (who decided: `config`, `user_temporary`,
  `user_reject`), `result.permission_denials[]` as `{tool_name, tool_use_id, tool_input}`.
- A `tool_result` has a string `content`; `is_error` is absent from the successful `Read` and `Edit`, false for
  `Bash`, true when denied.
- `permissionMode` in `init` is `default` with `--permission-mode manual`.
- This haiku session offers no `Grep`, `Glob`, `WebFetch`, `MultiEdit` or `TodoWrite` tool by default (see
  `init.tools`). `TodoWrite` needed both `--tools` naming it and `CLAUDE_CODE_ENABLE_TASKS=false`; with only one of
  the two it was not offered. The adapter's launch (done-when 7) sets neither.
- No file here holds thinking. A discarded run with only the variable did: its `thinking` text was empty (a
  `signature`, and `system` lines with subtype `thinking_tokens`), so a test of thought chunks needs hand-made lines.
