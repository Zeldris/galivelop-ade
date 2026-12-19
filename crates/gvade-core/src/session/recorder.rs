//! Writes the live transcript to the session store as it grows (T14 A3).
//!
//! [`Recorder::record`] runs on the caller's thread but only compares the transcript with what it already sent and
//! hands clones of the difference to a small writer thread, so no disk write happens on the UI thread. A write that
//! fails is kept once ([`Recorder::take_error`]) and never stops the session. Dropping the recorder writes what is
//! queued and joins the thread.
//!
//! A message or thought that is still growing (the last entry) is held back until something follows it or
//! [`Recorder::settle`] is called (turn over, session closing). A chunk that arrives after a settle starts a new
//! stored entry, which a reader sees as a second message. Text that keeps growing in an entry that was sent already
//! (the transcript extends its last message in place) is sent as its missing tail in a new stored entry, so nothing
//! is lost; the reader sees the tail as a separate message.

use std::collections::HashMap;
use std::path::Path;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use crate::agent::Spend;
use crate::session::store::{ReportOnce, Store, StoreError};
use crate::session::transcript::{Entry, ToolEntry, Transcript};

enum Job {
    Entry(Entry),
    Spend(Spend),
    Flush(Sender<()>),
}

struct Live {
    tx: Sender<Job>,
    thread: Option<JoinHandle<()>>,
    error: Arc<Mutex<Option<StoreError>>>,
}

/// The id a workspace gets in the store: `r` and 16 hex digits of an FNV-1a hash of its path. Stable across
/// versions (unlike `DefaultHasher`) and always accepted by the store's id check.
pub fn repo_id(root: &Path) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in root.to_string_lossy().as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("r{hash:016x}")
}

/// Follows a [`Transcript`] and appends what is new to the store.
pub struct Recorder {
    live: Option<Live>,
    unavailable: Option<StoreError>,
    /// Entries (counted from the start of the session, trims included) before this one were sent.
    next: usize,
    tools: HashMap<String, ToolEntry>,
    plan: Option<Vec<(String, crate::agent::acp::PlanEntryStatus)>>,
    spend: Option<Spend>,
    /// The absolute index of the last text entry sent and how many bytes of its text went out.
    sent_text: Option<(usize, usize)>,
}

/// The text of a message-like entry.
fn text_of(entry: &Entry) -> Option<&str> {
    match entry {
        Entry::User(t) | Entry::Agent(t) | Entry::Thought(t) | Entry::Note(t) => Some(t),
        _ => None,
    }
}

/// An entry of the same kind as `entry` holding `text`.
fn same_kind(entry: &Entry, text: String) -> Entry {
    match entry {
        Entry::User(_) => Entry::User(text),
        Entry::Agent(_) => Entry::Agent(text),
        Entry::Thought(_) => Entry::Thought(text),
        _ => Entry::Note(text),
    }
}

impl Recorder {
    /// A recorder for `session` of `repo` in `store`. With no store (`NoDataDir`) or an unusable id, nothing is
    /// written and the reason is in [`Self::unavailable`].
    pub fn new(store: Result<Store, StoreError>, repo: &str, session: &str) -> Self {
        let writer = store.and_then(|s| s.writer(repo, session));
        let mut me = Self {
            live: None,
            unavailable: None,
            next: 0,
            tools: HashMap::new(),
            plan: None,
            spend: None,
            sent_text: None,
        };
        match writer {
            Err(e) => me.unavailable = Some(e),
            Ok(writer) => {
                let (tx, rx) = mpsc::channel::<Job>();
                let error = Arc::new(Mutex::new(None));
                let slot = Arc::clone(&error);
                let mut once = ReportOnce::new(writer);
                let thread = std::thread::spawn(move || {
                    for job in rx {
                        let failed = match job {
                            Job::Entry(e) => once.append(&e),
                            Job::Spend(s) => once.append_spend(&s),
                            Job::Flush(ack) => {
                                let _ = ack.send(());
                                None
                            }
                        };
                        if let Some(e) = failed
                            && let Ok(mut slot) = slot.lock()
                        {
                            *slot = Some(e);
                        }
                    }
                });
                me.live = Some(Live {
                    tx,
                    thread: Some(thread),
                    error,
                });
            }
        }
        me
    }

    /// Why nothing is recorded, when the store could not be opened.
    pub fn unavailable(&self) -> Option<&StoreError> {
        self.unavailable.as_ref()
    }

    /// The first write error of the session, once; later ones are dropped.
    pub fn take_error(&self) -> Option<StoreError> {
        self.live.as_ref()?.error.lock().ok()?.take()
    }

    /// Sends what is new in `transcript`, holding back an entry that may still be growing.
    pub fn record(&mut self, transcript: &Transcript) {
        self.send_new(transcript, false);
    }

    /// [`Self::record`] with the last entry included: the turn is over or the session is closing.
    pub fn settle(&mut self, transcript: &Transcript) {
        self.send_new(transcript, true);
    }

    /// Waits until everything sent was written (for tests and for closing).
    pub fn flush(&self) {
        if let Some(live) = &self.live {
            let (ack, done) = mpsc::channel();
            if live.tx.send(Job::Flush(ack)).is_ok() {
                let _ = done.recv();
            }
        }
    }

    fn send(&self, job: Job) {
        if let Some(live) = &self.live
            && live.tx.send(job).is_err()
            && let Ok(mut slot) = live.error.lock()
            && slot.is_none()
        {
            *slot = Some(StoreError::Io {
                path: std::path::PathBuf::new(),
                source: std::io::Error::other("the session writer stopped"),
            });
        }
    }

    fn send_new(&mut self, transcript: &Transcript, all: bool) {
        if self.live.is_none() {
            return;
        }
        let entries = transcript.entries();
        // Where the first entry of the slice is, counted from the start of the session.
        let (first_abs, skip) = match entries.first() {
            Some(Entry::Trimmed(n)) => (*n, 1),
            _ => (0, 0),
        };
        let start = self.next.max(first_abs) - first_abs + skip;
        let growing = |e: &Entry| {
            matches!(
                e,
                Entry::User(_) | Entry::Agent(_) | Entry::Thought(_) | Entry::Note(_)
            )
        };
        let mut end = entries.len();
        if !all && entries.last().is_some_and(growing) {
            end -= 1;
        }
        let end = end.max(skip);
        // Text that grew after it was sent: its tail goes out as a new entry. The entry still growing at the end is
        // left to the next settle.
        if let Some((idx, sent)) = self.sent_text
            && idx >= first_abs
            && idx - first_abs + skip < entries.len()
        {
            let pos = idx - first_abs + skip;
            let entry = &entries[pos];
            if (all || pos + 1 < entries.len())
                && let Some(text) = text_of(entry)
                && let Some(tail) = text.get(sent..)
                && !tail.is_empty()
            {
                self.sent_text = Some((idx, text.len()));
                self.send(Job::Entry(same_kind(entry, tail.to_owned())));
            }
        }
        // Tools and the plan that were sent already and changed since.
        for entry in &entries[skip..start.min(entries.len())] {
            self.send_if_changed(entry);
        }
        for (pos, entry) in entries.iter().enumerate().take(end).skip(start.min(end)) {
            self.send_if_changed(entry);
            if !matches!(entry, Entry::Tool(_) | Entry::Plan(_)) {
                if let Some(text) = text_of(entry) {
                    self.sent_text = Some((first_abs + pos - skip, text.len()));
                }
                self.send(Job::Entry(entry.clone()));
            }
        }
        if start < end {
            self.next = first_abs + end - skip;
        }
        if let Some(spend) = transcript.spend()
            && self.spend.as_ref() != Some(spend)
        {
            self.spend = Some(spend.clone());
            self.send(Job::Spend(spend.clone()));
        }
    }

    /// Sends a tool or plan entry when it differs from what was last sent.
    fn send_if_changed(&mut self, entry: &Entry) {
        match entry {
            Entry::Tool(t) if self.tools.get(&t.id) != Some(t) => {
                self.tools.insert(t.id.clone(), t.clone());
                self.send(Job::Entry(entry.clone()));
            }
            Entry::Plan(p) if self.plan.as_ref() != Some(p) => {
                self.plan = Some(p.clone());
                self.send(Job::Entry(entry.clone()));
            }
            _ => {}
        }
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        if let Some(mut live) = self.live.take() {
            drop(live.tx);
            if let Some(t) = live.thread.take() {
                let _ = t.join();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::AgentEvent;
    use crate::agent::acp::{
        ContentBlock, ContentChunk, SessionUpdate, ToolCall, ToolCallStatus, ToolKind,
    };

    fn tool(status: ToolCallStatus) -> Entry {
        Entry::Tool(ToolEntry {
            id: "t1".into(),
            kind: ToolKind::Edit,
            title: "Edit".into(),
            status,
        })
    }

    /// A transcript built through its own API, with the tool in two states.
    fn grow(rec: &mut Recorder, t: &mut Transcript) {
        t.push_user("hi");
        rec.record(t);
        t.push_note("n1");
        rec.record(t);
        t.push_note("n2");
        rec.record(t);
    }

    #[test]
    fn recorded_transcript_loads_back_the_same() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path());
        let mut rec = Recorder::new(Ok(store.clone()), "r", "s");
        let mut t = Transcript::new();
        grow(&mut rec, &mut t);
        rec.flush();
        // The last entry is held back while it could still grow.
        assert_eq!(store.load("r", "s").unwrap().entries.len(), 2);
        rec.settle(&t);
        drop(rec);
        let got = store.load("r", "s").unwrap();
        assert_eq!(got.entries, t.entries());
    }

    #[test]
    fn text_that_grows_after_being_sent_is_stored_whole() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path());
        let mut rec = Recorder::new(Ok(store.clone()), "r", "s");
        let mut t = Transcript::new();
        t.apply(&AgentEvent::Update(Box::new(
            SessionUpdate::AgentMessageChunk(ContentChunk::new(ContentBlock::from("Hello"))),
        )));
        rec.settle(&t);
        t.apply(&AgentEvent::Update(Box::new(
            SessionUpdate::AgentMessageChunk(ContentChunk::new(ContentBlock::from(" world"))),
        )));
        rec.record(&t);
        rec.settle(&t);
        rec.flush();
        let all: String = store
            .load("r", "s")
            .unwrap()
            .entries
            .iter()
            .filter_map(|e| text_of(e))
            .collect();
        assert_eq!(all, "Hello world");
    }

    #[test]
    fn a_dead_writer_is_reported_by_take_error() {
        let dir = tempfile::tempdir().unwrap();
        let mut rec = Recorder::new(Ok(Store::at(dir.path())), "r", "s");
        // Stop the writer thread by replacing the sender with a closed one.
        let live = rec.live.as_mut().unwrap();
        let (tx, rx) = mpsc::channel::<Job>();
        drop(rx);
        live.tx = tx;
        let mut t = Transcript::new();
        t.push_user("hi");
        rec.settle(&t);
        let err = rec.take_error().expect("the dead writer is reported");
        assert!(err.to_string().contains("writer stopped"), "{err}");
    }

    #[test]
    fn tool_updated_twice_loads_as_one_with_the_last_state() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path());
        let mut rec = Recorder::new(Ok(store.clone()), "r", "s");
        let mut t = Transcript::new();
        for status in [ToolCallStatus::InProgress, ToolCallStatus::Completed] {
            let call = ToolCall::new("t1", "Edit")
                .kind(ToolKind::Edit)
                .status(status);
            t.apply(&AgentEvent::Update(Box::new(SessionUpdate::ToolCall(call))));
            rec.record(&t);
            t.push_note("between");
            rec.record(&t);
        }
        rec.settle(&t);
        drop(rec);
        let got = store.load("r", "s").unwrap();
        assert_eq!(got.entries, t.entries());
        assert_eq!(got.entries.len(), 3);
        assert_eq!(got.entries[0], tool(ToolCallStatus::Completed));
    }

    #[test]
    fn a_write_error_is_reported_once_and_record_keeps_working() {
        let dir = tempfile::tempdir().unwrap();
        let blocker = dir.path().join("file");
        std::fs::write(&blocker, "x").unwrap();
        let mut rec = Recorder::new(Ok(Store::at(&blocker)), "r", "s");
        let mut t = Transcript::new();
        grow(&mut rec, &mut t);
        rec.settle(&t);
        rec.flush();
        assert!(rec.take_error().is_some());
        t.push_note("more");
        rec.settle(&t);
        rec.flush();
        assert!(rec.take_error().is_none());
    }

    #[test]
    fn no_data_dir_keeps_the_reason_and_does_not_panic() {
        let mut rec = Recorder::new(Err(StoreError::NoDataDir), "r", "s");
        let mut t = Transcript::new();
        grow(&mut rec, &mut t);
        rec.settle(&t);
        rec.flush();
        assert!(matches!(rec.unavailable(), Some(StoreError::NoDataDir)));
        assert!(rec.take_error().is_none());
    }

    #[test]
    fn repo_id_is_stable_and_accepted_by_the_store() {
        let id = repo_id(Path::new("/home/x/repo"));
        assert_eq!(id, repo_id(Path::new("/home/x/repo")));
        assert_ne!(id, repo_id(Path::new("/home/x/other")));
        assert!(Store::at("/tmp").path(&id, "s").is_ok());
    }
}
