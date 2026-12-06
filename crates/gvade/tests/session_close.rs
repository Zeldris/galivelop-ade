//! Closing a workspace with a turn running asks first (T7 done-when 8 and 17): headless over the model.

#[path = "../../gvade-core/tests/common/mod.rs"]
mod common;

use std::path::Path;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use common::*;
use gvade::model::{CloseRequest, Model, Screen, Sent};
use gvade_core::agent::acp::SessionId;
use gvade_core::agent::permission::PermissionPolicy;
use gvade_core::agent::{Agent, AgentError, AgentEvent};
use gvade_core::git::GitCli;
use gvade_core::session::{LiveSession, SessionRecord, create_session};
use gvade_core::workspace::Workspace;

struct Fake {
    closes: Arc<Mutex<usize>>,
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
        Ok(())
    }
    fn cancel(&mut self) -> Result<(), AgentError> {
        Ok(())
    }
    fn close(&mut self) -> Result<(), AgentError> {
        *self.closes.lock().expect("lock") += 1;
        Ok(())
    }
}

struct World {
    model: Model,
    root: std::path::PathBuf,
    closes: Arc<Mutex<usize>>,
    _events: Vec<Sender<AgentEvent>>,
    _dir: tempfile::TempDir,
}

fn settle(model: &mut Model) {
    while model.has_jobs() {
        for job in model.take_jobs() {
            let outcome = std::thread::spawn(move || job.run()).join().expect("job");
            model.apply(outcome);
        }
    }
}

/// A workspace with sessions "s0".."s{n-1}"; those in `busy` have a turn running.
fn world(n: usize, busy: &[usize]) -> World {
    let dir = scratch();
    let root = repo(dir.path(), "project");
    let root = Workspace::open(&GitCli::default(), &root)
        .expect("opens")
        .root;
    let mut model = Model::load(Arc::new(GitCli::default()), None);
    model.open(&root).expect("opens");
    settle(&mut model);
    let closes = Arc::new(Mutex::new(0));
    let mut senders = Vec::new();
    for index in 0..n {
        let id = format!("s{index}");
        let created = create_session(&GitCli::default(), &root, &id).expect("created");
        let (sender, receiver) = mpsc::channel();
        let agent = Fake {
            closes: closes.clone(),
        };
        let live = LiveSession::new(&id, &root, &created.worktree, Box::new(agent), receiver);
        let record = SessionRecord {
            id: id.clone(),
            name: id.clone(),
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
        if busy.contains(&index) {
            assert_eq!(model.send_prompt(&id, "go"), Sent::Sent);
        }
        senders.push(sender);
    }
    model.pump_sessions();
    World {
        model,
        root,
        closes,
        _events: senders,
        _dir: dir,
    }
}

#[test]
fn with_no_turn_running_it_closes_at_once() {
    let mut w = world(1, &[]);
    assert_eq!(w.model.request_close(&w.root.clone()), CloseRequest::Closed);
    assert!(w.model.pending_close().is_none());
    assert_eq!(w.model.screen(), Screen::Welcome);
}

#[test]
fn with_a_turn_running_it_asks_and_closes_nothing() {
    let mut w = world(1, &[0]);
    let root = w.root.clone();
    assert_eq!(
        w.model.request_close(&root),
        CloseRequest::NeedsConfirm { running: 1 }
    );
    assert_eq!(w.model.pending_close().map(|(_, n)| n), Some(1));
    assert_eq!(w.model.screen(), Screen::Workspace);
    assert_eq!(*w.closes.lock().expect("lock"), 0);
}

#[test]
fn yes_ends_the_sessions_and_closes() {
    let mut w = world(1, &[0]);
    let root = w.root.clone();
    w.model.request_close(&root);
    w.model.confirm_close();
    assert_eq!(w.model.screen(), Screen::Welcome);
    assert_eq!(*w.closes.lock().expect("lock"), 1);
    assert!(
        w.model
            .session_view("s0")
            .expect("view")
            .record
            .ended
            .is_some()
    );
    assert!(w.model.pending_close().is_none());
}

#[test]
fn no_keeps_everything() {
    let mut w = world(1, &[0]);
    let root = w.root.clone();
    w.model.request_close(&root);
    w.model.cancel_close();
    assert!(w.model.pending_close().is_none());
    assert_eq!(w.model.screen(), Screen::Workspace);
    assert_eq!(*w.closes.lock().expect("lock"), 0);
    assert!(
        w.model
            .session_view("s0")
            .expect("view")
            .record
            .ended
            .is_none()
    );
}

#[test]
fn two_sessions_in_a_turn_count_both() {
    let mut w = world(3, &[0, 2]);
    let root = w.root.clone();
    assert_eq!(
        w.model.request_close(&root),
        CloseRequest::NeedsConfirm { running: 2 }
    );
    w.model.confirm_close();
    assert_eq!(*w.closes.lock().expect("lock"), 3);
}
