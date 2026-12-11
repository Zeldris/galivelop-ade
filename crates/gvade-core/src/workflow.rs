//! The workflow card: where the work stands, read from a Galivelop-workflow repo's own files (T5).

use std::fmt;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};

use regex::Regex;

/// The most a source file may hold; a bigger one is not read.
pub const SOURCE_LIMIT: usize = 1024 * 1024;

/// Which file of the workflow a notice is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// `.claude/gw.json`.
    Config,
    /// The log (`log`).
    Log,
    /// The questions file (`questions.path`).
    Questions,
    /// The pending file (`pendingFile`).
    Pending,
}

/// Why a source gave nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    /// Nothing exists at the path.
    Missing,
    /// The path exists but cannot be read; the text says why.
    Unreadable(String),
    /// The file is not UTF-8.
    NotUtf8,
    /// The file is over [`SOURCE_LIMIT`].
    TooLarge,
    /// The configured path is absolute, has `..` or resolves outside the workspace root.
    OutsideRoot,
    /// `gw.json` cannot be used; the text says why.
    Unparseable(String),
    /// The log has no "Current state", "Estado actual" or "Status" section.
    NoStateSection,
    /// The log's state section has no table.
    NoStateTable,
}

/// One broken source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    /// Which source.
    pub source: Source,
    /// The path as configured, relative to the workspace root.
    pub path: String,
    /// Why it gave nothing.
    pub problem: Problem,
}

impl fmt::Display for Source {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Config => "workflow settings",
            Self::Log => "log",
            Self::Questions => "questions",
            Self::Pending => "pending",
        })
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing => f.write_str("does not exist"),
            Self::Unreadable(why) => write!(f, "could not be read: {why}"),
            Self::NotUtf8 => f.write_str("is not UTF-8 text"),
            Self::TooLarge => write!(f, "is over the {} byte limit", SOURCE_LIMIT),
            Self::OutsideRoot => f.write_str("is outside the workspace and is not read"),
            Self::Unparseable(why) => write!(f, "cannot be used: {why}"),
            Self::NoStateSection => {
                f.write_str("has no state section (Current state, Estado actual or Status)")
            }
            Self::NoStateTable => f.write_str("has a state section but no table in it"),
        }
    }
}

impl fmt::Display for Notice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} (`{}`) {}", self.source, self.path, self.problem)
    }
}

/// A row of the log's state table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// The label, as plain text.
    pub label: String,
    /// The value, as plain text.
    pub value: String,
}

/// A branch's row of the log's state table (`**<label> · `<branch>`**`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BranchRow {
    /// The label before the branch, as plain text.
    pub label: String,
    /// The branch the row belongs to.
    pub branch: String,
    /// The value, as plain text.
    pub value: String,
}

/// An open question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    /// The id, such as `Q-12`.
    pub id: String,
    /// The question, as plain text.
    pub question: String,
    /// The recommendation, as plain text, when the entry has one.
    pub recommendation: Option<String>,
}

/// Where the work stands.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WorkflowCard {
    /// The task.
    pub task: Option<String>,
    /// The next step.
    pub next_step: Option<String>,
    /// The check.
    pub check: Option<String>,
    /// The last stable point.
    pub last_stable_point: Option<String>,
    /// Every other row of the state table, in the log's order, the Branch row among them.
    pub other_rows: Vec<Row>,
    /// The branch rows: the current branch's first, then the others in the log's order.
    pub branch_rows: Vec<BranchRow>,
    /// The open questions, in file order.
    pub open_questions: Vec<Question>,
    /// The number of pending entries; `None` when the file could not be read.
    pub pending: Option<usize>,
    /// One per broken source.
    pub notices: Vec<Notice>,
}

const CONFIG_PATH: &str = ".claude/gw.json";
const DEFAULT_LOG: &str = "docs/handoff.md";
const DEFAULT_QUESTIONS: &str = "docs/questions.md";
const DEFAULT_PENDING: &str = "docs/records/pending.md";
const DEFAULT_LEDGER: &str = "docs/metrics/ledger.jsonl";
/// The default of `handoff.lockWait` in the workflow's schema, in seconds.
const DEFAULT_LOCK_WAIT: u64 = 10;

const STATE_HEADINGS: [&str; 3] = ["estado actual", "current state", "status"];
// Spellings found in the workflow's log templates and in the logs of the sibling repos, lower case.
const TASK_LABELS: [&str; 6] = [
    "phase / task",
    "fase / tarea",
    "tarea en curso",
    "task in progress",
    "task",
    "tarea",
];
const NEXT_STEP_LABELS: [&str; 2] = ["next step", "siguiente paso"];
const CHECK_LABELS: [&str; 2] = ["check", "tests"];
const LAST_STABLE_POINT_LABELS: [&str; 2] = ["last stable point", "último punto estable"];

/// Reads the card of the workspace at `root`, whose current branch is `branch`. It never fails as a whole: each
/// source is read on its own and a broken one leaves a [`Notice`] while the others still show.
pub fn read_card(root: &Path, branch: Option<&str>) -> WorkflowCard {
    let mut card = WorkflowCard::default();
    let paths = read_paths(root, &mut card.notices);

    match read_source(root, &paths.log, Source::Log) {
        Ok(text) => match parse_state(&text) {
            Ok(rows) => fill_log(&mut card, rows, branch),
            Err(problem) => card.notices.push(notice(Source::Log, &paths.log, problem)),
        },
        Err(found) => card.notices.push(found),
    }
    match read_source(root, &paths.questions, Source::Questions) {
        Ok(text) => card.open_questions = open_questions(&text),
        Err(found) => card.notices.push(found),
    }
    match read_source(root, &paths.pending, Source::Pending) {
        Ok(text) => card.pending = Some(pending_count(&text)),
        Err(found) => card.notices.push(found),
    }
    card
}

/// Top-level `- ` items of the pending file, without the `- **Archived (date):** N …` summary line that `handoff.py archive` leaves.
fn pending_count(text: &str) -> usize {
    text.lines()
        .filter(|line| line.starts_with("- ") && !is_archived_line(line))
        .count()
}

/// `- **Archivado (YYYY-MM-DD):** N …` or `- **Archived (YYYY-MM-DD):** N …`.
fn is_archived_line(line: &str) -> bool {
    let Some(rest) = line.strip_prefix("- **") else {
        return false;
    };
    let Some(rest) = rest
        .strip_prefix("Archivado (")
        .or_else(|| rest.strip_prefix("Archived ("))
    else {
        return false;
    };
    let Some((date, rest)) = rest.split_once("):** ") else {
        return false;
    };
    let shape = date.len() == 10
        && date.bytes().enumerate().all(|(at, byte)| match at {
            4 | 7 => byte == b'-',
            _ => byte.is_ascii_digit(),
        });
    let digits = rest.chars().take_while(char::is_ascii_digit).count();
    shape && digits > 0 && rest[digits..].starts_with(' ')
}

/// What `gw.json` says: the paths of the three sources, relative to the workspace root, and the lock wait.
pub(crate) struct Paths {
    log: String,
    pub(crate) questions: String,
    pending: String,
    /// `handoff.lockWait`, in seconds.
    pub(crate) lock_wait: u64,
    /// `commitFormat` is `conventional`.
    pub(crate) conventional: bool,
    /// `taskId`, the pattern of a task id, when it is a string.
    pub(crate) task_id: Option<String>,
}

fn notice(source: Source, path: &str, problem: Problem) -> Notice {
    Notice {
        source,
        path: path.to_owned(),
        problem,
    }
}

pub(crate) fn read_paths(root: &Path, notices: &mut Vec<Notice>) -> Paths {
    let mut paths = Paths {
        log: DEFAULT_LOG.to_owned(),
        questions: DEFAULT_QUESTIONS.to_owned(),
        pending: DEFAULT_PENDING.to_owned(),
        lock_wait: DEFAULT_LOCK_WAIT,
        conventional: false,
        task_id: None,
    };
    let text = match read_source(root, CONFIG_PATH, Source::Config) {
        Ok(text) => text,
        // A workspace without settings simply uses the defaults.
        Err(found) if found.problem == Problem::Missing => return paths,
        Err(found) => {
            notices.push(found);
            return paths;
        }
    };
    let unusable = |why: String| notice(Source::Config, CONFIG_PATH, Problem::Unparseable(why));
    let value: serde_json::Value = match serde_json::from_str(&text) {
        Ok(value) => value,
        Err(error) => {
            notices.push(unusable(error.to_string()));
            return paths;
        }
    };
    let Some(object) = value.as_object() else {
        notices.push(unusable("it is not a JSON object".to_owned()));
        return paths;
    };
    let mut set = |key: &str, found: Option<&serde_json::Value>, slot: &mut String| match found {
        None | Some(serde_json::Value::Null) => {}
        Some(serde_json::Value::String(path)) => slot.clone_from(path),
        Some(_) => notices.push(unusable(format!("`{key}` is not a string"))),
    };
    set("log", object.get("log"), &mut paths.log);
    // `questions` that is not an object (the workflow also takes a switch there) leaves the default.
    let nested = object
        .get("questions")
        .and_then(|questions| questions.get("path"));
    set("questions.path", nested, &mut paths.questions);
    set("pendingFile", object.get("pendingFile"), &mut paths.pending);
    // A value that is not a whole number of seconds gives the default, as the workflow's own reader does.
    if let Some(seconds) = object
        .get("handoff")
        .and_then(|handoff| handoff.get("lockWait"))
        .and_then(serde_json::Value::as_u64)
    {
        paths.lock_wait = seconds;
    }
    paths.conventional = object
        .get("commitFormat")
        .and_then(serde_json::Value::as_str)
        == Some("conventional");
    paths.task_id = object
        .get("taskId")
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned);
    paths
}

/// The workflow schema's default `taskId`: a capital letter, digits and maybe a lower-case letter.
const DEFAULT_TASK_ID: &str = r"[A-Z]\d+[a-z]?";

/// The log's task row of a workflow repo and the task in progress it names.
pub(crate) struct LogTask {
    /// The task row, as plain text.
    pub(crate) row: String,
    /// The id of the task in progress, see [`task_in_progress`].
    pub(crate) id: Option<String>,
    /// `commitFormat` is `conventional`.
    pub(crate) conventional: bool,
}

/// Whether `root` has the workflow's settings file, which makes it a workflow repo.
pub(crate) fn is_workflow_repo(root: &Path) -> bool {
    root.join(CONFIG_PATH).is_file()
}

/// The label of the next-step trailer when the workspace is a workflow repo whose `commitNext` asks for it:
/// `Siguiente` when its docs are in Spanish, else `Next`. Read from `gw.json` alone: no code of the repository runs.
pub(crate) fn next_step_label(root: &Path) -> Option<&'static str> {
    let (_, text) = read_file(root, CONFIG_PATH, Source::Config).ok()?;
    let settings: serde_json::Value = serde_json::from_str(&text).ok()?;
    if settings.get("commitNext")?.as_bool() != Some(true) {
        return None;
    }
    let primary = settings.pointer("/languages/docs/primary");
    Some(match primary.and_then(serde_json::Value::as_str) {
        Some("es") => "Siguiente",
        _ => "Next",
    })
}

/// What `gw.json` says of committing the metrics ledger, as `merge-main.py` reads it.
pub(crate) struct LedgerRules {
    /// `metrics.ledger`, normalized, relative to the root and with `/`.
    pub(crate) path: String,
    /// The docs' primary language is Spanish; the commit is in English otherwise.
    pub(crate) spanish: bool,
    /// `commitRefs`
    pub(crate) refs_required: bool,
    /// `spikeBranch`, ending in a separator; empty when it is off.
    pub(crate) spike_prefix: String,
}

/// The ledger rules of the workflow repo at `root`; `None` elsewhere, when its settings cannot be read, or when
/// `metrics.commitLedger` is false, which leaves the ledger an ordinary file.
pub(crate) fn ledger_rules(root: &Path) -> Option<LedgerRules> {
    let text = read_source(root, CONFIG_PATH, Source::Config).ok()?;
    let settings: serde_json::Value = serde_json::from_str(&text).ok()?;
    let at = |pointer: &str| settings.pointer(pointer);
    if at("/metrics/commitLedger").and_then(serde_json::Value::as_bool) == Some(false) {
        return None;
    }
    let ledger = at("/metrics/ledger").and_then(serde_json::Value::as_str);
    let mut parts: Vec<&str> = Vec::new();
    for part in ledger.unwrap_or(DEFAULT_LEDGER).split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            _ => parts.push(part),
        }
    }
    let mut spike_prefix = match at("/spikeBranch") {
        Some(value) => value.as_str().unwrap_or("").trim().to_owned(),
        None => "spike/".to_owned(),
    };
    if spike_prefix.ends_with(char::is_alphanumeric) {
        spike_prefix.push('/');
    }
    Some(LedgerRules {
        path: parts.join("/"),
        spanish: at("/languages/docs/primary").and_then(serde_json::Value::as_str) == Some("es"),
        refs_required: at("/commitRefs").and_then(serde_json::Value::as_bool) == Some(true),
        spike_prefix,
    })
}

/// The `protectedBranch` of the settings of the workflow repo at `root`; the notice says why they cannot be asked.
/// The workflow requires the key, so there is no default.
pub(crate) fn protected_branch(root: &Path) -> Result<String, Notice> {
    let text = read_source(root, CONFIG_PATH, Source::Config)?;
    let unusable = |why: String| notice(Source::Config, CONFIG_PATH, Problem::Unparseable(why));
    let value: serde_json::Value =
        serde_json::from_str(&text).map_err(|error| unusable(error.to_string()))?;
    let object = value
        .as_object()
        .ok_or_else(|| unusable("it is not a JSON object".to_owned()))?;
    match object.get("protectedBranch") {
        Some(serde_json::Value::String(branch)) if !branch.is_empty() => Ok(branch.clone()),
        _ => Err(unusable(
            "`protectedBranch` is not a branch name".to_owned(),
        )),
    }
}

/// The task row of the log of the workflow repo at `root`; `None` outside a workflow repo or without a task row.
pub(crate) fn log_task(root: &Path) -> Option<LogTask> {
    if !is_workflow_repo(root) {
        return None;
    }
    let row = read_card(root, None).task?;
    let paths = read_paths(root, &mut Vec::new());
    let pattern = paths
        .task_id
        .as_deref()
        .and_then(|pattern| Regex::new(pattern).ok())
        .unwrap_or_else(|| Regex::new(DEFAULT_TASK_ID).expect("the default pattern"));
    Some(LogTask {
        id: task_in_progress(&row, &pattern),
        row,
        conventional: paths.conventional,
    })
}

/// The id of the task in progress in a task row: the first id after an "in progress" (or "en curso") marker, none
/// when the marker is followed by no id, and the row's first id when it has no marker.
pub(crate) fn task_in_progress(row: &str, pattern: &Regex) -> Option<String> {
    let marker = Regex::new(r"(?i)in progress|en curso").expect("the marker pattern");
    let after = marker.find(row).map_or(row, |found| &row[found.end()..]);
    find_id(after, pattern)
}

/// The first match of `pattern` in `text` that is a whole id: a match edge that is a word character must not touch
/// another word character, so `T7` is not found in `T77` while `#\d+` still finds `#12` after a space.
pub(crate) fn find_id(text: &str, pattern: &Regex) -> Option<String> {
    let word = |c: char| c.is_alphanumeric() || c == '_';
    pattern
        .find_iter(text)
        .find(|found| {
            let id = found.as_str();
            let before = text[..found.start()].chars().next_back();
            let after = text[found.end()..].chars().next();
            let open = !(id.chars().next().is_some_and(word) && before.is_some_and(word));
            let close = !(id.chars().next_back().is_some_and(word) && after.is_some_and(word));
            !id.is_empty() && open && close
        })
        .map(|found| found.as_str().to_owned())
}

/// The text of one source file, read as [`read_file`] does, without its byte order mark.
fn read_source(root: &Path, relative: &str, source: Source) -> Result<String, Notice> {
    let (_, text) = read_file(root, relative, source)?;
    Ok(match text.strip_prefix('\u{feff}') {
        Some(rest) => rest.to_owned(),
        None => text,
    })
}

/// Reads one source file: inside the root, a regular file, at most [`SOURCE_LIMIT`] bytes of UTF-8. Gives the path
/// it resolves to and its whole text.
pub(crate) fn read_file(
    root: &Path,
    relative: &str,
    source: Source,
) -> Result<(PathBuf, String), Notice> {
    let failed = |problem: Problem| notice(source, relative, problem);
    let io_failed = |error: io::Error| match error.kind() {
        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory => failed(Problem::Missing),
        _ => failed(Problem::Unreadable(error.to_string())),
    };
    let relative_path = Path::new(relative);
    let escapes = relative_path.has_root()
        || relative_path.is_absolute()
        || relative_path.components().any(|part| {
            matches!(
                part,
                Component::ParentDir | Component::Prefix(_) | Component::RootDir
            )
        });
    if escapes {
        return Err(failed(Problem::OutsideRoot));
    }
    let inside = fs::canonicalize(root).map_err(io_failed)?;
    let real = fs::canonicalize(root.join(relative_path)).map_err(io_failed)?;
    if !real.starts_with(&inside) {
        return Err(failed(Problem::OutsideRoot));
    }
    let kind = fs::metadata(&real).map_err(io_failed)?;
    if kind.is_dir() {
        return Err(failed(Problem::Unreadable("it is a folder".to_owned())));
    }
    if !kind.is_file() {
        return Err(failed(Problem::Unreadable(
            "it is not a regular file".to_owned(),
        )));
    }
    let mut bytes = Vec::new();
    // One byte past the limit tells whether there is more.
    File::open(&real)
        .and_then(|file| file.take(SOURCE_LIMIT as u64 + 1).read_to_end(&mut bytes))
        .map_err(io_failed)?;
    if bytes.len() > SOURCE_LIMIT {
        return Err(failed(Problem::TooLarge));
    }
    let text = String::from_utf8(bytes).map_err(|_| failed(Problem::NotUtf8))?;
    Ok((real, text))
}

/// A row of the state table before it is sorted into the card.
enum StateRow {
    Plain(Row),
    Branch(BranchRow),
}

fn fill_log(card: &mut WorkflowCard, rows: Vec<StateRow>, branch: Option<&str>) {
    for row in rows {
        match row {
            StateRow::Branch(row) => card.branch_rows.push(row),
            StateRow::Plain(row) => {
                let label = row.label.to_lowercase();
                let field = if TASK_LABELS.contains(&label.as_str()) {
                    &mut card.task
                } else if NEXT_STEP_LABELS.contains(&label.as_str()) {
                    &mut card.next_step
                } else if CHECK_LABELS.contains(&label.as_str()) {
                    &mut card.check
                } else if LAST_STABLE_POINT_LABELS.contains(&label.as_str()) {
                    &mut card.last_stable_point
                } else {
                    card.other_rows.push(row);
                    continue;
                };
                // The first row of a label is the field; a repeat stays visible as a row.
                if field.is_none() {
                    *field = Some(row.value);
                } else {
                    card.other_rows.push(row);
                }
            }
        }
    }
    if let Some(branch) = branch {
        // Stable: each group keeps the log's order.
        card.branch_rows.sort_by_key(|row| row.branch != branch);
    }
}

/// The rows of the first table of the log's first state section.
fn parse_state(text: &str) -> Result<Vec<StateRow>, Problem> {
    let mut lines = text.lines();
    lines
        .by_ref()
        .find(|line| is_state_heading(line))
        .ok_or(Problem::NoStateSection)?;
    let section = lines.take_while(|line| !is_heading(line));
    let mut table = section
        .skip_while(|line| !line.trim_start().starts_with('|'))
        .take_while(|line| line.trim_start().starts_with('|'))
        .peekable();
    if table.peek().is_none() {
        return Err(Problem::NoStateTable);
    }
    // The first row is the header (`| Field | Value |`).
    let rows: Vec<StateRow> = table
        .skip(1)
        .filter(|line| !is_separator(line))
        .filter_map(parse_row)
        .collect();
    // A table with a header and no data row is as good as none.
    if rows.is_empty() {
        return Err(Problem::NoStateTable);
    }
    Ok(rows)
}

/// `## Estado actual`, `## Current state` or `## Status`, as `handoff.py` matches them.
fn is_state_heading(line: &str) -> bool {
    let Some(rest) = line.strip_prefix("##") else {
        return false;
    };
    if !rest.starts_with(char::is_whitespace) {
        return false;
    }
    let rest = rest.trim_start().to_lowercase();
    STATE_HEADINGS.iter().any(|name| {
        rest.strip_prefix(name)
            .is_some_and(|after| !after.starts_with(|c: char| c.is_alphanumeric() || c == '_'))
    })
}

fn is_heading(line: &str) -> bool {
    let hashes = line.chars().take_while(|&c| c == '#').count();
    (1..=6).contains(&hashes) && line[hashes..].starts_with(char::is_whitespace)
}

fn is_separator(line: &str) -> bool {
    let line = line.trim();
    line.contains('-')
        && line
            .chars()
            .all(|c| matches!(c, '|' | '-' | ':' | ' ' | '\t'))
}

/// The index of the first `|` of `text` that is not escaped.
fn first_separator(text: &str) -> Option<usize> {
    let mut escaped = false;
    for (index, c) in text.char_indices() {
        match c {
            '\\' => escaped = !escaped,
            '|' if !escaped => return Some(index),
            _ => escaped = false,
        }
    }
    None
}

fn parse_row(line: &str) -> Option<StateRow> {
    let line = line.trim().strip_prefix('|')?;
    let split = first_separator(line)?;
    let label_cell = line[..split].trim();
    let mut value = line[split + 1..].trim();
    if value.ends_with('|') && !value.ends_with("\\|") {
        value = value[..value.len() - 1].trim_end();
    }
    let value = plain(&value.replace("\\|", "|"));
    let label_cell = label_cell.replace("\\|", "|");
    Some(match branch_label(&label_cell) {
        Some((label, branch)) => StateRow::Branch(BranchRow {
            label: plain(label),
            branch: branch.to_owned(),
            value,
        }),
        None => StateRow::Plain(Row {
            label: plain(&label_cell),
            value,
        }),
    })
}

/// The label and branch of ``**<label> · `<branch>`**``.
fn branch_label(cell: &str) -> Option<(&str, &str)> {
    const SEPARATOR: &str = " \u{b7} `";
    let inner = cell.strip_prefix("**")?.strip_suffix("**")?;
    let at = inner.find(SEPARATOR)?;
    let branch = inner[at + SEPARATOR.len()..].strip_suffix('`')?;
    (at > 0 && !branch.is_empty() && !branch.contains('`')).then(|| (&inner[..at], branch))
}

/// Plain text of a markdown cell: `[text](url)` shown as `text`, `**` and backticks removed.
fn plain(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut index = 0;
    // Once a scan for `)` reaches the end, no later `)` exists: later links skip that scan.
    let mut no_paren_left = false;
    while index < chars.len() {
        if chars[index] == '[' {
            // The text closes at the next `]` unless another `[` comes first, so each `[` scans up to the next
            // one and the scans never overlap.
            let close = chars[index + 1..]
                .iter()
                .position(|&c| c == '[' || c == ']')
                .map(|at| at + index + 1)
                .filter(|&at| chars[at] == ']');
            if let Some(close) = close
                && chars.get(close + 1) == Some(&'(')
                && !no_paren_left
            {
                if let Some(at) = chars[close + 2..].iter().position(|&c| c == ')') {
                    out.extend(&chars[index + 1..close]);
                    index = close + 2 + at + 1;
                    continue;
                }
                no_paren_left = true;
            }
        }
        out.push(chars[index]);
        index += 1;
    }
    out.replace("**", "").replace('`', "").trim().to_owned()
}

/// The open entries of a questions file (`## Q-<n>` and `- Field: value` lines, as `questions.py` writes it).
fn open_questions(text: &str) -> Vec<Question> {
    let mut entries: Vec<(String, Vec<(String, String)>)> = Vec::new();
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("## ") {
            let id = rest.trim_end();
            let number = id.strip_prefix("Q-").unwrap_or("");
            if !number.is_empty() && number.chars().all(|c| c.is_ascii_digit()) {
                entries.push((id.to_owned(), Vec::new()));
            } else {
                // Another heading ends the entry; its lines are not fields.
                entries.push((String::new(), Vec::new()));
            }
        } else if let Some((_, fields)) = entries.last_mut()
            && let Some(field) = line.strip_prefix("- ")
            && let Some((key, value)) = field.split_once(':')
            && !key.is_empty()
            && key.chars().all(|c| c.is_ascii_alphabetic())
        {
            let value = value.strip_prefix(' ').unwrap_or(value).trim_end();
            fields.push((key.to_owned(), value.to_owned()));
        }
    }
    let get = |fields: &[(String, String)], key: &str| {
        fields
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| plain(value))
    };
    entries
        .into_iter()
        .filter(|(id, _)| !id.is_empty())
        .filter(|(_, fields)| get(fields, "Status").is_some_and(|status| status == "open"))
        .map(|(id, fields)| Question {
            id,
            question: get(&fields, "Question").unwrap_or_default(),
            recommendation: get(&fields, "Recommendation"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn in_progress(row: &str, pattern: &str) -> Option<String> {
        task_in_progress(row, &Regex::new(pattern).expect("a pattern"))
    }

    #[test]
    fn the_id_after_the_in_progress_marker_wins_over_earlier_ones() {
        let row = "`0.1` (shell). T4, T5 done. In progress: T9 (diff view)";
        assert_eq!(in_progress(row, DEFAULT_TASK_ID).as_deref(), Some("T9"));
        assert_eq!(
            in_progress("T2 hecho; en curso: T3", DEFAULT_TASK_ID).as_deref(),
            Some("T3")
        );
    }

    #[test]
    fn a_row_without_a_marker_gives_its_first_id() {
        assert_eq!(
            in_progress("F0 — the workflow", DEFAULT_TASK_ID).as_deref(),
            Some("F0")
        );
        assert_eq!(in_progress("nothing yet", DEFAULT_TASK_ID), None);
    }

    #[test]
    fn a_marker_without_an_id_after_it_gives_none_not_a_done_task() {
        assert_eq!(
            in_progress("T8 done. In progress: planning", DEFAULT_TASK_ID),
            None
        );
    }

    #[test]
    fn the_marker_is_found_after_text_that_changes_length_when_lower_cased() {
        // `İ` lower-cases to two characters, three bytes for its two.
        let row = "İİİİ T1 done. IN PROGRESS: T2";
        assert_eq!(in_progress(row, DEFAULT_TASK_ID).as_deref(), Some("T2"));
    }

    #[test]
    fn an_id_inside_a_word_is_not_taken() {
        assert_eq!(
            in_progress("the A1B2C chunk, then D7", DEFAULT_TASK_ID).as_deref(),
            Some("D7")
        );
    }

    #[test]
    fn a_pattern_with_a_non_word_edge_still_matches() {
        assert_eq!(
            in_progress("In progress: #12", r"#\d+").as_deref(),
            Some("#12")
        );
        assert_eq!(
            in_progress("work on ABC-12", r"[A-Z]+-\d+").as_deref(),
            Some("ABC-12")
        );
    }

    #[test]
    fn plain_removes_markup_and_keeps_link_text() {
        assert_eq!(plain("**a** `b` [c](d) e"), "a b c e");
        assert_eq!(plain("[a] (b) [c]"), "[a] (b) [c]");
        assert_eq!(plain("  [open"), "[open");
    }

    #[test]
    fn first_separator_skips_escaped_pipes() {
        assert_eq!(first_separator("a \\| b | c"), Some(7));
        assert_eq!(first_separator("a \\\\| b"), Some(4));
        assert_eq!(first_separator("a b"), None);
    }

    #[test]
    fn the_lock_wait_is_the_configured_one_or_the_workflow_default() {
        for (config, seconds) in [
            (None, 10),
            (Some("{}"), 10),
            (Some(r#"{"handoff": {"lockWait": 3}}"#), 3),
            (Some(r#"{"handoff": {"lockWait": 0}}"#), 0),
            (Some(r#"{"handoff": {"lockWait": -1}}"#), 10),
            (Some(r#"{"handoff": {"lockWait": "3"}}"#), 10),
            (Some(r#"{"handoff": {"lockWait": true}}"#), 10),
        ] {
            let dir = tempfile::tempdir().expect("a temporary folder");
            if let Some(config) = config {
                fs::create_dir(dir.path().join(".claude")).expect("the folder");
                fs::write(dir.path().join(CONFIG_PATH), config).expect("the settings");
            }
            let mut notices = Vec::new();
            let paths = read_paths(dir.path(), &mut notices);
            assert_eq!(paths.lock_wait, seconds, "{config:?}");
            assert!(notices.is_empty(), "{notices:?}");
        }
    }

    #[test]
    fn separator_rows_are_told_from_data_rows() {
        assert!(is_separator("|---|:--:|"));
        assert!(is_separator("| --- | --- |"));
        assert!(!is_separator("| **a** | - |"));
    }
}
