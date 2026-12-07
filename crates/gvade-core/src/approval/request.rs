//! An ACP permission request in Claude's tool shape, so one set of rules (and later the guards) reads every agent.

use std::path::Path;

use crate::agent::acp::{RequestPermissionRequest, ToolKind};

use super::ToolCall;

/// What an ACP request is, in Claude's tool shape.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mapped {
    /// The calls the request stands for: one for a command, one per location of an edit or a read.
    Calls(Vec<ToolCall>),
    /// A kind the rules do not cover (fetch, delete, move, think…): it goes to the person.
    Unmapped,
    /// A shell request without a `rawInput.command` text (Gemini): it goes to the person, marked "rules and guards
    /// not checked".
    ShellWithoutCommand,
}

/// Maps `request` to Claude's tool shape: kind `execute` with `rawInput.command` → `Bash {command}`; kind `edit` →
/// `Edit {file_path}` per location; `read` → `Read {file_path}` per location; anything else is unmapped. A relative
/// location is taken from `root`. An edit or read with no location is one call with no path: a bare `Edit` or `Read`
/// deny or ask rule matches it, and otherwise it goes to the person, rules not checked ([`super::RuleSet::decide`]).
pub fn map_request(request: &RequestPermissionRequest, root: &Path) -> Mapped {
    let fields = &request.tool_call.fields;
    let paths = || -> Vec<Option<std::path::PathBuf>> {
        match fields.locations.as_deref() {
            Some(locations) if !locations.is_empty() => locations
                .iter()
                .map(|location| Some(root.join(&location.path)))
                .collect(),
            _ => vec![None],
        }
    };
    match fields.kind {
        Some(ToolKind::Execute) => {
            // Only a string is a command line; an argument array (`["bash", "-lc", …]`) would need its own reading.
            match fields
                .raw_input
                .as_ref()
                .and_then(|input| input.get("command"))
                .and_then(|command| command.as_str())
            {
                Some(command) => Mapped::Calls(vec![ToolCall::Bash {
                    command: command.to_owned(),
                }]),
                None => Mapped::ShellWithoutCommand,
            }
        }
        Some(ToolKind::Edit) => Mapped::Calls(
            paths()
                .into_iter()
                .map(|file_path| ToolCall::Edit { file_path })
                .collect(),
        ),
        Some(ToolKind::Read) => Mapped::Calls(
            paths()
                .into_iter()
                .map(|file_path| ToolCall::Read { file_path })
                .collect(),
        ),
        _ => Mapped::Unmapped,
    }
}
