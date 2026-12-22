//! Done-when 8 of T7: closing a workspace or the app ends its sessions with `close()`, after the caller is told
//! which are in a turn; worktrees and branches stay.

mod common;

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use common::*;
use gvade_core::agent::acp::{
    RequestPermissionRequest, SessionId, StopReason, ToolCallUpdate, ToolCallUpdateFields,
};
use gvade_core::agent::permission::{PermissionDesk, PermissionPolicy, PermissionReply};
use gvade_core::agent::{Agent, AgentError, AgentEvent, Spend};
use gvade_core::git::GitCli;
use gvade_core::session::lock::{UnlockOutcome, lock_worktree, locked_worktrees};
use gvade_core::session::{LiveSession, OpenSessions, SessionRecord, SessionState, create_session};
use gvade_core::state::AppState;

fn now() -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(500)
}

/// An agent that only counts its closes and hands out the sender of its events.
struct Fake {
    closes: Arc<Mutex<u32>>,
    cancels: Arc<Mutex<u32>>,
    fail_close: bool,
    session: Option<&'static str>,
    desk: Option<PermissionDesk>,
    waiting: Option<Instant>,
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
        self.session.map(SessionId::new)
    }
    fn permission_desk(&self) -> Option<PermissionDesk> {
        self.desk.clone()
    }
    fn waiting_since(&self) -> Option<Instant> {
        self.waiting
    }
    fn prompt(&mut self, _: &str) -> Result<(), AgentError> {
        Ok(())
    }
    fn cancel(&mut self) -> Result<(), AgentError> {
        *self.cancels.lock().expect("count") += 1;
        Ok(())
    }
    fn close(&mut self) -> Result<(), AgentError> {
        *self.closes.lock().expect("count") += 1;
        if self.fail_close {
            Err(AgentError::NotStarted)
        } else {
            Ok(())
        }
    }
}

struct Setup {
    root: PathBuf,
    worktree: PathBuf,
    branch: String,
    events: Sender<AgentEvent>,
    closes: Arc<Mutex<u32>>,
    cancels: Arc<Mutex<u32>>,
}

#[derive(Default)]
struct Options {
    fail_close: bool,
    session: Option<&'static str>,
    desk: Option<PermissionDesk>,
    owner: bool,
    waiting: Option<Instant>,
}

fn open(
    root: &Path,
    name: &str,
    app: &mut AppState,
    sessions: &mut OpenSessions,
    fail_close: bool,
) -> Setup {
    let options = Options {
        fail_close,
        ..Options::default()
    };
    open_with(root, name, app, sessions, options)
}

fn open_with(
    root: &Path,
    name: &str,
    app: &mut AppState,
    sessions: &mut OpenSessions,
    options: Options,
) -> Setup {
    let created = create_session(&GitCli::default(), root, name).expect("created");
    let id = format!("id-{name}");
    app.add_session(SessionRecord {
        id: id.clone(),
        name: name.to_owned(),
        agent: "fake".to_owned(),
        workspace_root: root.to_owned(),
        worktree: created.worktree.clone(),
        branch: created.branch.clone(),
        base_commit: created.base_commit.clone(),
        base_branch: created.base_branch.clone(),
        created: UNIX_EPOCH,
        ended: None,
        state: None,
        agent_session_id: None,
    });
    lock_worktree(&GitCli::default(), root, &created.worktree, 77, &id).expect("locked");
    let (events, receiver) = mpsc::channel();
    let closes = Arc::new(Mutex::new(0));
    let cancels = Arc::new(Mutex::new(0));
    let agent = Fake {
        closes: closes.clone(),
        cancels: cancels.clone(),
        fail_close: options.fail_close,
        session: options.session,
        desk: options.desk,
        waiting: options.waiting,
    };
    let mut live = LiveSession::new(id, root, &created.worktree, Box::new(agent), receiver);
    if options.owner {
        live = live.with_lock_owner(GitCli::default(), 77);
    }
    sessions.add(live);
    Setup {
        root: root.to_owned(),
        worktree: created.worktree,
        branch: created.branch,
        events,
        closes,
        cancels,
    }
}

fn ask(setup: &Setup) {
    let call = ToolCallUpdate::new("c", ToolCallUpdateFields::new());
    let request = RequestPermissionRequest::new("s", call, Vec::new());
    setup
        .events
        .send(AgentEvent::Permission(Box::new(request)))
        .expect("sent");
}

fn turn_ended(setup: &Setup) {
    setup
        .events
        .send(AgentEvent::TurnEnded {
            stop_reason: StopReason::EndTurn,
            spend: Spend::default(),
        })
        .expect("sent");
}

fn locked(setup: &Setup) -> bool {
    locked_worktrees(&GitCli::default(), &setup.root)
        .expect("listed")
        .iter()
        .any(|lock| lock.worktree.canonicalize().ok() == setup.worktree.canonicalize().ok())
}

fn closes(setup: &Setup) -> u32 {
    *setup.closes.lock().expect("count")
}

fn branches(root: &Path) -> String {
    git(root, &["branch", "--list"])
}

#[test]
fn closing_in_a_turn_is_told_first_and_then_ends_unlocks_and_keeps_the_rest() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let (mut app, mut sessions) = (AppState::default(), OpenSessions::new());
    let one = open(&root, "s1", &mut app, &mut sessions, false);
    sessions
        .get_mut("id-s1")
        .expect("it")
        .prompt("go", &mut app, now())
        .expect("prompted");
    sessions.pump(&mut app, now());
    assert_eq!(sessions.would_interrupt(Some(&root)), ["id-s1"]);
    assert_eq!(closes(&one), 0, "asking closes nothing");
    assert!(locked(&one));

    let reports = sessions.close_workspace(&root, &GitCli::default(), 77, &mut app, now());
    assert_eq!(reports.len(), 1);
    assert!(reports[0].did_close && reports[0].agent_error.is_none());
    assert_eq!(reports[0].unlock, Some(Ok(UnlockOutcome::Unlocked)));
    assert_eq!(closes(&one), 1);
    assert!(!locked(&one));
    let record = app.session("id-s1").expect("record");
    assert_eq!(record.state, Some(SessionState::Ended));
    assert_eq!(record.ended, Some(now()));
    assert!(one.worktree.is_dir(), "the worktree stays");
    assert!(branches(&root).contains(&one.branch), "the branch stays");
    assert!(sessions.would_interrupt(None).is_empty());
}

#[test]
fn a_session_with_no_turn_running_is_not_asked_about() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let (mut app, mut sessions) = (AppState::default(), OpenSessions::new());
    let one = open(&root, "s1", &mut app, &mut sessions, false);
    sessions.pump(&mut app, now());
    assert!(sessions.would_interrupt(None).is_empty(), "unknown");
    ask(&one);
    sessions.pump(&mut app, now());
    assert_eq!(sessions.would_interrupt(None), ["id-s1"], "needs input");
    turn_ended(&one);
    sessions.pump(&mut app, now());
    assert!(sessions.would_interrupt(None).is_empty(), "idle");
    assert_eq!(
        app.session("id-s1").expect("record").state,
        Some(SessionState::Idle)
    );
}

#[test]
fn closing_a_workspace_leaves_the_others_and_closing_the_app_ends_all() {
    let scratch = scratch();
    let (a, b) = (repo(scratch.path(), "a"), repo(scratch.path(), "b"));
    let (mut app, mut sessions) = (AppState::default(), OpenSessions::new());
    let one = open(&a, "s1", &mut app, &mut sessions, false);
    let two = open(&b, "t1", &mut app, &mut sessions, false);
    let three = open(&a, "s2", &mut app, &mut sessions, false);
    assert_eq!(app.sessions().len(), 3);

    let reports = sessions.close_workspace(&a, &GitCli::default(), 77, &mut app, now());
    assert_eq!(reports.len(), 2);
    assert_eq!([closes(&one), closes(&two), closes(&three)], [1, 0, 1]);
    assert!(locked(&two), "the other workspace is untouched");

    let reports = sessions.close_all(&GitCli::default(), 77, &mut app, now());
    assert_eq!(reports.iter().filter(|report| report.did_close).count(), 1);
    assert_eq!([closes(&one), closes(&two), closes(&three)], [1; 3]);
    assert!(app.sessions().iter().all(|s| s.ended.is_some()));
}

#[test]
fn closing_twice_does_nothing_the_second_time() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let (mut app, mut sessions) = (AppState::default(), OpenSessions::new());
    let one = open(&root, "s1", &mut app, &mut sessions, false);
    sessions.close_all(&GitCli::default(), 77, &mut app, now());
    let later = now() + Duration::from_secs(60);
    let reports = sessions.close_all(&GitCli::default(), 77, &mut app, later);
    assert!(!reports[0].did_close);
    assert_eq!(closes(&one), 1);
    assert_eq!(app.session("id-s1").expect("record").ended, Some(now()));
}

#[test]
fn a_failed_close_is_reported_and_the_session_is_ended_anyway() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let (mut app, mut sessions) = (AppState::default(), OpenSessions::new());
    let one = open(&root, "s1", &mut app, &mut sessions, true);
    let reports = sessions.close_all(&GitCli::default(), 77, &mut app, now());
    assert!(reports[0].agent_error.is_some());
    assert!(!locked(&one));
    assert_eq!(
        app.session("id-s1").expect("record").state,
        Some(SessionState::Ended)
    );
}

#[test]
fn a_session_that_failed_keeps_failed_when_closed() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let (mut app, mut sessions) = (AppState::default(), OpenSessions::new());
    let one = open(&root, "s1", &mut app, &mut sessions, false);
    one.events
        .send(AgentEvent::Error(AgentError::Protocol("line 2".into())))
        .expect("sent");
    sessions.close_all(&GitCli::default(), 77, &mut app, now());
    let record = app.session("id-s1").expect("record");
    assert_eq!(record.state, Some(SessionState::Failed));
    assert!(record.ended.is_some());
}

#[test]
fn another_lock_on_the_worktree_is_left_alone() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let (mut app, mut sessions) = (AppState::default(), OpenSessions::new());
    let one = open(&root, "s1", &mut app, &mut sessions, false);
    // A different pid than the one the session was locked with.
    sessions.close_all(&GitCli::default(), 78, &mut app, now());
    assert!(locked(&one));
}

fn ended_event() -> AgentEvent {
    AgentEvent::Ended(gvade_core::agent::process::ProcessEnd {
        status: None,
        killed: false,
        stderr_tail: String::new(),
        write_failed: None,
    })
}

#[test]
fn a_process_that_ends_by_itself_releases_the_lock() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let (mut app, mut sessions) = (AppState::default(), OpenSessions::new());
    let options = Options {
        owner: true,
        ..Options::default()
    };
    let one = open_with(&root, "s1", &mut app, &mut sessions, options);
    one.events.send(ended_event()).expect("sent");
    sessions.pump(&mut app, now());
    assert!(!locked(&one));
    assert!(app.session("id-s1").expect("record").ended.is_some());
    // Closing afterwards reports the same unlock and does not fail.
    let reports = sessions.close_all(&GitCli::default(), 77, &mut app, now());
    assert_eq!(reports[0].unlock, Some(Ok(UnlockOutcome::Unlocked)));
}

#[test]
fn events_of_the_last_turn_do_not_end_the_next_one() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let (mut app, mut sessions) = (AppState::default(), OpenSessions::new());
    let one = open(&root, "s1", &mut app, &mut sessions, false);
    sessions
        .get_mut("id-s1")
        .expect("it")
        .prompt("one", &mut app, now())
        .expect("prompted");
    turn_ended(&one);
    sessions
        .get_mut("id-s1")
        .expect("it")
        .prompt("two", &mut app, now())
        .expect("prompted");
    sessions.pump(&mut app, now());
    assert_eq!(sessions.would_interrupt(None), ["id-s1"]);
    assert_eq!(
        app.session("id-s1").expect("record").state,
        Some(SessionState::Working)
    );
}

fn keep_replies() -> (Arc<dyn PermissionPolicy>, Receiver<PermissionReply>) {
    let (sender, receiver) = mpsc::channel();
    let sender = Mutex::new(sender);
    let policy = move |_: &RequestPermissionRequest, reply: PermissionReply| {
        let _ = sender.lock().expect("sender").send(reply);
    };
    (Arc::new(policy), receiver)
}

fn request() -> RequestPermissionRequest {
    let call = ToolCallUpdate::new("c", ToolCallUpdateFields::new());
    RequestPermissionRequest::new("s", call, Vec::new())
}

#[test]
fn a_request_withdrawn_or_answered_with_no_event_stops_needing_input() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let (mut app, mut sessions) = (AppState::default(), OpenSessions::new());
    let (policy, replies) = keep_replies();
    let desk = PermissionDesk::new(policy);
    let options = Options {
        desk: Some(desk.clone()),
        ..Options::default()
    };
    let one = open_with(&root, "s1", &mut app, &mut sessions, options);
    let state = |app: &AppState| app.session("id-s1").expect("record").state;
    sessions
        .get_mut("id-s1")
        .expect("it")
        .prompt("go", &mut app, now())
        .expect("prompted");
    // Two requests: the event first, then the desk, as the adapters do.
    ask(&one);
    let first = desk.ask(&request(), |_| {});
    ask(&one);
    let _second = desk.ask(&request(), |_| {});
    sessions.pump(&mut app, now());
    assert_eq!(state(&app), Some(SessionState::NeedsInput));
    // The first is withdrawn with no event; the second still waits, and a late answer of the first changes nothing.
    assert!(desk.withdraw(first));
    sessions
        .get_mut("id-s1")
        .expect("it")
        .permission_answered(&mut app, now());
    sessions.pump(&mut app, now());
    assert_eq!(
        state(&app),
        Some(SessionState::NeedsInput),
        "one still waits"
    );
    // The second is answered by whoever holds its reply: no event either.
    let _ = replies.try_recv().expect("first reply");
    assert!(replies.try_recv().expect("second reply").select("allow"));
    sessions.pump(&mut app, now());
    assert_eq!(state(&app), Some(SessionState::Working));
}

#[test]
fn cancel_reaches_the_agent_and_clears_needs_input() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let (mut app, mut sessions) = (AppState::default(), OpenSessions::new());
    let one = open(&root, "s1", &mut app, &mut sessions, false);
    let live = sessions.get_mut("id-s1").expect("it");
    live.prompt("go", &mut app, now()).expect("prompted");
    ask(&one);
    live.pump(&mut app, now());
    assert_eq!(live.state(), Some(SessionState::NeedsInput));
    live.cancel(&mut app, now()).expect("cancelled");
    assert_eq!(*one.cancels.lock().expect("count"), 1);
    assert_eq!(live.state(), Some(SessionState::Working));
}

#[test]
fn the_agents_session_id_is_recorded_once_told() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let (mut app, mut sessions) = (AppState::default(), OpenSessions::new());
    let options = Options {
        session: Some("agent-7"),
        ..Options::default()
    };
    open_with(&root, "s1", &mut app, &mut sessions, options);
    sessions.pump(&mut app, now());
    assert_eq!(
        app.session("id-s1")
            .expect("record")
            .agent_session_id
            .as_deref(),
        Some("agent-7")
    );
}

#[test]
fn a_lock_held_by_another_is_reported_not_hidden() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let (mut app, mut sessions) = (AppState::default(), OpenSessions::new());
    open(&root, "s1", &mut app, &mut sessions, false);
    let reports = sessions.close_all(&GitCli::default(), 78, &mut app, now());
    assert!(matches!(
        reports[0].unlock,
        Some(Ok(UnlockOutcome::HeldByOther { .. }))
    ));
}

fn failed_write_event() -> AgentEvent {
    AgentEvent::Ended(gvade_core::agent::process::ProcessEnd {
        status: None,
        killed: false,
        stderr_tail: String::new(),
        write_failed: Some("broken pipe".to_owned()),
    })
}

#[test]
fn a_write_failure_is_given_once() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let (mut app, mut sessions) = (AppState::default(), OpenSessions::new());
    let one = open(&root, "s1", &mut app, &mut sessions, false);
    let session = sessions.get_mut("id-s1").expect("open");
    assert_eq!(session.take_write_failure(), None);
    one.events.send(failed_write_event()).expect("sent");
    session.pump(&mut app, now());
    assert_eq!(session.take_write_failure().as_deref(), Some("broken pipe"));
    assert_eq!(session.take_write_failure(), None);
}

#[test]
fn a_closed_session_gives_no_write_failure() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let (mut app, mut sessions) = (AppState::default(), OpenSessions::new());
    // One end is read by the close itself, the other only after it.
    let before = open(&root, "s1", &mut app, &mut sessions, false);
    let after = open(&root, "s2", &mut app, &mut sessions, false);
    before.events.send(failed_write_event()).expect("sent");
    sessions.close_all(&GitCli::default(), 77, &mut app, now());
    after.events.send(failed_write_event()).expect("sent");
    sessions.pump(&mut app, now());
    for id in ["id-s1", "id-s2"] {
        let session = sessions.get_mut(id).expect("kept");
        assert_eq!(session.take_write_failure(), None, "{id}");
    }
}

#[test]
fn waiting_since_is_the_agents_until_the_session_is_closed() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let (mut app, mut sessions) = (AppState::default(), OpenSessions::new());
    let since = Instant::now();
    let options = Options {
        waiting: Some(since),
        ..Options::default()
    };
    open_with(&root, "s1", &mut app, &mut sessions, options);
    let session = sessions.get_mut("id-s1").expect("open");
    assert_eq!(session.waiting_since(), Some(since));
    session.close(&GitCli::default(), 77, &mut app, now());
    assert_eq!(session.waiting_since(), None);
}
