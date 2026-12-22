//! The trace of a `gvc` task: `gdev.event/1` JSONL (galivelop-developer, `gdev/schemas/event.schema.json`), read
//! only (T19).
//!
//! A run deletes and rewrites the file while it works, so a last line cut in half is not an error. [`read`] blocks on
//! the disk: call it off the UI thread.

use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Read};
use std::path::Path;

use serde_json::{Map, Value};

/// The only event schema read.
pub const SCHEMA: &str = "gdev.event/1";

/// The largest trace read.
pub const MAX_BYTES: u64 = 8 << 20;

/// Why a trace could not be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadError {
    /// Over [`MAX_BYTES`].
    TooLarge,
    /// A link, a directory or anything else that is not a regular file.
    NotRegularFile,
    Io(ErrorKind),
}

impl From<io::Error> for ReadError {
    fn from(error: io::Error) -> Self {
        ReadError::Io(error.kind())
    }
}

/// The events of one task.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Trace {
    pub rounds: Vec<Round>,
    /// Lines that are not a valid event. The half-written last line is not one of them.
    pub skipped: usize,
    /// The last line has no newline and does not parse: the file is being written.
    pub partial: bool,
}

/// Consecutive events with the same turn.
#[derive(Debug, Clone, PartialEq)]
pub struct Round {
    /// 1-based; 0 for events outside any round.
    pub turn: u64,
    /// In file order.
    pub events: Vec<Event>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    /// The model that produced it; `None` when the Python harness did.
    pub model: Option<String>,
    /// UTC, ISO 8601, as written.
    pub time: Option<String>,
    pub kind: Kind,
}

/// What happened. A field the line lacks, or has with another JSON type, is `None`.
#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    /// The answer of the model.
    Message {
        text: Option<String>,
    },
    Action {
        /// The action as the model wrote it (`gdev.action/0`).
        action: Option<Map<String, Value>>,
        /// The policy did not let it run.
        denied: Option<bool>,
        reason: Option<String>,
        /// What was denied.
        kind: Option<String>,
    },
    PermissionRequest {
        kind: Option<String>,
        path: Option<String>,
    },
    PermissionResponse {
        kind: Option<String>,
        path: Option<String>,
        allowed: Option<bool>,
    },
    /// The edits of a round; `diff` and `paths` are empty when it changed nothing.
    Diff {
        diff: Option<String>,
        paths: Option<Vec<String>>,
    },
    Check {
        /// `None` on a timeout.
        exit_code: Option<i64>,
        output: Option<String>,
        reason: Option<String>,
    },
    End {
        passed: Option<bool>,
        rounds: Option<u64>,
        reason: Option<String>,
    },
    Error {
        text: Option<String>,
    },
    /// A `type` this build does not know.
    Unknown {
        name: String,
    },
}

impl Kind {
    /// One line for an action: its name and, when it has one, its path. `None` for another kind or an action that
    /// names neither.
    pub fn action_summary(&self) -> Option<String> {
        let Kind::Action {
            action: Some(action),
            ..
        } = self
        else {
            return None;
        };
        let words: Vec<&str> = ["action", "path"]
            .iter()
            .filter_map(|key| action.get(*key)?.as_str())
            .flat_map(str::split_whitespace)
            .collect();
        (!words.is_empty()).then(|| words.join(" "))
    }
}

/// Reads the trace at `path`, which must be a regular file of at most [`MAX_BYTES`].
pub fn read(path: &Path) -> Result<Trace, ReadError> {
    // Asked before opening: opening a FIFO would block and opening a link would follow it.
    if !fs::symlink_metadata(path)?.is_file() {
        return Err(ReadError::NotRegularFile);
    }
    let file = open(path)?;
    // Asked again of what was opened: the path can have been replaced in between.
    let metadata = file.metadata()?;
    if !metadata.is_file() {
        return Err(ReadError::NotRegularFile);
    }
    if metadata.len() > MAX_BYTES {
        return Err(ReadError::TooLarge);
    }
    // The file can grow while it is read, so the read is capped too.
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(ReadError::TooLarge);
    }
    Ok(parse(&bytes))
}

fn open(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    options.open(path)
}

fn parse(bytes: &[u8]) -> Trace {
    let mut trace = Trace::default();
    for line in bytes.split_inclusive(|&byte| byte == b'\n') {
        let value = serde_json::from_slice::<Value>(line);
        if value.is_err() && !line.ends_with(b"\n") {
            trace.partial = true;
            continue;
        }
        let Some((turn, event)) = value.ok().and_then(event) else {
            trace.skipped += 1;
            continue;
        };
        match trace.rounds.last_mut() {
            Some(round) if round.turn == turn => round.events.push(event),
            _ => trace.rounds.push(Round {
                turn,
                events: vec![event],
            }),
        }
    }
    trace
}

/// The turn and event of one line; `None` when it is not an object of [`SCHEMA`] with a `type` and a `turn`.
fn event(value: Value) -> Option<(u64, Event)> {
    let Value::Object(mut line) = value else {
        return None;
    };
    if line.get("schema")?.as_str()? != SCHEMA {
        return None;
    }
    let turn = line.get("turn")?.as_u64()?;
    let name = string(&mut line, "type")?;
    let model = string(&mut line, "model");
    let time = string(&mut line, "time");
    let kind = match name.as_str() {
        "message" => Kind::Message {
            text: string(&mut line, "text"),
        },
        "action" => Kind::Action {
            action: match line.remove("action") {
                Some(Value::Object(action)) => Some(action),
                _ => None,
            },
            denied: line.get("denied").and_then(Value::as_bool),
            reason: string(&mut line, "reason"),
            kind: string(&mut line, "kind"),
        },
        "permission_request" => Kind::PermissionRequest {
            kind: string(&mut line, "kind"),
            path: string(&mut line, "path"),
        },
        "permission_response" => Kind::PermissionResponse {
            kind: string(&mut line, "kind"),
            path: string(&mut line, "path"),
            allowed: line.get("allowed").and_then(Value::as_bool),
        },
        "diff" => Kind::Diff {
            diff: string(&mut line, "diff"),
            paths: line.get("paths").and_then(Value::as_array).map(|paths| {
                paths
                    .iter()
                    .filter_map(|path| path.as_str().map(str::to_owned))
                    .collect()
            }),
        },
        "check" => Kind::Check {
            exit_code: line.get("exit_code").and_then(Value::as_i64),
            output: string(&mut line, "output"),
            reason: string(&mut line, "reason"),
        },
        "end" => Kind::End {
            passed: line.get("passed").and_then(Value::as_bool),
            rounds: line.get("rounds").and_then(Value::as_u64),
            reason: string(&mut line, "reason"),
        },
        "error" => Kind::Error {
            text: string(&mut line, "text"),
        },
        _ => Kind::Unknown { name },
    };
    Some((turn, Event { model, time, kind }))
}

/// Takes a string field out of the line.
fn string(line: &mut Map<String, Value>, key: &str) -> Option<String> {
    match line.remove(key) {
        Some(Value::String(text)) => Some(text),
        _ => None,
    }
}
