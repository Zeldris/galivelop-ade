//! The notices of a prompt stuck on its way to an agent and of a failed write (T44, Q-342): headless over the model,
//! with a fake agent whose wait is set by the test.

#[path = "../../gvade-core/tests/common/mod.rs"]
mod common;

use std::path::Path;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use common::*;
use gvade::model::{Model, Sent};
use gvade::strings;
use gvade_core::agent::acp::SessionId;
use gvade_core::agent::permission::PermissionPolicy;
use gvade_core::agent::process::ProcessEnd;
use gvade_core::agent::{Agent, AgentError, AgentEvent};
use gvade_core::git::GitCli;
use gvade_core::session::transcript::Entry;
use gvade_core::session::{LiveSession, SessionRecord, create_session};
use gvade_core::workspace::Workspace;

type Waiting = Arc<Mutex<Option<Instant>>>;

/// What `prompt` fails with, once the process is gone.
type Gone = Arc<Mutex<Option<ProcessEnd>>>;

struct Fake {
    waiting: Waiting,
    gone: Gone,
}

impl Agent for Fake {
    fn start_session(
        &mut self,
        _: &Path,
        _: Arc<dyn PermissionPolicy>,
    ) -> Result<Receiver<AgentEvent>, AgentError> {
        Err(AgentError::AlreadyStarted)
    }
    fn session_id(&self) -> Option<SessionId> {
        None
    }
    fn prompt(&mut self, _: &str) -> Result<(), AgentError> {
        match &*self.gone.lock().expect("lock") {
            Some(end) => Err(AgentError::Ended(end.clone())),
            None => Ok(()),
        }
    }
    fn cancel(&mut self) -> Result<(), AgentError> {
        Ok(())
    }
    fn close(&mut self) -> Result<(), AgentError> {
        Ok(())
    }
    fn waiting_since(&self) -> Option<Instant> {
        *self.waiting.lock().expect("lock")
    }
}

/// One session: its events and what it has waiting.
struct One {
    events: Sender<AgentEvent>,
    waiting: Waiting,
    gone: Gone,
}

impl One {
    /// A line that has waited `seconds` already; a new call is a new line.
    fn waits(&self, seconds: u64) {
        let since = Instant::now().checked_sub(Duration::from_secs(seconds));
        *self.waiting.lock().expect("lock") = Some(since.expect("the clock is old enough"));
    }

    fn read_all(&self) {
        *self.waiting.lock().expect("lock") = None;
    }
}

fn settle(model: &mut Model) {
    while model.has_jobs() {
        for job in model.take_jobs() {
            let outcome = std::thread::spawn(move || job.run()).join().expect("job");
            model.apply(outcome);
        }
    }
}

fn with_sessions(names: &[&str]) -> (Model, Vec<One>, std::path::PathBuf, tempfile::TempDir) {
    let dir = scratch();
    let root = repo(dir.path(), "project");
    let root = Workspace::open(&GitCli::default(), &root)
        .expect("opens")
        .root;
    let mut model = Model::load(Arc::new(GitCli::default()), None);
    model.open(&root).expect("opens");
    settle(&mut model);
    let mut all = Vec::new();
    for name in names {
        let created = create_session(&GitCli::default(), &root, name).expect("created");
        let (events, receiver) = mpsc::channel();
        let waiting = Waiting::default();
        let gone = Gone::default();
        let agent = Fake {
            waiting: waiting.clone(),
            gone: gone.clone(),
        };
        let live = LiveSession::new(*name, &root, &created.worktree, Box::new(agent), receiver);
        let record = SessionRecord {
            id: (*name).to_owned(),
            name: (*name).to_owned(),
            agent: "fake".to_owned(),
            workspace_root: root.clone(),
            worktree: created.worktree,
            branch: created.branch,
            base_commit: created.base_commit,
            base_branch: created.base_branch,
            created: SystemTime::now(),
            ended: None,
            state: None,
            agent_session_id: None,
        };
        model.add_live_session(record, live);
        all.push(One {
            events,
            waiting,
            gone,
        });
    }
    model.pump_sessions();
    // The model has no config folder here and says so.
    while !model.notices().is_empty() {
        model.dismiss_notice(0);
    }
    (model, all, root, dir)
}

fn ends(why: Option<&str>) -> AgentEvent {
    AgentEvent::Ended(ProcessEnd {
        status: None,
        killed: false,
        stderr_tail: String::new(),
        write_failed: why.map(str::to_owned),
    })
}

fn stuck(name: &str) -> String {
    strings::agent_not_reading(name)
}

#[test]
fn one_notice_after_ten_seconds_and_it_goes_when_the_agent_reads() {
    let (mut model, all, _root, _dir) = with_sessions(&["one"]);
    all[0].waits(8);
    assert!(!model.pump_sessions());
    assert!(model.notices().is_empty(), "{:?}", model.notices());
    all[0].waits(11);
    // Another line: the wait of this one counts from when the read was seen.
    assert!(!model.pump_sessions());
    all[0].read_all();
    model.pump_sessions();
    all[0].waits(11);
    assert!(model.pump_sessions(), "a notice is something to redraw");
    assert!(!model.pump_sessions(), "told once");
    assert!(!model.pump_sessions());
    assert_eq!(model.notices(), [stuck("one")]);
    all[0].read_all();
    assert!(model.pump_sessions(), "gone is something to redraw");
    assert!(model.notices().is_empty(), "{:?}", model.notices());
    assert!(!model.pump_sessions());
}

#[test]
fn a_line_that_advances_takes_the_notice_away() {
    let (mut model, all, _root, _dir) = with_sessions(&["one"]);
    all[0].waits(30);
    model.pump_sessions();
    assert_eq!(model.notices(), [stuck("one")]);
    all[0].waits(20);
    assert!(model.pump_sessions());
    assert!(model.notices().is_empty(), "{:?}", model.notices());
}

#[test]
fn a_dismissed_notice_stays_away_until_a_new_stall() {
    let (mut model, all, _root, _dir) = with_sessions(&["one"]);
    all[0].waits(11);
    model.pump_sessions();
    model.dismiss_notice(0);
    assert!(!model.pump_sessions());
    assert!(model.notices().is_empty(), "{:?}", model.notices());
    all[0].read_all();
    model.pump_sessions();
    all[0].waits(11);
    assert!(model.pump_sessions());
    assert_eq!(model.notices(), [stuck("one")]);
}

#[test]
fn each_session_has_its_own_notice_even_among_equal_texts() {
    let (mut model, all, _root, _dir) = with_sessions(&["one", "two"]);
    // A notice that reads like the session's, ahead of it.
    model.notify(stuck("one"));
    model.notify("other".to_owned());
    all[0].waits(11);
    all[1].waits(11);
    model.pump_sessions();
    assert_eq!(
        model.notices(),
        [stuck("one"), "other".to_owned(), stuck("one"), stuck("two")]
    );
    model.dismiss_notice(1);
    all[0].read_all();
    model.pump_sessions();
    assert_eq!(model.notices(), [stuck("one"), stuck("two")]);
    // The one that is left is not the session's any more: a stall of it does not take this one.
    all[0].waits(11);
    model.pump_sessions();
    all[1].read_all();
    model.pump_sessions();
    assert_eq!(model.notices(), [stuck("one"), stuck("one")]);
}

#[test]
fn a_failed_write_is_told_once_and_the_text_stays_in_the_transcript() {
    let (mut model, all, _root, _dir) = with_sessions(&["one"]);
    assert_eq!(model.send_prompt("one", "fix it"), Sent::Sent);
    all[0].waits(11);
    model.pump_sessions();
    all[0].events.send(ends(Some("broken pipe"))).expect("sent");
    assert!(model.pump_sessions());
    model.pump_sessions();
    assert_eq!(
        model.notices(),
        [strings::write_failed("one", "broken pipe")]
    );
    let view = model.session_view("one").expect("view");
    assert!(
        view.transcript
            .entries()
            .iter()
            .any(|one| matches!(one, Entry::User(words) if words == "fix it"))
    );
}

#[test]
fn a_prompt_after_the_end_tells_the_failed_write_only_in_its_own_error() {
    let (mut model, all, _root, _dir) = with_sessions(&["one"]);
    let end = ProcessEnd {
        status: None,
        killed: false,
        stderr_tail: String::new(),
        write_failed: Some("broken pipe".to_owned()),
    };
    *all[0].gone.lock().expect("lock") = Some(end.clone());
    all[0]
        .events
        .send(AgentEvent::Ended(end.clone()))
        .expect("sent");
    assert_eq!(model.send_prompt("one", "again"), Sent::Failed);
    assert_eq!(
        model.notices(),
        [strings::prompt_not_sent(&AgentError::Ended(end))]
    );
}

#[test]
fn a_failed_write_first_read_by_stop_is_told() {
    let (mut model, all, _root, _dir) = with_sessions(&["one"]);
    all[0].events.send(ends(Some("broken pipe"))).expect("sent");
    assert!(!model.cancel_turn("one"));
    assert_eq!(
        model.notices(),
        [strings::write_failed("one", "broken pipe")]
    );
}

#[test]
fn the_notice_goes_when_the_session_ends() {
    let (mut model, all, _root, _dir) = with_sessions(&["one"]);
    all[0].waits(11);
    model.pump_sessions();
    assert_eq!(model.notices(), [stuck("one")]);
    all[0].events.send(ends(None)).expect("sent");
    model.pump_sessions();
    assert!(model.notices().is_empty(), "{:?}", model.notices());
}

#[test]
fn the_notice_goes_when_the_workspace_closes() {
    let (mut model, all, root, _dir) = with_sessions(&["one"]);
    all[0].waits(11);
    model.pump_sessions();
    assert_eq!(model.notices(), [stuck("one")]);
    model.close(&root);
    assert!(model.notices().is_empty(), "{:?}", model.notices());
}
