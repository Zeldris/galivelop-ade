//! Answering a question of a Galivelop-workflow questions file (T37), as `questions.py answer` writes it.

use std::collections::HashSet;
use std::error::Error;
use std::fmt;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, Write};
use std::path::Path;
use std::str::FromStr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use crate::git::GitCli;
use crate::workflow::{self, Notice, Problem, Source};

/// Why a question was not answered. The questions file is left as it was in every case.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnswerError {
    /// The text given as a [`Date`] is not a day written `YYYY-MM-DD`.
    BadDate { date: String },
    /// Nothing is left of the answer once it is one trimmed line.
    EmptyAnswer,
    /// `gw.json` cannot be used, so which file to write is not known.
    Config(Notice),
    /// The configured path is absolute, has `..` or resolves outside the workspace root.
    OutsideRoot { path: String },
    /// There is no questions file.
    Missing { path: String },
    /// The questions file cannot be read.
    Unreadable { path: String, why: String },
    /// The questions file is not UTF-8.
    NotUtf8 { path: String },
    /// The questions file is over [`workflow::SOURCE_LIMIT`], or would be once answered.
    TooLarge { path: String },
    /// Two entries have this id.
    RepeatedId { id: String },
    /// An entry has a `Status` that is not `open`, `answered` or `accepted-risk` (empty when it has none).
    BadStatus { id: String, status: String },
    /// No entry has this id.
    UnknownQuestion { id: String },
    /// The question has another state than `open`.
    NotOpen { id: String, status: String },
    /// Another writer still held the lock after `handoff.lockWait` seconds.
    Locked { seconds: u64 },
    /// The new file could not be written over the old one.
    Write { path: String, why: String },
}

impl fmt::Display for AnswerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let file = |f: &mut fmt::Formatter<'_>, path: &str, problem: Problem| {
            write!(f, "questions (`{path}`) {problem}")
        };
        match self {
            Self::BadDate { date } => write!(f, "{date:?} is not a date written YYYY-MM-DD"),
            Self::EmptyAnswer => f.write_str("the answer is empty"),
            Self::Config(notice) => notice.fmt(f),
            Self::OutsideRoot { path } => file(f, path, Problem::OutsideRoot),
            Self::Missing { path } => file(f, path, Problem::Missing),
            Self::Unreadable { path, why } => file(f, path, Problem::Unreadable(why.clone())),
            Self::NotUtf8 { path } => file(f, path, Problem::NotUtf8),
            Self::TooLarge { path } => file(f, path, Problem::TooLarge),
            Self::RepeatedId { id } => write!(f, "{id} appears twice in the questions file"),
            Self::BadStatus { id, status } => {
                let known = STATES.join(", ");
                write!(f, "{id} has Status '{status}', not one of {known}")
            }
            Self::UnknownQuestion { id } => write!(f, "{id} does not exist"),
            Self::NotOpen { id, status } => write!(f, "{id} is already {status}"),
            Self::Locked { seconds } => {
                write!(f, "another writer held the questions lock for {seconds}s")
            }
            Self::Write { path, why } => write!(f, "could not write `{path}`: {why}"),
        }
    }
}

impl Error for AnswerError {}

/// A calendar day, the only thing written as the date of an answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Date(jiff::civil::Date);

impl Date {
    /// The day it is in the system's time zone, as Python's `date.today()` gives it.
    pub fn today() -> Self {
        Self(jiff::Zoned::now().date())
    }
}

impl FromStr for Date {
    type Err = AnswerError;

    /// Takes `YYYY-MM-DD` and nothing else.
    fn from_str(text: &str) -> Result<Self, AnswerError> {
        let shaped = text.len() == 10
            && text.bytes().enumerate().all(|(at, byte)| match at {
                4 | 7 => byte == b'-',
                _ => byte.is_ascii_digit(),
            });
        shaped
            .then(|| text.parse().ok())
            .flatten()
            .map(Self)
            .ok_or_else(|| AnswerError::BadDate {
                date: text.to_owned(),
            })
    }
}

/// `YYYY-MM-DD`.
impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

const STATES: [&str; 3] = ["open", "answered", "accepted-risk"];

/// The header `questions.py` gives a file that has none.
const HEADER: &str = "# Questions\n\n\
Questions for the user, one entry each; `python3 .claude/gw/scripts/questions.py` reads and rewrites this\n\
file (format: header of scripts/questions.py). Answer by number: `questions.py answer \"5. a, 6. ok\"`.\n\n";

const LOCK_NAME: &str = "gw/questions.lock";
const LOCK_RETRY: Duration = Duration::from_millis(100);

/// Answers the open question `number` of the workspace at `root` with `answer`, dated `date`, and
/// rewrites the questions file byte for byte as `questions.py answer` does on this platform. It waits for the
/// script's lock, so it can block for `handoff.lockWait` seconds.
pub fn answer_question(
    root: &Path,
    number: u64,
    answer: &str,
    date: Date,
) -> Result<(), AnswerError> {
    let answer = clean_answer(answer).ok_or(AnswerError::EmptyAnswer)?;
    let mut notices = Vec::new();
    let paths = workflow::read_paths(root, &mut notices);
    if let Some(notice) = notices.into_iter().next() {
        return Err(AnswerError::Config(notice));
    }
    // Held until this call returns.
    let _lock = lock(root, paths.lock_wait)?;
    let path = paths.questions;
    let (real, text) = workflow::read_file(root, &path, Source::Questions).map_err(unread)?;
    let mut rewritten = rewrite(&text, &number.to_string(), &answer, &date.to_string())?;
    // The script writes in text mode: the line ending of its platform.
    if cfg!(windows) {
        rewritten = rewritten.replace('\n', "\r\n");
    }
    // A longer file would be written once and never read again.
    if rewritten.len() > workflow::SOURCE_LIMIT {
        return Err(AnswerError::TooLarge { path });
    }
    replace(&real, rewritten.as_bytes()).map_err(|error| AnswerError::Write {
        path,
        why: error.to_string(),
    })
}

/// The refusal for a questions file that gave no text.
fn unread(notice: Notice) -> AnswerError {
    let path = notice.path;
    match notice.problem {
        Problem::OutsideRoot => AnswerError::OutsideRoot { path },
        Problem::Missing => AnswerError::Missing { path },
        Problem::NotUtf8 => AnswerError::NotUtf8 { path },
        Problem::TooLarge => AnswerError::TooLarge { path },
        Problem::Unreadable(why) => AnswerError::Unreadable { path, why },
        // Reading a file gives none of the others.
        other => AnswerError::Unreadable {
            path,
            why: other.to_string(),
        },
    }
}

/// What Python's `str.isspace` holds: Unicode white space and the four information separators.
fn is_space(c: char) -> bool {
    c.is_whitespace() || ('\x1c'..='\x1f').contains(&c)
}

fn strip(text: &str) -> &str {
    text.trim_matches(is_space)
}

/// The answer on one line, without trailing `,` and `;`; `None` when nothing is left.
fn clean_answer(text: &str) -> Option<String> {
    let words: Vec<&str> = text
        .split(is_space)
        .filter(|word| !word.is_empty())
        .collect();
    let line = words.join(" ");
    let answer = strip(line.trim_end_matches([',', ';']));
    (!answer.is_empty()).then(|| answer.to_owned())
}

/// The lines of `text` as Python reads and splits them: universal newlines, then `str.splitlines`.
fn lines(text: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut start = 0;
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        if !matches!(
            c,
            '\n' | '\r' | '\x0b' | '\x0c' | '\x1c'..='\x1e' | '\u{85}' | '\u{2028}' | '\u{2029}'
        ) {
            continue;
        }
        lines.push(&text[start..at]);
        start = at + c.len_utf8();
        if c == '\r' && chars.next_if(|&(_, next)| next == '\n').is_some() {
            start += 1;
        }
    }
    if start < text.len() {
        lines.push(&text[start..]);
    }
    lines
}

struct Entry {
    /// The digits of the id without leading zeros.
    number: String,
    /// The lines under the heading, unknown ones among them.
    lines: Vec<String>,
}

/// The number of a `## Q-<n>` line.
fn heading(line: &str) -> Option<String> {
    let rest = line.strip_prefix("## Q-")?;
    let end = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    let (digits, tail) = rest.split_at(end);
    if digits.is_empty() || !tail.chars().all(is_space) {
        return None;
    }
    let digits = digits.trim_start_matches('0');
    Some(if digits.is_empty() { "0" } else { digits }.to_owned())
}

/// The name and raw value of a `- Field: value` line.
fn field(line: &str) -> Option<(&str, &str)> {
    let (name, value) = line.strip_prefix("- ")?.split_once(':')?;
    (!name.is_empty() && name.bytes().all(|byte| byte.is_ascii_alphabetic()))
        .then_some((name, value))
}

impl Entry {
    fn id(&self) -> String {
        format!("Q-{}", self.number)
    }

    /// The value of the first `Status` line, empty without one.
    fn status(&self) -> &str {
        self.lines
            .iter()
            .filter_map(|line| field(line))
            .find(|(name, _)| *name == "Status")
            .map_or("", |(_, value)| strip(value))
    }

    /// The number of lines up to the last one that is not blank.
    fn body_len(&self) -> usize {
        self.lines
            .iter()
            .rposition(|line| !strip(line).is_empty())
            .map_or(0, |at| at + 1)
    }

    /// Replaces the field's first line, or adds one after the last line that is not blank.
    fn set(&mut self, name: &str, value: &str) {
        let new = format!("- {name}: {value}");
        let found = self
            .lines
            .iter()
            .position(|line| field(line).is_some_and(|(found, _)| found == name));
        match found {
            Some(at) => self.lines[at] = new,
            None => self.lines.insert(self.body_len(), new),
        }
    }

    /// The entry without trailing blank lines.
    fn render(&self) -> String {
        let mut out = format!("## {}\n", self.id());
        for line in &self.lines[..self.body_len()] {
            out.push_str(line);
            out.push('\n');
        }
        out
    }
}

/// The header (empty, or ending in a blank line) and the entries.
fn parse(text: &str) -> Result<(String, Vec<Entry>), AnswerError> {
    let mut header = Vec::new();
    let mut entries: Vec<Entry> = Vec::new();
    for line in lines(text) {
        if let Some(number) = heading(line) {
            entries.push(Entry {
                number,
                lines: Vec::new(),
            });
        } else if let Some(entry) = entries.last_mut() {
            entry.lines.push(line.to_owned());
        } else {
            header.push(line);
        }
    }
    let mut seen = HashSet::new();
    for entry in &entries {
        if !seen.insert(entry.number.as_str()) {
            return Err(AnswerError::RepeatedId { id: entry.id() });
        }
        if !STATES.contains(&entry.status()) {
            return Err(AnswerError::BadStatus {
                id: entry.id(),
                status: entry.status().to_owned(),
            });
        }
    }
    let mut head = header.join("\n").trim_end_matches('\n').to_owned();
    if !head.is_empty() {
        head.push_str("\n\n");
    }
    Ok((head, entries))
}

/// The new text of the file, with `\n` line endings.
fn rewrite(text: &str, number: &str, answer: &str, date: &str) -> Result<String, AnswerError> {
    let (header, mut entries) = parse(text)?;
    let id = format!("Q-{number}");
    let Some(entry) = entries.iter_mut().find(|entry| entry.number == number) else {
        return Err(AnswerError::UnknownQuestion { id });
    };
    if entry.status() != "open" {
        let status = entry.status().to_owned();
        return Err(AnswerError::NotOpen { id, status });
    }
    entry.set("Status", "answered");
    entry.set("Answer", answer);
    entry.set("Answered", date);
    let mut out = if header.is_empty() {
        HEADER.to_owned()
    } else {
        header
    };
    let rendered: Vec<String> = entries.iter().map(Entry::render).collect();
    out.push_str(&rendered.join("\n"));
    Ok(out)
}

/// Takes the lock `questions.py` takes, waiting `seconds` for it. `None` when there is no lock to take: no git
/// directory, a lock file that cannot be made, or a platform or file system without locks.
fn lock(root: &Path, seconds: u64) -> Result<Option<File>, AnswerError> {
    let Ok(path) = GitCli::default().git_path(root, LOCK_NAME) else {
        return Ok(None);
    };
    let opened = path
        .parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| {
            OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false)
                .open(&path)
        });
    let Ok(file) = opened else {
        return Ok(None);
    };
    let started = Instant::now();
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(Some(file)),
            Err(TryLockError::Error(_)) => return Ok(None),
            Err(TryLockError::WouldBlock) => {}
        }
        if started.elapsed() >= Duration::from_secs(seconds) {
            return Err(AnswerError::Locked { seconds });
        }
        thread::sleep(LOCK_RETRY);
    }
}

/// Writes `bytes` to a new temporary file next to `target` and renames it over it; the temporary file is removed when
/// anything fails.
fn replace(target: &Path, bytes: &[u8]) -> io::Result<()> {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let mut name = target.file_name().unwrap_or_default().to_os_string();
    name.push(format!(
        ".{}-{}.gw-tmp",
        std::process::id(),
        COUNT.fetch_add(1, Ordering::Relaxed)
    ));
    let temporary = target.with_file_name(name);
    // `create_new` never follows a link someone left under that name.
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)?;
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    let renamed = written.and_then(|()| fs::rename(&temporary, target));
    if renamed.is_err() {
        // The first failure is the one to report.
        let _ = fs::remove_file(&temporary);
    }
    renamed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_temporary_file_is_removed_when_the_rename_fails() {
        let dir = tempfile::tempdir().expect("a temporary folder");
        // A folder that is not empty cannot be renamed over.
        let target = dir.path().join("questions.md");
        fs::create_dir_all(target.join("inside")).expect("the folders");
        replace(&target, b"new").expect_err("the rename fails");
        let left: Vec<_> = fs::read_dir(dir.path()).expect("the folder").collect();
        assert_eq!(left.len(), 1, "{left:?}");
    }
}
