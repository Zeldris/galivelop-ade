//! From `claude`'s lines to ACP session updates (done-when 10 of T6). Text and thinking come from the partial deltas
//! alone, tool calls from the whole `assistant` lines, their results from the `user` lines.

use std::collections::HashMap;
use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::super::acp::{
    ContentChunk, Diff, Plan, PlanEntry, PlanEntryPriority, PlanEntryStatus, SessionUpdate,
    ToolCall, ToolCallContent, ToolCallStatus, ToolCallUpdate, ToolCallUpdateFields, ToolKind,
};

/// Turns the lines of one session into updates.
pub(super) struct Mapper {
    cwd: PathBuf,
    /// The announced tool calls still without a result, with the diffs of their content.
    calls: HashMap<String, Vec<ToolCallContent>>,
}

impl Mapper {
    pub(super) fn new(cwd: PathBuf) -> Self {
        Self {
            cwd,
            calls: HashMap::new(),
        }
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
        let kind = match name {
            "Read" => ToolKind::Read,
            "Edit" | "MultiEdit" | "Write" | "NotebookEdit" => ToolKind::Edit,
            "Bash" => ToolKind::Execute,
            "Grep" | "Glob" => ToolKind::Search,
            "WebFetch" | "WebSearch" => ToolKind::Fetch,
            _ => ToolKind::Other,
        };
        let content = self.diffs(name, input);
        self.calls.insert(id.to_owned(), content.clone());
        Some(SessionUpdate::ToolCall(
            ToolCall::new(id.to_owned(), title(name, input))
                .kind(kind)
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
    let chunk = |text: &Value| Some(ContentChunk::new(text.as_str()?.to_owned().into()));
    match delta["type"].as_str()? {
        "text_delta" => chunk(&delta["text"]).map(SessionUpdate::AgentMessageChunk),
        "thinking_delta" => chunk(&delta["thinking"]).map(SessionUpdate::AgentThoughtChunk),
        _ => None,
    }
}

/// The tool and its main argument; of an argument with several lines, the first.
fn title(name: &str, input: &Value) -> String {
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
/// that is not read: not a file, not text, or `claude`'s own (ADR 0003).
fn text_before(path: &Path) -> io::Result<Option<String>> {
    let metadata = match fs::metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let real = fs::canonicalize(path)?;
    if !metadata.is_file() || is_claude_own(&real, &claude_own()) {
        return Err(io::ErrorKind::Unsupported.into());
    }
    fs::read_to_string(real).map(Some)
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
}
