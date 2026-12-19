//! The stored history of a session (T14 A): `gvade.session/1`, a JSONL file per session that is only ever appended to.
//!
//! The first line is the header; each next line is one event. A last line cut short by a crash is skipped on read and
//! reported, never fatal.

use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::agent::Spend;
use crate::agent::acp::{self, PlanEntryStatus, ToolCallStatus, ToolKind};
use crate::session::transcript::{Entry, ToolEntry};

/// The schema of the header line.
pub const SCHEMA: &str = "gvade.session/1";

/// Why the store could not do what was asked.
#[derive(Debug)]
pub enum StoreError {
    /// The system names no data folder.
    NoDataDir,
    /// A file or folder could not be read or written.
    Io { path: PathBuf, source: io::Error },
    /// The file is of a schema this version does not read.
    UnknownSchema { path: PathBuf, schema: String },
    /// The first line is not a header.
    BadHeader { path: PathBuf, reason: String },
    /// An id that would leave the store's folder.
    BadId(String),
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoDataDir => write!(f, "the system names no data folder"),
            Self::Io { path, source } => write!(f, "{}: {source}", path.display()),
            Self::UnknownSchema { path, schema } => {
                write!(f, "{}: unknown schema {schema:?}", path.display())
            }
            Self::BadHeader { path, reason } => {
                write!(f, "{}: bad header: {reason}", path.display())
            }
            Self::BadId(id) => write!(f, "not a usable id: {id:?}"),
        }
    }
}

impl std::error::Error for StoreError {}

#[derive(Serialize, Deserialize)]
struct Header {
    schema: String,
    session: String,
    repo: String,
    started: u64,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Event {
    User {
        text: String,
    },
    Agent {
        text: String,
    },
    Thought {
        text: String,
    },
    Tool {
        id: String,
        kind: ToolKind,
        title: String,
        status: ToolCallStatus,
    },
    Plan {
        items: Vec<(String, PlanEntryStatus)>,
    },
    Note {
        text: String,
    },
    Spend {
        cost: Option<acp::Cost>,
        usage: Option<acp::Usage>,
    },
}

impl Event {
    fn of(entry: &Entry) -> Option<Self> {
        Some(match entry {
            Entry::User(text) => Self::User { text: text.clone() },
            Entry::Agent(text) => Self::Agent { text: text.clone() },
            Entry::Thought(text) => Self::Thought { text: text.clone() },
            Entry::Tool(t) => Self::Tool {
                id: t.id.clone(),
                kind: t.kind,
                title: t.title.clone(),
                status: t.status,
            },
            Entry::Plan(items) => Self::Plan {
                items: items.clone(),
            },
            Entry::Note(text) => Self::Note { text: text.clone() },
            // A marker of the in-memory cut, not something the session did.
            Entry::Trimmed(_) => return None,
        })
    }
}

/// A line that could not be read and was skipped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skipped {
    /// How many lines were skipped.
    pub count: usize,
    /// Why the first one was.
    pub first_reason: String,
}

/// A stored session read back.
#[derive(Debug, Clone, PartialEq)]
pub struct Loaded {
    pub entries: Vec<Entry>,
    /// The last spend written, if any.
    pub spend: Option<Spend>,
    /// Set when lines were skipped.
    pub skipped: Option<Skipped>,
}

/// A stored session, as listed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionInfo {
    pub id: String,
    /// When it started, from its header.
    pub started: SystemTime,
    /// When its file was last written.
    pub last_event: SystemTime,
    /// Input plus output tokens of the last spend the session stored, if it stored one with usage. Read from the
    /// last 64 KiB of the file.
    pub tokens: Option<u64>,
}

/// Where the sessions are kept.
#[derive(Debug, Clone)]
pub struct Store {
    root: PathBuf,
}

fn io_err(path: &Path) -> impl FnOnce(io::Error) -> StoreError + '_ {
    move |source| StoreError::Io {
        path: path.to_path_buf(),
        source,
    }
}

fn check_id(id: &str) -> Result<(), StoreError> {
    let stem = id.split('.').next().unwrap_or("").to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.len() == 4
            && stem.as_bytes()[3].is_ascii_digit()
            && stem.as_bytes()[3] != b'0');
    let bad = id.is_empty()
        || id.len() > 128
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        || id.starts_with('.')
        || id.ends_with('.')
        || reserved;
    if bad {
        Err(StoreError::BadId(id.to_string()))
    } else {
        Ok(())
    }
}

fn secs(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

impl Store {
    /// A store under `root`: sessions are `<root>/<repo-id>/<session-id>.jsonl`.
    pub fn at(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// `gvade/sessions` in the user's data folder.
    pub fn in_data_dir() -> Result<Self, StoreError> {
        let dir = dirs::data_dir().ok_or(StoreError::NoDataDir)?;
        Ok(Self::at(dir.join("gvade").join("sessions")))
    }

    /// Where the file of a session is.
    pub fn path(&self, repo_id: &str, session_id: &str) -> Result<PathBuf, StoreError> {
        check_id(repo_id)?;
        check_id(session_id)?;
        Ok(self.root.join(repo_id).join(format!("{session_id}.jsonl")))
    }

    /// Opens a writer for a session, creating its folders and header on the first write.
    pub fn writer(&self, repo_id: &str, session_id: &str) -> Result<SessionWriter, StoreError> {
        Ok(SessionWriter {
            path: self.path(repo_id, session_id)?,
            repo: repo_id.to_string(),
            session: session_id.to_string(),
        })
    }

    /// The sessions of a repository, the one last written first. With no folder, none.
    pub fn list(&self, repo_id: &str) -> Result<Vec<SessionInfo>, StoreError> {
        check_id(repo_id)?;
        let dir = self.root.join(repo_id);
        let read = match fs::read_dir(&dir) {
            Ok(read) => read,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(io_err(&dir)(e)),
        };
        let mut found = Vec::new();
        for item in read {
            let Ok(item) = item else { continue };
            let path = item.path();
            if path.extension().and_then(|e| e.to_str()) != Some("jsonl") {
                continue;
            }
            let Some(id) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            let Ok(meta) = fs::metadata(&path) else {
                continue;
            };
            let Ok(last_event) = meta.modified() else {
                continue;
            };
            if !meta.is_file() {
                continue;
            }
            let Ok(header) = read_header(&path) else {
                continue;
            };
            let started = UNIX_EPOCH
                .checked_add(std::time::Duration::from_secs(header.started))
                .unwrap_or(last_event);
            found.push(SessionInfo {
                id: id.to_string(),
                started,
                last_event,
                tokens: last_spend_tokens(&path),
            });
        }
        found.sort_by(|a, b| b.last_event.cmp(&a.last_event).then(a.id.cmp(&b.id)));
        Ok(found)
    }

    /// Reads a session. Lines that cannot be read are skipped and reported in the result.
    pub fn load(&self, repo_id: &str, session_id: &str) -> Result<Loaded, StoreError> {
        let path = self.path(repo_id, session_id)?;
        let file = File::open(&path).map_err(io_err(&path))?;
        let mut lines = BufReader::new(file).split(b'\n');
        let first = lines
            .next()
            .transpose()
            .map_err(io_err(&path))?
            .unwrap_or_default();
        parse_header(&path, &first)?;
        let mut out = Loaded {
            entries: Vec::new(),
            spend: None,
            skipped: None,
        };
        for line in lines {
            let line = line.map_err(io_err(&path))?;
            if line.iter().all(u8::is_ascii_whitespace) {
                continue;
            }
            match serde_json::from_slice::<Event>(&line) {
                Ok(event) => apply(&mut out, event),
                Err(e) => match &mut out.skipped {
                    Some(s) => s.count += 1,
                    None => {
                        out.skipped = Some(Skipped {
                            count: 1,
                            first_reason: e.to_string(),
                        });
                    }
                },
            }
        }
        Ok(out)
    }
}

fn apply(out: &mut Loaded, event: Event) {
    match event {
        Event::User { text } => out.entries.push(Entry::User(text)),
        Event::Agent { text } => out.entries.push(Entry::Agent(text)),
        Event::Thought { text } => out.entries.push(Entry::Thought(text)),
        Event::Note { text } => out.entries.push(Entry::Note(text)),
        Event::Plan { items } => {
            match out
                .entries
                .iter_mut()
                .rev()
                .find(|e| matches!(e, Entry::Plan(_)))
            {
                Some(slot) => *slot = Entry::Plan(items),
                None => out.entries.push(Entry::Plan(items)),
            }
        }
        Event::Tool {
            id,
            kind,
            title,
            status,
        } => {
            let tool = ToolEntry {
                id,
                kind,
                title,
                status,
            };
            let slot = out
                .entries
                .iter_mut()
                .find(|e| matches!(e, Entry::Tool(t) if t.id == tool.id));
            match slot {
                Some(slot) => *slot = Entry::Tool(tool),
                None => out.entries.push(Entry::Tool(tool)),
            }
        }
        Event::Spend { cost, usage } => out.spend = Some(Spend { cost, usage }),
    }
}

fn parse_header(path: &Path, line: &[u8]) -> Result<Header, StoreError> {
    let bad = |reason: String| StoreError::BadHeader {
        path: path.to_path_buf(),
        reason,
    };
    let value: serde_json::Value = serde_json::from_slice(line).map_err(|e| bad(e.to_string()))?;
    let schema = value
        .get("schema")
        .and_then(|s| s.as_str())
        .ok_or_else(|| bad("no schema".to_string()))?;
    if schema != SCHEMA {
        return Err(StoreError::UnknownSchema {
            path: path.to_path_buf(),
            schema: schema.to_string(),
        });
    }
    serde_json::from_value(value).map_err(|e| bad(e.to_string()))
}

/// Input plus output tokens of the last spend line in the last 64 KiB of the file.
fn last_spend_tokens(path: &Path) -> Option<u64> {
    const TAIL: u64 = 64 * 1024;
    let mut file = File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    file.seek(SeekFrom::Start(len.saturating_sub(TAIL))).ok()?;
    let mut buf = Vec::new();
    file.take(TAIL).read_to_end(&mut buf).ok()?;
    buf.split(|b| *b == b'\n').rev().find_map(|line| {
        match serde_json::from_slice::<Event>(line).ok()? {
            Event::Spend { usage, .. } => {
                let u = usage?;
                Some(u.input_tokens.saturating_add(u.output_tokens))
            }
            _ => None,
        }
    })
}

fn read_header(path: &Path) -> Result<Header, StoreError> {
    let file = File::open(path).map_err(io_err(path))?;
    let mut line = Vec::new();
    BufReader::new(file)
        .read_until(b'\n', &mut line)
        .map_err(io_err(path))?;
    parse_header(path, &line)
}

/// Appends the events of one session to its file; nothing already written is rewritten.
#[derive(Debug)]
pub struct SessionWriter {
    path: PathBuf,
    repo: String,
    session: String,
}

impl SessionWriter {
    /// Where the file is.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Writes an entry as one line. A [`Entry::Trimmed`] marker is not stored.
    pub fn append(&self, entry: &Entry) -> Result<(), StoreError> {
        match Event::of(entry) {
            Some(event) => self.write(&event),
            None => Ok(()),
        }
    }

    /// Writes the spend the agent reported.
    pub fn append_spend(&self, spend: &Spend) -> Result<(), StoreError> {
        self.write(&Event::Spend {
            cost: spend.cost.clone(),
            usage: spend.usage.clone(),
        })
    }

    fn write(&self, event: &Event) -> Result<(), StoreError> {
        let mut line = serde_json::to_string(event).map_err(|e| StoreError::Io {
            path: self.path.clone(),
            source: io::Error::other(e),
        })?;
        line.push('\n');
        let fail = io_err(&self.path);
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir).map_err(io_err(dir))?;
        }
        let header = Header {
            schema: SCHEMA.to_string(),
            session: self.session.clone(),
            repo: self.repo.clone(),
            started: secs(SystemTime::now()),
        };
        let header_line = serde_json::to_string(&header).map_err(|e| fail(io::Error::other(e)))?;
        let mut out = String::new();
        // A damaged file (unreadable header) is set aside, never appended to.
        if let Ok(meta) = fs::metadata(&self.path)
            && meta.len() > 0
            && read_header(&self.path).is_err()
        {
            let mut torn = self.path.clone().into_os_string();
            torn.push(".torn");
            fs::rename(&self.path, PathBuf::from(torn)).map_err(io_err(&self.path))?;
        }
        let mut file = match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&self.path)
        {
            Ok(file) => {
                out.push_str(&header_line);
                out.push('\n');
                file
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                let mut file = OpenOptions::new()
                    .read(true)
                    .append(true)
                    .open(&self.path)
                    .map_err(io_err(&self.path))?;
                let len = file.metadata().map_err(io_err(&self.path))?.len();
                if len > 0 {
                    // A line cut short by a crash: end it so the new event starts on its own line.
                    file.seek(SeekFrom::End(-1)).map_err(io_err(&self.path))?;
                    let mut last = [0u8; 1];
                    file.read_exact(&mut last).map_err(io_err(&self.path))?;
                    if last[0] != b'\n' {
                        out.push('\n');
                    }
                }
                file
            }
            Err(e) => return Err(io_err(&self.path)(e)),
        };
        out.push_str(&line);
        file.write_all(out.as_bytes())
            .and_then(|()| file.flush())
            .map_err(io_err(&self.path))
    }
}

/// Wraps a writer so a failing disk is reported once per session, not on every event.
#[derive(Debug)]
pub struct ReportOnce {
    writer: SessionWriter,
    reported: bool,
}

impl ReportOnce {
    pub fn new(writer: SessionWriter) -> Self {
        Self {
            writer,
            reported: false,
        }
    }

    /// Appends; returns the error only the first time one happens.
    pub fn append(&mut self, entry: &Entry) -> Option<StoreError> {
        let result = self.writer.append(entry);
        self.once(result)
    }

    /// Appends a spend; returns the error only the first time one happens.
    pub fn append_spend(&mut self, spend: &Spend) -> Option<StoreError> {
        let result = self.writer.append_spend(spend);
        self.once(result)
    }

    fn once(&mut self, result: Result<(), StoreError>) -> Option<StoreError> {
        match result {
            Err(e) if !self.reported => {
                self.reported = true;
                Some(e)
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn all_entries() -> Vec<Entry> {
        vec![
            Entry::User("hola".into()),
            Entry::Agent("qué tal\nlinea".into()),
            Entry::Thought("hmm".into()),
            Entry::Tool(ToolEntry {
                id: "t1".into(),
                kind: ToolKind::Edit,
                title: "Edit a.rs".into(),
                status: ToolCallStatus::Completed,
            }),
            Entry::Plan(vec![
                ("a".into(), PlanEntryStatus::Pending),
                ("b".into(), PlanEntryStatus::Completed),
            ]),
            Entry::Note("auto".into()),
        ]
    }

    #[test]
    fn list_reports_the_tokens_of_the_last_stored_spend() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path());
        let w = store.writer("r", "s").unwrap();
        w.append(&Entry::User("hi".into())).unwrap();
        assert_eq!(store.list("r").unwrap()[0].tokens, None);
        for (i, o) in [(1, 2), (10, 5)] {
            w.append_spend(&Spend {
                cost: None,
                usage: Some(acp::Usage::new(i + o, i, o)),
            })
            .unwrap();
        }
        assert_eq!(store.list("r").unwrap()[0].tokens, Some(15));
    }

    #[test]
    fn round_trips_every_entry() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path());
        let w = store.writer("r", "s").unwrap();
        for e in all_entries() {
            w.append(&e).unwrap();
        }
        w.append(&Entry::Trimmed(3)).unwrap();
        w.append_spend(&Spend::default()).unwrap();
        let got = store.load("r", "s").unwrap();
        assert_eq!(got.entries, all_entries());
        assert_eq!(got.spend, Some(Spend::default()));
        assert_eq!(got.skipped, None);
        let first = fs::read_to_string(w.path()).unwrap();
        assert!(
            first.starts_with(r#"{"schema":"gvade.session/1","session":"s","repo":"r","started":"#)
        );
    }

    #[test]
    fn torn_last_line_is_skipped_and_reported() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path());
        let w = store.writer("r", "s").unwrap();
        w.append(&Entry::User("uno".into())).unwrap();
        let mut f = OpenOptions::new().append(true).open(w.path()).unwrap();
        f.write_all(br#"{"type":"agent","text":"cor"#).unwrap();
        let got = store.load("r", "s").unwrap();
        assert_eq!(got.entries, vec![Entry::User("uno".into())]);
        let s = got.skipped.unwrap();
        assert_eq!(s.count, 1);
        assert!(s.first_reason.contains("EOF"), "{}", s.first_reason);
    }

    #[test]
    fn unknown_schema_is_refused_by_name() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path());
        let path = store.path("r", "s").unwrap();
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "{\"schema\":\"gvade.session/9\"}\n").unwrap();
        let err = store.load("r", "s").unwrap_err();
        assert!(matches!(err, StoreError::UnknownSchema { .. }));
        assert!(err.to_string().contains("gvade.session/9"), "{err}");
    }

    #[test]
    fn no_data_dir_is_a_typed_error() {
        // `dirs` reads these on Linux; with none of them there is no data folder.
        let none = dirs::data_dir().is_none();
        if none {
            assert!(matches!(Store::in_data_dir(), Err(StoreError::NoDataDir)));
        }
        let e = StoreError::NoDataDir;
        assert_eq!(e.to_string(), "the system names no data folder");
    }

    #[test]
    fn list_orders_by_last_event() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path());
        assert!(store.list("r").unwrap().is_empty());
        for id in ["old", "new"] {
            store
                .writer("r", id)
                .unwrap()
                .append(&Entry::Note("x".into()))
                .unwrap();
        }
        let old = store.path("r", "old").unwrap();
        let t = SystemTime::now() - Duration::from_secs(3600);
        File::options()
            .write(true)
            .open(&old)
            .unwrap()
            .set_modified(t)
            .unwrap();
        let ids: Vec<_> = store.list("r").unwrap().into_iter().map(|s| s.id).collect();
        assert_eq!(ids, ["new", "old"]);
    }

    #[test]
    fn report_once_and_bad_ids() {
        let dir = tempfile::tempdir().unwrap();
        let blocker = dir.path().join("file");
        fs::write(&blocker, "x").unwrap();
        // The repo folder would have to be created under a plain file.
        let store = Store::at(&blocker);
        let mut once = ReportOnce::new(store.writer("r", "s").unwrap());
        assert!(once.append(&Entry::Note("a".into())).is_some());
        assert!(once.append(&Entry::Note("b".into())).is_none());
        assert!(matches!(
            store.writer("../x", "s"),
            Err(StoreError::BadId(_))
        ));
    }

    fn two_notes(store: &Store) -> SessionWriter {
        let w = store.writer("r", "s").unwrap();
        w.append(&Entry::User("uno".into())).unwrap();
        w
    }

    #[test]
    fn append_after_a_torn_line_starts_a_new_line() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path());
        let w = two_notes(&store);
        let mut f = OpenOptions::new().append(true).open(w.path()).unwrap();
        f.write_all(br#"{"type":"agent","text":"cor"#).unwrap();
        w.append(&Entry::Note("later".into())).unwrap();
        let got = store.load("r", "s").unwrap();
        assert_eq!(
            got.entries,
            vec![Entry::User("uno".into()), Entry::Note("later".into())]
        );
        assert_eq!(got.skipped.unwrap().count, 1);
    }

    #[test]
    fn append_after_a_cut_header_starts_a_fresh_file() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path());
        let path = store.path("r", "s").unwrap();
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, r#"{"schema":"gvade.sess"#).unwrap();
        store
            .writer("r", "s")
            .unwrap()
            .append(&Entry::Note("n".into()))
            .unwrap();
        let got = store.load("r", "s").unwrap();
        assert_eq!(got.entries, vec![Entry::Note("n".into())]);
        assert!(path.with_extension("jsonl.torn").exists());
    }

    #[test]
    fn two_writers_write_one_header() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path());
        let a = store.writer("r", "s").unwrap();
        let b = store.writer("r", "s").unwrap();
        a.append(&Entry::Note("a".into())).unwrap();
        b.append(&Entry::Note("b".into())).unwrap();
        let text = fs::read_to_string(a.path()).unwrap();
        assert_eq!(text.matches("gvade.session/1").count(), 1);
        assert_eq!(store.load("r", "s").unwrap().entries.len(), 2);
    }

    #[test]
    fn same_tool_id_and_plan_replace_in_place() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path());
        let w = store.writer("r", "s").unwrap();
        let tool = |status| {
            Entry::Tool(ToolEntry {
                id: "t1".into(),
                kind: ToolKind::Edit,
                title: "Edit".into(),
                status,
            })
        };
        w.append(&tool(ToolCallStatus::InProgress)).unwrap();
        w.append(&Entry::Plan(vec![("a".into(), PlanEntryStatus::Pending)]))
            .unwrap();
        w.append(&Entry::User("x".into())).unwrap();
        w.append(&tool(ToolCallStatus::Completed)).unwrap();
        w.append(&Entry::Plan(vec![("a".into(), PlanEntryStatus::Completed)]))
            .unwrap();
        let got = store.load("r", "s").unwrap();
        assert_eq!(
            got.entries,
            vec![
                tool(ToolCallStatus::Completed),
                Entry::Plan(vec![("a".into(), PlanEntryStatus::Completed)]),
                Entry::User("x".into()),
            ]
        );
    }

    #[test]
    fn huge_started_does_not_panic_in_list() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path());
        let path = store.path("r", "s").unwrap();
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(
            &path,
            format!(
                "{{\"schema\":\"gvade.session/1\",\"session\":\"s\",\"repo\":\"r\",\"started\":{}}}\n",
                u64::MAX
            ),
        )
        .unwrap();
        let got = store.list("r").unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].started, got[0].last_event);
    }

    #[test]
    fn list_skips_files_without_a_valid_header() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path());
        two_notes(&store);
        let bad = store.path("r", "bad").unwrap();
        fs::write(&bad, "garbage\n").unwrap();
        let ids: Vec<_> = store.list("r").unwrap().into_iter().map(|s| s.id).collect();
        assert_eq!(ids, ["s"]);
    }

    #[test]
    fn unsafe_ids_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path());
        for id in [
            "C:x",
            "NUL",
            "nul.txt",
            "x.",
            "a:b",
            ".h",
            "com1",
            "LPT9",
            "a b",
            "a ",
            "",
            &"x".repeat(129),
        ] {
            assert!(
                matches!(store.path("r", id), Err(StoreError::BadId(_))),
                "{id:?}"
            );
        }
        for id in ["0b1c-2d.3_e", "COM0", "console", "abc123"] {
            assert!(store.path("r", id).is_ok(), "{id:?}");
        }
    }
}
