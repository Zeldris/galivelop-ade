//! Closing a workspace with a turn running asks first (T7 done-when 8 and 17): headless over the model.

#[path = "../../gvade-core/tests/common/mod.rs"]
mod common;

use std::path::Path;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use common::*;
use gvade::model::{CloseRequest, ExitRequest, Model, Screen, Sent};
use gvade_core::agent::acp::{
    PermissionOption, PermissionOptionKind, RequestPermissionOutcome, RequestPermissionRequest,
    SessionId, StopReason, ToolCallUpdate, ToolCallUpdateFields,
};
use gvade_core::agent::permission::{PermissionDesk, PermissionPolicy};
use gvade_core::agent::{Agent, AgentError, AgentEvent, Spend};
use gvade_core::git::GitCli;
use gvade_core::session::{LiveSession, SessionRecord, create_session};
use gvade_core::state::StateFile;
use gvade_core::workspace::Workspace;

type Answers = Receiver<RequestPermissionOutcome>;

struct Fake {
    closes: Arc<Mutex<usize>>,
    /// A request's answers, read by `close` to record whether it was already answered when the agent closed.
    probe: Arc<Mutex<Option<Answers>>>,
    at_close: Arc<Mutex<Vec<bool>>>,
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
        let answered = self
            .probe
            .lock()
            .expect("lock")
            .as_ref()
            .is_some_and(|answers| {
                matches!(answers.try_recv(), Ok(RequestPermissionOutcome::Cancelled))
            });
        self.at_close.lock().expect("lock").push(answered);
        Ok(())
    }
}

struct World {
    model: Model,
    root: std::path::PathBuf,
    closes: Arc<Mutex<usize>>,
    probe: Arc<Mutex<Option<Answers>>>,
    at_close: Arc<Mutex<Vec<bool>>>,
    events: Vec<Sender<AgentEvent>>,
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
    world_saved(n, busy, false)
}

/// As [`world`]; with `saved`, the model keeps its state in `<dir>/recent.json`.
fn world_saved(n: usize, busy: &[usize], saved: bool) -> World {
    let dir = scratch();
    let root = repo(dir.path(), "project");
    let root = Workspace::open(&GitCli::default(), &root)
        .expect("opens")
        .root;
    let file = saved.then(|| StateFile::at(dir.path().join("recent.json")));
    let mut model = Model::load(Arc::new(GitCli::default()), file);
    model.open(&root).expect("opens");
    settle(&mut model);
    let closes = Arc::new(Mutex::new(0));
    let probe = Arc::new(Mutex::new(None));
    let at_close = Arc::new(Mutex::new(Vec::new()));
    let mut senders = Vec::new();
    for index in 0..n {
        let id = format!("s{index}");
        let created = create_session(&GitCli::default(), &root, &id).expect("created");
        let (sender, receiver) = mpsc::channel();
        let agent = Fake {
            closes: closes.clone(),
            probe: probe.clone(),
            at_close: at_close.clone(),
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
        probe,
        at_close,
        events: senders,
        _dir: dir,
    }
}

#[test]
fn with_no_turn_running_it_closes_at_once() {
    let mut w = world(1, &[]);
    assert_eq!(w.model.request_close(&w.root.clone()), CloseRequest::Closed);
    assert!(w.model.pending_close().is_none());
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
}

/// The agent asks for permission on session `s0`, as the adapters do.
fn ask(w: &mut World) -> (PermissionDesk, Answers) {
    let desk = PermissionDesk::new(w.model.requests("s0").policy());
    let (sender, answers) = mpsc::channel();
    let request = RequestPermissionRequest::new(
        "s",
        ToolCallUpdate::new("t", ToolCallUpdateFields::new().title("Run ls".to_owned())),
        vec![PermissionOption::new(
            "allow",
            "Allow",
            PermissionOptionKind::AllowOnce,
        )],
    );
    desk.ask(&request, move |outcome| {
        let _ = sender.send(outcome);
    });
    w.model.pump_sessions();
    (desk, answers)
}

#[test]
fn a_held_request_with_no_turn_running_asks_and_yes_answers_it_cancelled() {
    let mut w = world(1, &[]);
    let root = w.root.clone();
    let (_desk, answers) = ask(&mut w);
    assert_eq!(
        w.model.request_close(&root),
        CloseRequest::NeedsConfirm { running: 1 }
    );
    assert!(answers.try_recv().is_err(), "nothing answered before yes");
    w.model.confirm_close();
    assert!(matches!(
        answers.try_recv(),
        Ok(RequestPermissionOutcome::Cancelled)
    ));
}

#[test]
fn the_held_request_is_cancelled_before_the_agent_closes() {
    let mut w = world(1, &[]);
    let root = w.root.clone();
    let (_desk, answers) = ask(&mut w);
    *w.probe.lock().expect("lock") = Some(answers);
    w.model.request_close(&root);
    w.model.confirm_close();
    assert_eq!(*w.at_close.lock().expect("lock"), [true]);
}

#[test]
fn when_the_turn_ends_with_the_dialog_open_the_workspace_closes_without_asking() {
    let mut w = world(1, &[0]);
    let root = w.root.clone();
    assert_eq!(
        w.model.request_close(&root),
        CloseRequest::NeedsConfirm { running: 1 }
    );
    w.events[0]
        .send(AgentEvent::TurnEnded {
            stop_reason: StopReason::EndTurn,
            spend: Spend::default(),
        })
        .expect("sent");
    w.model.pump_sessions();
    assert!(w.model.pending_close().is_none());
    assert_eq!(w.model.screen(), Screen::Welcome);
    assert_eq!(*w.closes.lock().expect("lock"), 1);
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

// App exit (chunk C4b3): the same ask, over every open workspace.

#[test]
fn exit_with_no_turn_running_ends_the_sessions_and_keeps_the_workspace_remembered() {
    let mut w = world_saved(2, &[], true);
    assert_eq!(w.model.request_exit(), ExitRequest::Exit);
    assert!(w.model.exit_ready());
    assert!(w.model.pending_exit().is_none());
    assert_eq!(*w.closes.lock().expect("lock"), 2);
    // Exiting is not closing: the next start opens the workspace again, with the sessions ended.
    let file = StateFile::at(w._dir.path().join("recent.json"));
    let next = Model::load(Arc::new(GitCli::default()), Some(file));
    assert!(next.workspaces().any(|one| one.root == w.root));
    assert!(
        next.session_view("s0")
            .expect("view")
            .record
            .ended
            .is_some()
    );
}

#[test]
fn exit_with_a_turn_running_asks_and_ends_nothing() {
    let mut w = world(3, &[0, 2]);
    assert_eq!(
        w.model.request_exit(),
        ExitRequest::NeedsConfirm { running: 2 }
    );
    assert_eq!(w.model.pending_exit(), Some(2));
    assert!(!w.model.exit_ready(), "nothing exits before yes");
    assert_eq!(*w.closes.lock().expect("lock"), 0);
}

#[test]
fn exit_yes_ends_every_session_and_exits() {
    let mut w = world(1, &[0]);
    w.model.request_exit();
    w.model.confirm_exit();
    assert!(w.model.exit_ready());
    assert!(w.model.pending_exit().is_none());
    assert_eq!(*w.closes.lock().expect("lock"), 1);
}

#[test]
fn exit_no_keeps_everything() {
    let mut w = world(1, &[0]);
    w.model.request_exit();
    w.model.cancel_exit();
    assert!(w.model.pending_exit().is_none());
    assert!(!w.model.exit_ready());
    assert_eq!(*w.closes.lock().expect("lock"), 0);
    assert_eq!(w.model.screen(), Screen::Workspace);
}

#[test]
fn exit_cancels_a_held_request_before_the_agent_closes() {
    let mut w = world(1, &[]);
    let (_desk, answers) = ask(&mut w);
    *w.probe.lock().expect("lock") = Some(answers);
    assert_eq!(
        w.model.request_exit(),
        ExitRequest::NeedsConfirm { running: 1 }
    );
    w.model.confirm_exit();
    assert_eq!(*w.at_close.lock().expect("lock"), [true]);
}

#[test]
fn when_the_turn_ends_with_the_exit_dialog_open_it_exits_without_asking() {
    let mut w = world(1, &[0]);
    w.model.request_exit();
    w.events[0]
        .send(AgentEvent::TurnEnded {
            stop_reason: StopReason::EndTurn,
            spend: Spend::default(),
        })
        .expect("sent");
    w.model.pump_sessions();
    assert!(w.model.pending_exit().is_none());
    assert!(w.model.exit_ready());
    assert_eq!(*w.closes.lock().expect("lock"), 1);
}

#[test]
fn exit_no_leaves_a_held_request_unanswered() {
    let mut w = world(1, &[]);
    let (_desk, answers) = ask(&mut w);
    w.model.request_exit();
    w.model.cancel_exit();
    assert!(answers.try_recv().is_err(), "no answers nothing");
    assert!(
        w.model
            .session_view("s0")
            .expect("view")
            .permission
            .is_some()
    );
}

#[test]
fn a_close_and_an_exit_pending_exit_when_the_turn_ends() {
    let mut w = world(1, &[0]);
    let root = w.root.clone();
    w.model.request_close(&root);
    w.model.request_exit();
    w.events[0]
        .send(AgentEvent::TurnEnded {
            stop_reason: StopReason::EndTurn,
            spend: Spend::default(),
        })
        .expect("sent");
    // One tick: with no session left live, the app pumps no more.
    w.model.pump_sessions();
    assert!(w.model.pending_close().is_none());
    assert!(w.model.pending_exit().is_none());
    assert!(
        w.model.exit_ready(),
        "the exit does not wait for another tick"
    );
}
