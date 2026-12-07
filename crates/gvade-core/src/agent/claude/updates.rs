//! From `claude`'s lines to ACP session updates (done-when 10 of T6). Text and thinking come from the partial deltas
//! alone, tool calls from the whole `assistant` lines, their results from the `user` lines.

use std::collections::HashMap;
use std::env;
use std::fs::{self, OpenOptions};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use super::super::acp::{
    ContentChunk, CurrentModeUpdate, Diff, Plan, PlanEntry, PlanEntryPriority, PlanEntryStatus,
    SessionUpdate, ToolCall, ToolCallContent, ToolCallLocation, ToolCallStatus, ToolCallUpdate,
    ToolCallUpdateFields, ToolKind,
};
use super::super::permission::AUTO_APPROVE_WARNING;

/// The largest file whose text goes into a diff: it is read on the thread that reads `claude`.
const DIFF_BYTES: u64 = 1 << 20;

/// The `open` flag of that name, which the standard library does not give.
#[cfg(any(target_os = "linux", target_os = "android"))]
const O_NONBLOCK: i32 = 0o4000;
#[cfg(all(unix, not(any(target_os = "linux", target_os = "android"))))]
const O_NONBLOCK: i32 = 0x4;

/// The mode the adapter launches `claude` in, and the one it starts from.
pub(super) const LAUNCH_MODE: &str = "default";

/// The modes in which `claude` approves calls by itself (done-when 8 of T8), with what each lets through unasked. The
/// ask rules the adapter injects still send Edit, Write, MultiEdit, NotebookEdit and Bash to the ADE in every mode
/// (ask rules come before the mode, and `bypassPermissions` honours them). Source: Claude Code's permission docs as
/// summarised in `docs/research/approvals.md`, Q1 "Order of evaluation" and "Modes", read 2026-12-07.
const AUTO_APPROVE_MODES: [(&str, &str); 3] = [
    (
        "acceptEdits",
        "would approve edits and file commands without asking; the ADE's ask rules still send them here",
    ),
    (
        "bypassPermissions",
        "approves every tool but edits and commands without asking: MCP tools, web fetches and reads",
    ),
    (
        "auto",
        "lets a classifier approve every tool but edits and commands without asking: MCP tools, web fetches and reads",
    ),
];

/// The alias Claude Code gives `default` (same source).
const DEFAULT_ALIAS: &str = "manual";

/// Turns the lines of one session into updates.
pub(super) struct Mapper {
    cwd: PathBuf,
    /// The permission mode `claude` last reported.
    mode: String,
    /// The announced tool calls still without a result, with the diffs of their content.
    calls: HashMap<String, Vec<ToolCallContent>>,
}

impl Mapper {
    pub(super) fn new(cwd: PathBuf) -> Self {
        Self {
            cwd,
            mode: LAUNCH_MODE.to_owned(),
            calls: HashMap::new(),
        }
    }

    /// The mode update of a `system` line whose `permissionMode` differs from the last one; one that lets `claude`
    /// approve its own calls carries the warning under [`AUTO_APPROVE_WARNING`].
    pub(super) fn mode(&mut self, line: &Value) -> Option<SessionUpdate> {
        let mode = match line["permissionMode"].as_str()? {
            DEFAULT_ALIAS => LAUNCH_MODE,
            mode => mode,
        };
        if mode == self.mode {
            return None;
        }
        self.mode = mode.to_owned();
        let mut update = CurrentModeUpdate::new(mode.to_owned());
        if let Some((_, effect)) = AUTO_APPROVE_MODES.iter().find(|(name, _)| *name == mode) {
            let warning = format!("Claude is in `{mode}` mode, which {effect}.");
            update = update.meta(Map::from_iter([(
                AUTO_APPROVE_WARNING.to_owned(),
                Value::String(warning),
            )]));
        }
        Some(SessionUpdate::CurrentModeUpdate(update))
    }

    /// The updates of a line of type `kind`.
    pub(super) fn updates(&mut self, kind: &str, line: &Value) -> Vec<SessionUpdate> {
        // The messages of subagents are dropped.
        if !line["parent_tool_use_id"].is_null() {
            return Vec::new();
        }
        let blocks = line["message"]["content"].as_array().into_iter().flatten();
        match kind {
            "stream_event" => delta(&line["event"]).into_iter().collect(),
            "assistant" => blocks
                .filter(|block| block["type"] == "tool_use")
                .filter_map(|block| self.tool_use(block))
                .collect(),
            "user" => blocks
                .filter(|block| block["type"] == "tool_result")
                .filter_map(|block| self.tool_result(block))
                .collect(),
            _ => Vec::new(),
        }
    }

    fn tool_use(&mut self, block: &Value) -> Option<SessionUpdate> {
        let id = block["id"].as_str()?;
        let name = block["name"].as_str()?;
        let input = &block["input"];
        // A plan is no tool call, so its result has none to update.
        if name == "TodoWrite" {
            return plan(input);
        }
        if self.calls.contains_key(id) {
            return None;
        }
        let content = self.diffs(name, input);
        self.calls.insert(id.to_owned(), content.clone());
        Some(SessionUpdate::ToolCall(
            ToolCall::new(id.to_owned(), title(name, input))
                .kind(kind(name))
                .status(ToolCallStatus::Pending)
                .content(content)
                .raw_input(input.clone()),
        ))
    }

    /// The diffs a call shows before it runs.
    fn diffs(&self, name: &str, input: &Value) -> Vec<ToolCallContent> {
        let Some(path) = input["file_path"].as_str() else {
            return Vec::new();
        };
        let path = self.cwd.join(path);
        let edit = |edit: &Value| {
            let old = edit["old_string"].as_str()?;
            let new = edit["new_string"].as_str()?;
            Some(Diff::new(path.clone(), new).old_text(old.to_owned()).into())
        };
        match name {
            "Edit" => edit(input).into_iter().collect(),
            "MultiEdit" => input["edits"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(edit)
                .collect(),
            "Write" => {
                let Some(new) = input["content"].as_str() else {
                    return Vec::new();
                };
                match text_before(&path) {
                    Ok(old) => vec![Diff::new(path.clone(), new).old_text(old).into()],
                    // No diff rather than one that calls a file new when it was only not read.
                    Err(_) => Vec::new(),
                }
            }
            _ => Vec::new(),
        }
    }

    fn tool_result(&mut self, block: &Value) -> Option<SessionUpdate> {
        let id = block["tool_use_id"].as_str()?;
        let mut content = self.calls.remove(id)?;
        let status = if block["is_error"] == true {
            ToolCallStatus::Failed
        } else {
            ToolCallStatus::Completed
        };
        let texts: Vec<&str> = match &block["content"] {
            Value::String(text) => vec![text],
            Value::Array(blocks) => blocks
                .iter()
                .filter(|block| block["type"] == "text")
                .filter_map(|block| block["text"].as_str())
                .collect(),
            _ => Vec::new(),
        };
        // An update replaces the content of its call: the diffs go again, before the text.
        content.extend(
            texts
                .into_iter()
                .map(|text| ToolCallContent::from(text.to_owned())),
        );
        let mut fields = ToolCallUpdateFields::new().status(status);
        if !content.is_empty() {
            fields = fields.content(content);
        }
        Some(SessionUpdate::ToolCallUpdate(ToolCallUpdate::new(
            id.to_owned(),
            fields,
        )))
    }
}

/// The chunk of a partial stream event, if it carries one.
fn delta(event: &Value) -> Option<SessionUpdate> {
    if event["type"] != "content_block_delta" {
        return None;
    }
    let delta = &event["delta"];
    // `claude` sends deltas with empty text (thinking it does not show).
    let chunk = |text: &Value| {
        let text = text.as_str().filter(|text| !text.is_empty())?;
        Some(ContentChunk::new(text.to_owned().into()))
    };
    match delta["type"].as_str()? {
        "text_delta" => chunk(&delta["text"]).map(SessionUpdate::AgentMessageChunk),
        "thinking_delta" => chunk(&delta["thinking"]).map(SessionUpdate::AgentThoughtChunk),
        _ => None,
    }
}

/// Where a file tool works: the `file_path` of `Edit`, `MultiEdit`, `Write` and `Read`, the `notebook_path` of
/// `NotebookEdit`, so the rules see an edit's path (T8 chunk A2). Other tools have none.
pub(super) fn locations(name: &str, input: &Value) -> Vec<ToolCallLocation> {
    let key = match name {
        "Edit" | "MultiEdit" | "Write" | "Read" => "file_path",
        "NotebookEdit" => "notebook_path",
        _ => return Vec::new(),
    };
    input[key]
        .as_str()
        .filter(|path| !path.is_empty())
        .map(|path| vec![ToolCallLocation::new(path)])
        .unwrap_or_default()
}

/// The ACP kind of a tool.
pub(super) fn kind(name: &str) -> ToolKind {
    match name {
        "Read" => ToolKind::Read,
        "Edit" | "MultiEdit" | "Write" | "NotebookEdit" => ToolKind::Edit,
        "Bash" => ToolKind::Execute,
        "Grep" | "Glob" => ToolKind::Search,
        "WebFetch" | "WebSearch" => ToolKind::Fetch,
        _ => ToolKind::Other,
    }
}

/// The tool and its main argument; of an argument with several lines, the first.
pub(super) fn title(name: &str, input: &Value) -> String {
    let argument = match name {
        "Read" | "Edit" | "MultiEdit" | "Write" => "file_path",
        "NotebookEdit" => "notebook_path",
        "Bash" => "command",
        "Grep" | "Glob" => "pattern",
        "WebFetch" => "url",
        "WebSearch" => "query",
        _ => return name.to_owned(),
    };
    let Some(value) = input[argument].as_str() else {
        return name.to_owned();
    };
    let mut lines = value.trim().lines();
    let first = lines.next().unwrap_or_default();
    let more = if lines.next().is_some() { " …" } else { "" };
    format!("{name} {first}{more}")
}

/// The plan of a `TodoWrite`.
fn plan(input: &Value) -> Option<SessionUpdate> {
    let entries = input["todos"]
        .as_array()?
        .iter()
        .filter_map(|todo| {
            let content = todo["content"].as_str()?;
            let status = match todo["status"].as_str() {
                Some("in_progress") => PlanEntryStatus::InProgress,
                Some("completed") => PlanEntryStatus::Completed,
                _ => PlanEntryStatus::Pending,
            };
            Some(PlanEntry::new(content, PlanEntryPriority::Medium, status))
        })
        .collect();
    Some(SessionUpdate::Plan(Plan::new(entries)))
}

/// The text of the file a `Write` is about to replace; `None` when there is no file. An error when there is something
/// that is not read: what [`read_small_text`] refuses, or `claude`'s own (ADR 0003).
fn text_before(path: &Path) -> io::Result<Option<String>> {
    let real = match fs::canonicalize(path) {
        Ok(real) => real,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    if is_claude_own(&real, &claude_own()) {
        return Err(io::ErrorKind::Unsupported.into());
    }
    read_small_text(&real).map(Some)
}

/// The text of the file at `path`; an error unless it is a file of text of at most [`DIFF_BYTES`] bytes. It is opened
/// once and judged by what was opened, without waiting for the writer of a FIFO.
fn read_small_text(path: &Path) -> io::Result<String> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::custom_flags(&mut options, O_NONBLOCK);
    let file = options.open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() || metadata.len() > DIFF_BYTES {
        return Err(io::ErrorKind::Unsupported.into());
    }
    let mut text = String::new();
    file.take(DIFF_BYTES + 1).read_to_string(&mut text)?;
    // It may have grown since.
    if text.len() as u64 > DIFF_BYTES {
        return Err(io::ErrorKind::Unsupported.into());
    }
    Ok(text)
}

/// Where `claude` keeps its settings and login.
fn claude_own() -> Vec<PathBuf> {
    dirs::home_dir()
        .iter()
        .flat_map(|home| [home.join(".claude"), home.join(".claude.json")])
        .chain(env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from))
        .collect()
}

/// Whether the canonical path `real` is one of `own` or inside one.
fn is_claude_own(real: &Path, own: &[PathBuf]) -> bool {
    own.iter()
        .filter_map(|path| fs::canonicalize(path).ok())
        .any(|path| real.starts_with(path))
}

#[cfg(test)]
mod tests {
    #[cfg(unix)]
    use std::{process::Command, sync::mpsc, thread, time::Duration};

    use super::*;

    #[test]
    fn what_claude_keeps_for_itself_is_told_apart() {
        let folder = tempfile::tempdir().expect("a folder");
        let root = fs::canonicalize(folder.path()).expect("the folder");
        let own = [root.join(".claude"), root.join(".claude.json")];
        fs::create_dir_all(&own[0]).expect("a folder");
        fs::write(&own[1], "").expect("a file");
        fs::write(root.join("notes.txt"), "").expect("a file");
        assert!(!is_claude_own(&root.join("notes.txt"), &own));
        assert!(is_claude_own(&root.join(".claude/.credentials.json"), &own));
        assert!(is_claude_own(&root.join(".claude.json"), &own));
    }

    #[cfg(unix)]
    #[test]
    fn a_fifo_is_refused_without_waiting_for_a_writer() {
        let folder = tempfile::tempdir().expect("a folder");
        let fifo = folder.path().join("fifo");
        let made = Command::new("mkfifo").arg(&fifo).status().expect("mkfifo");
        assert!(made.success(), "{made}");
        // As if the path had been swapped for a FIFO after it was looked at.
        let (read, done) = mpsc::channel();
        thread::spawn(move || read.send(read_small_text(&fifo).map_err(|error| error.kind())));
        let outcome = done
            .recv_timeout(Duration::from_secs(10))
            .expect("the read waits for a writer");
        assert_eq!(outcome, Err(io::ErrorKind::Unsupported));
    }
}
