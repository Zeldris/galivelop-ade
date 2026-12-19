//! What a session and a task have spent (T14 A5), read from the token ledger (`docs/metrics/ledger.jsonl`).
//!
//! The ledger is JSONL, one object per line. A line that is not a JSON object is counted and skipped, never fatal.

use std::collections::BTreeMap;
use std::fmt;
use std::fs::File;
use std::io::{self, BufRead, BufReader};
use std::ops::AddAssign;
use std::path::{Path, PathBuf};

use serde_json::Value;

/// Why the ledger could not be read.
#[derive(Debug)]
pub struct SpendError {
    /// The ledger file.
    pub path: PathBuf,
    /// The underlying failure.
    pub source: io::Error,
}

impl fmt::Display for SpendError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.path.display(), self.source)
    }
}

impl std::error::Error for SpendError {}

/// Token counts; a sum of ledger rows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Totals {
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
}

impl Totals {
    /// All four counts added.
    pub fn total(&self) -> u64 {
        self.input
            .saturating_add(self.output)
            .saturating_add(self.cache_read)
            .saturating_add(self.cache_write)
    }
}

impl AddAssign for Totals {
    fn add_assign(&mut self, o: Self) {
        self.input = self.input.saturating_add(o.input);
        self.output = self.output.saturating_add(o.output);
        self.cache_read = self.cache_read.saturating_add(o.cache_read);
        self.cache_write = self.cache_write.saturating_add(o.cache_write);
    }
}

/// The ledger summed per session and per task.
///
/// A row with several `refs` adds its **full** totals to each task id, so the sum over tasks can exceed the sum over
/// sessions. A row without `session` only counts per task, and one without `refs` only per session.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct LedgerSpend {
    pub by_session: BTreeMap<String, Totals>,
    pub by_task: BTreeMap<String, Totals>,
    /// Lines that were not a JSON object.
    pub skipped: usize,
    /// Why the first skipped line was skipped, with its line number.
    pub first_skip_reason: Option<String>,
}

fn num(obj: &serde_json::Map<String, Value>, key: &str) -> Result<u64, String> {
    match obj.get(key) {
        None => Ok(0),
        Some(v) => v
            .as_u64()
            .ok_or_else(|| format!("{key} is not an unsigned integer")),
    }
}

impl LedgerSpend {
    /// Sum the ledger lines of `reader`. A read error on a line counts as a skipped line.
    pub fn from_reader(reader: impl BufRead) -> Self {
        let mut out = Self::default();
        for (i, line) in reader.lines().enumerate() {
            let n = i + 1;
            let line = match line {
                Ok(l) => l,
                Err(e) => {
                    out.skip(format!("line {n}: {e}"));
                    // Only a line that is not UTF-8 lets the reader move on; any other failure would repeat forever.
                    if e.kind() == io::ErrorKind::InvalidData {
                        continue;
                    }
                    break;
                }
            };
            if line.trim().is_empty() {
                continue;
            }
            match serde_json::from_str::<Value>(&line) {
                Ok(Value::Object(obj)) => {
                    if let Err(why) = out.add_row(&obj) {
                        out.skip(format!("line {n}: {why}"));
                    }
                }
                Ok(_) => out.skip(format!("line {n}: not a JSON object")),
                Err(e) => out.skip(format!("line {n}: {e}")),
            }
        }
        out
    }

    /// Sum the ledger file at `path`.
    pub fn from_file(path: &Path) -> Result<Self, SpendError> {
        let err = |source| SpendError {
            path: path.to_path_buf(),
            source,
        };
        let file = File::open(path).map_err(err)?;
        Ok(Self::from_reader(BufReader::new(file)))
    }

    fn skip(&mut self, reason: String) {
        self.skipped += 1;
        self.first_skip_reason.get_or_insert(reason);
    }

    fn add_row(&mut self, obj: &serde_json::Map<String, Value>) -> Result<(), String> {
        let row = Totals {
            input: num(obj, "input")?,
            output: num(obj, "output")?,
            cache_read: num(obj, "cacheRead")?,
            cache_write: num(obj, "cacheWrite")?,
        };
        if let Some(s) = obj.get("session").and_then(Value::as_str) {
            *self.by_session.entry(s.to_owned()).or_default() += row;
        }
        if let Some(refs) = obj.get("refs").and_then(Value::as_array) {
            for id in refs.iter().filter_map(Value::as_str) {
                *self.by_task.entry(id.to_owned()).or_default() += row;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(s: &str) -> LedgerSpend {
        LedgerSpend::from_reader(s.as_bytes())
    }

    #[test]
    fn sums_per_session_and_per_task() {
        let l = read(concat!(
            r#"{"session":"a","refs":["T1"],"input":1,"output":2,"cacheRead":3,"cacheWrite":4}"#,
            "\n",
            r#"{"session":"a","refs":["T1"],"input":10,"output":20,"cacheRead":30,"cacheWrite":40}"#,
            "\n",
            r#"{"session":"b","refs":["T2"],"input":5}"#,
            "\n",
        ));
        let a = l.by_session["a"];
        assert_eq!(a.input, 11);
        assert_eq!(a.output, 22);
        assert_eq!(a.cache_read, 33);
        assert_eq!(a.cache_write, 44);
        assert_eq!(a.total(), 110);
        assert_eq!(l.by_task["T1"], a);
        assert_eq!(l.by_task["T2"].input, 5);
        assert_eq!(l.skipped, 0);
    }

    #[test]
    fn multi_ref_row_counts_for_each_task() {
        let l = read(r#"{"session":"a","refs":["T1","T2"],"input":7,"output":1}"#);
        assert_eq!(l.by_task["T1"].total(), 8);
        assert_eq!(l.by_task["T2"].total(), 8);
        assert_eq!(l.by_session["a"].total(), 8);
    }

    #[test]
    fn row_without_session_or_refs_counts_in_the_other_map_only() {
        let l = read("{\"refs\":[\"T1\"],\"input\":3}\n{\"session\":\"s\",\"input\":4}");
        assert_eq!(l.by_task.len(), 1);
        assert_eq!(l.by_task["T1"].input, 3);
        assert_eq!(l.by_session.len(), 1);
        assert_eq!(l.by_session["s"].input, 4);
    }

    #[test]
    fn missing_numeric_field_is_zero() {
        let l = read(r#"{"session":"a","refs":["T1"],"output":9}"#);
        let t = l.by_session["a"];
        assert_eq!(t.input, 0);
        assert_eq!(t.output, 9);
        assert_eq!(t.cache_read, 0);
        assert_eq!(t.cache_write, 0);
    }

    #[test]
    fn malformed_line_is_skipped_with_its_reason() {
        let l = read(
            "{\"session\":\"a\",\"input\":1}\nnot json\n[1]\n{\"session\":\"a\",\"input\":2}\n",
        );
        assert_eq!(l.skipped, 2);
        assert_eq!(l.by_session["a"].input, 3);
        let why = l.first_skip_reason.expect("a reason");
        assert!(why.starts_with("line 2: "), "{why}");
        assert!(why.contains("expected"), "{why}");
    }

    #[test]
    fn non_object_reason_is_named() {
        let l = read("[1]");
        assert_eq!(
            l.first_skip_reason.as_deref(),
            Some("line 1: not a JSON object")
        );
    }

    #[test]
    fn blank_line_is_ignored_not_counted() {
        let l = read("\n  \n{\"session\":\"a\",\"input\":1}\n\n");
        assert_eq!(l.skipped, 0);
        assert!(l.first_skip_reason.is_none());
        assert_eq!(l.by_session["a"].input, 1);
    }

    #[test]
    fn failing_reader_terminates_with_a_reason() {
        struct Broken;
        impl io::Read for Broken {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(io::Error::other("disk gone"))
            }
        }
        let l = LedgerSpend::from_reader(BufReader::new(Broken));
        assert_eq!(l.skipped, 1);
        assert!(l.first_skip_reason.unwrap().contains("disk gone"));
    }

    #[test]
    fn non_integer_token_field_is_skipped_with_reason() {
        let l = read(r#"{"session":"a","input":"12"}"#);
        assert_eq!(l.skipped, 1);
        assert!(l.by_session.is_empty());
        let why = l.first_skip_reason.unwrap();
        assert_eq!(why, "line 1: input is not an unsigned integer");
    }

    #[test]
    fn from_file_on_a_missing_path_names_it() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("nope.jsonl");
        let err = LedgerSpend::from_file(&path).expect_err("missing file");
        assert!(err.to_string().contains("nope.jsonl"), "{err}");
        assert_eq!(err.path, path);
    }
}
