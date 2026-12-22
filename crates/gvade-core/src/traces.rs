//! The trace of a `gvc` task: `gdev.event/1` JSONL (galivelop-developer, `gdev/schemas/event.schema.json`), read
//! only (T19).
//!
//! A run deletes and rewrites the file while it works, so a last line cut in half is not an error. [`list`], [`read`]
//! and [`checkout_names`] block on the disk or on git: call them off the UI thread.

use std::ffi::{OsStr, OsString};
use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Read, Seek, SeekFrom};
use std::path::{Component, Path, PathBuf};
use std::time::SystemTime;

use serde_json::{Map, Value};

use crate::git::{GitCli, GitError, path_from};

/// The only event schema read.
pub const SCHEMA: &str = "gdev.event/1";

/// The largest trace read.
pub const MAX_BYTES: u64 = 8 << 20;

/// The most tasks [`list`] returns.
pub const MAX_TASKS: usize = 200;

/// How much of the end of a trace [`list`] reads to find how the task ended.
pub const TAIL_BYTES: u64 = 64 << 10;

/// The tasks found by [`list`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tasks {
    /// Newest first by modification time; ties by checkout, then name.
    pub tasks: Vec<Task>,
    /// Some were left out by [`MAX_TASKS`].
    pub more: bool,
}

/// A traced task.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Task {
    /// The checkout folder name it is filed under.
    pub checkout: String,
    pub name: String,
    /// Its `trace.jsonl`.
    pub path: PathBuf,
    pub modified: SystemTime,
    pub end: End,
}

/// What the end of a trace says about its task.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum End {
    /// No `end` event in the last [`TAIL_BYTES`]: the task is running or cut.
    Missing,
    /// The last one of them.
    Said(Ending),
    /// The trace could not be read.
    Unreadable,
}

/// How a task ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ending {
    pub passed: Option<bool>,
    pub reason: Option<String>,
}

/// A folder of the traces that could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListError {
    pub path: PathBuf,
    pub kind: ErrorKind,
}

/// Where `gvc` keeps its data, from the environment of this process.
pub fn data_dir() -> Option<PathBuf> {
    data_dir_from(
        std::env::var_os("GVC_DATA_HOME"),
        std::env::var_os("GDEV_DATA_HOME"),
        std::env::var_os("XDG_DATA_HOME"),
        dirs::home_dir(),
    )
}

/// The rule of [`data_dir`]: the first that is set and not empty of `GVC_DATA_HOME`, `GDEV_DATA_HOME`,
/// `$XDG_DATA_HOME/galivelop-code` (only when absolute) and `<home>/.local/share/galivelop-code`.
pub fn data_dir_from(
    gvc: Option<OsString>,
    gdev: Option<OsString>,
    xdg: Option<OsString>,
    home: Option<PathBuf>,
) -> Option<PathBuf> {
    let set = |value: Option<OsString>| value.filter(|value| !value.is_empty()).map(PathBuf::from);
    set(gvc)
        .or_else(|| set(gdev))
        .or_else(|| {
            set(xdg)
                .filter(|path| path.is_absolute())
                .map(|path| path.join("galivelop-code"))
        })
        .or_else(|| {
            home.filter(|home| !home.as_os_str().is_empty())
                .map(|home| home.join(".local/share/galivelop-code"))
        })
}

/// The tasks traced under `<data>/tasks/<checkout>/<task>/trace.jsonl` for the given checkout folder names. A name
/// that is not one plain path component is ignored, and links under `tasks` are not followed.
pub fn list(data: &Path, checkouts: &[String]) -> Result<Tasks, ListError> {
    let failed = |path: &Path, kind| ListError {
        path: path.to_owned(),
        kind,
    };
    let root = data.join("tasks");
    match fs::metadata(&root) {
        Ok(metadata) if metadata.is_dir() => {}
        Ok(_) => return Err(failed(&root, ErrorKind::NotADirectory)),
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Tasks::default()),
        Err(error) => return Err(failed(&root, error.kind())),
    }
    let mut tasks = Vec::new();
    for (index, checkout) in checkouts.iter().enumerate() {
        if !plain_name(checkout) || checkouts[..index].contains(checkout) {
            continue;
        }
        let folder = root.join(checkout);
        match fs::symlink_metadata(&folder) {
            Ok(metadata) if metadata.is_dir() => {}
            Ok(_) => continue,
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            Err(error) => return Err(failed(&folder, error.kind())),
        }
        let entries = match fs::read_dir(&folder) {
            Ok(entries) => entries,
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            Err(error) => return Err(failed(&folder, error.kind())),
        };
        for entry in entries {
            let entry = entry.map_err(|error| failed(&folder, error.kind()))?;
            tasks.extend(task(checkout, &entry)?);
        }
    }
    tasks.sort_by(|a, b| {
        (b.modified.cmp(&a.modified))
            .then_with(|| a.checkout.cmp(&b.checkout))
            .then_with(|| a.name.cmp(&b.name))
    });
    let more = tasks.len() > MAX_TASKS;
    tasks.truncate(MAX_TASKS);
    for task in &mut tasks {
        task.end = ending(&task.path);
    }
    Ok(Tasks { tasks, more })
}

fn plain_name(name: &str) -> bool {
    let mut parts = Path::new(name).components();
    matches!(parts.next(), Some(Component::Normal(part)) if part == OsStr::new(name))
        && parts.next().is_none()
}

/// The task of one entry of a checkout folder, without its ending; `None` when it is not a folder with a trace.
fn task(checkout: &str, entry: &fs::DirEntry) -> Result<Option<Task>, ListError> {
    let path = entry.path().join("trace.jsonl");
    // Neither call follows a link.
    let Some(kind) = found(&entry.path(), entry.file_type())? else {
        return Ok(None);
    };
    if !kind.is_dir() {
        return Ok(None);
    }
    let Some(metadata) = found(&path, fs::symlink_metadata(&path))? else {
        return Ok(None);
    };
    if !metadata.is_file() {
        return Ok(None);
    }
    let Some(modified) = found(&path, metadata.modified())? else {
        return Ok(None);
    };
    Ok(Some(Task {
        checkout: checkout.to_owned(),
        name: entry.file_name().to_string_lossy().into_owned(),
        modified,
        path,
        end: End::Missing,
    }))
}

/// `None` for what is not there; any other error names `path`.
fn found<T>(path: &Path, result: io::Result<T>) -> Result<Option<T>, ListError> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(ListError {
            path: path.to_owned(),
            kind: error.kind(),
        }),
    }
}

/// How the trace at `path` says its task ended; a trace gone since it was listed says nothing.
fn ending(path: &Path) -> End {
    match last_end(path) {
        Ok(Some(ending)) => End::Said(ending),
        Err(error) if error.kind() != ErrorKind::NotFound => End::Unreadable,
        _ => End::Missing,
    }
}

/// The last `end` event of the tail of a trace.
fn last_end(path: &Path) -> io::Result<Option<Ending>> {
    if !fs::symlink_metadata(path)?.is_file() {
        return Ok(None);
    }
    let mut file = open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() {
        return Ok(None);
    }
    // One byte before the tail tells whether its first line is whole.
    let start = metadata.len().saturating_sub(TAIL_BYTES + 1);
    file.seek(SeekFrom::Start(start))?;
    let mut bytes = Vec::new();
    file.take(TAIL_BYTES + 1).read_to_end(&mut bytes)?;
    let mut tail = &bytes[..];
    if start > 0 {
        let Some(cut) = tail.iter().position(|&byte| byte == b'\n') else {
            return Ok(None);
        };
        tail = &tail[cut + 1..];
    }
    Ok(tail.rsplit(|&byte| byte == b'\n').find_map(|line| {
        match event(serde_json::from_slice(line).ok()?)?.1.kind {
            Kind::End { passed, reason, .. } => Some(Ending { passed, reason }),
            _ => None,
        }
    }))
}

/// The folder names of the workspace at `root` and of its worktrees, `root` first, without repeats. A bare
/// repository's own entry is left out.
pub fn checkout_names(git: &GitCli, root: &Path) -> Result<Vec<String>, GitError> {
    let out = git.read(root, &["worktree", "list", "--porcelain", "-z"])?;
    let mut worktrees: Vec<(PathBuf, bool)> = Vec::new();
    for field in out.split(|&byte| byte == 0) {
        if let Some(path) = field.strip_prefix(b"worktree ") {
            worktrees.push((path_from(path), false));
        } else if field == b"bare"
            && let Some(last) = worktrees.last_mut()
        {
            last.1 = true;
        }
    }
    let paths = worktrees
        .iter()
        .filter(|(_, bare)| !bare)
        .map(|(path, _)| path.as_path());
    let mut names: Vec<String> = Vec::new();
    for path in std::iter::once(root).chain(paths) {
        if let Some(name) = path.file_name().map(|name| name.to_string_lossy())
            && !names.iter().any(|known| *known == name)
        {
            names.push(name.into_owned());
        }
    }
    Ok(names)
}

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
        /// `None` when there is none: a timeout without `reason`, else the check was not run.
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
    /// One line for an action: its name and its target, the first it has of `path`, `pattern` and `dir`. `None` for
    /// another kind or an action with none of these.
    pub fn action_summary(&self) -> Option<String> {
        let Kind::Action {
            action: Some(action),
            ..
        } = self
        else {
            return None;
        };
        let field = |key| action.get(key).and_then(Value::as_str);
        let target = field("path")
            .or_else(|| field("pattern"))
            .or_else(|| field("dir"));
        let words: Vec<&str> = [field("action"), target]
            .into_iter()
            .flatten()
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
