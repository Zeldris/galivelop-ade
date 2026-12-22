//! The permission box's model (T7 done-when 16): a request is held until answered, option n answers with its id,
//! anything unanswered fails closed as `cancelled`. A second request while one is pending is queued, shown after it.
//! While a request is pending the input box is not writable, so the digits are the request's (`permission_key`);
//! with none pending `input_key` leaves a digit to the editor.

#[path = "../../gvade-core/tests/common/mod.rs"]
mod common;

use std::path::Path;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use common::*;
use freya::prelude::{Key, Modifiers, NamedKey};
use gvade::model::Model;
use gvade::views::keyboard::{InputKey, input_key, permission_key};
use gvade_core::agent::acp::{
    PermissionOption, PermissionOptionKind, RequestPermissionOutcome, RequestPermissionRequest,
    SessionId, ToolCallUpdate, ToolCallUpdateFields,
};
use gvade_core::agent::permission::{PermissionDesk, PermissionPolicy};
use gvade_core::agent::process::ProcessEnd;
use gvade_core::agent::{Agent, AgentError, AgentEvent};
use gvade_core::git::GitCli;
use gvade_core::session::{LiveSession, SessionRecord, create_session};
use gvade_core::workspace::Workspace;

#[derive(Default)]
struct Heard {
    prompts: Vec<String>,
    cancels: usize,
}

struct Fake {
    heard: Arc<Mutex<Heard>>,
    events: Option<Receiver<AgentEvent>>,
}

impl Agent for Fake {
    fn start_session(
        &mut self,
        _: &Path,
        _: Arc<dyn PermissionPolicy>,
    ) -> Result<Receiver<AgentEvent>, AgentError> {
        self.events.take().ok_or(AgentError::AlreadyStarted)
    }
    fn session_id(&self) -> Option<SessionId> {
        None
    }
    fn prompt(&mut self, text: &str) -> Result<(), AgentError> {
        self.heard
            .lock()
            .expect("lock")
            .prompts
            .push(text.to_owned());
        Ok(())
    }
    fn cancel(&mut self) -> Result<(), AgentError> {
        self.heard.lock().expect("lock").cancels += 1;
        Ok(())
    }
    fn close(&mut self) -> Result<(), AgentError> {
        Ok(())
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

fn with_session() -> (
    Model,
    Sender<AgentEvent>,
    Arc<Mutex<Heard>>,
    tempfile::TempDir,
) {
    let dir = scratch();
    let root = repo(dir.path(), "project");
    let root = Workspace::open(&GitCli::default(), &root)
        .expect("opens")
        .root;
    let mut model = Model::load(Arc::new(GitCli::default()), None);
    model.open(&root).expect("opens");
    settle(&mut model);
    let created = create_session(&GitCli::default(), &root, "work").expect("created");
    let (sender, receiver) = mpsc::channel();
    let heard = Arc::new(Mutex::new(Heard::default()));
    let agent = Fake {
        heard: heard.clone(),
        events: None,
    };
    let live = LiveSession::new("one", &root, &created.worktree, Box::new(agent), receiver);
    let record = SessionRecord {
        id: "one".to_owned(),
        name: "work".to_owned(),
        agent: "fake".to_owned(),
        workspace_root: root,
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
    (model, sender, heard, dir)
}

type Answers = Receiver<RequestPermissionOutcome>;

/// The agent asks: the request goes through a desk, as the adapters do, to the policy the model holds.
fn ask(model: &mut Model, desk: &PermissionDesk, title: &str) -> Answers {
    let (sender, answers) = mpsc::channel();
    let request = RequestPermissionRequest::new(
        "s",
        ToolCallUpdate::new("t", ToolCallUpdateFields::new().title(title.to_owned())),
        vec![
            PermissionOption::new("allow", "Allow", PermissionOptionKind::AllowOnce),
            PermissionOption::new("deny", "Deny", PermissionOptionKind::RejectOnce),
        ],
    );
    desk.ask(&request, move |outcome| {
        let _ = sender.send(outcome);
    });
    let _ = model;
    answers
}

/// What the person does: answers the request they see, by the version it shows.
fn answer(model: &mut Model, index: usize) -> bool {
    let version = model
        .session_view("one")
        .and_then(|view| view.permission)
        .map_or(0, |shown| shown.version);
    model.answer_permission("one", version, index)
}

fn desk_of(model: &mut Model) -> PermissionDesk {
    PermissionDesk::new(model.requests("one").policy())
}

fn selected(outcome: &RequestPermissionOutcome) -> Option<String> {
    match outcome {
        RequestPermissionOutcome::Selected(chosen) => Some(chosen.option_id.to_string()),
        _ => None,
    }
}

#[test]
fn a_pending_request_shows_in_the_view_and_waits_unanswered() {
    let (mut model, _events, _heard, _dir) = with_session();
    let desk = desk_of(&mut model);
    assert!(
        model
            .session_view("one")
            .expect("view")
            .permission
            .is_none()
    );
    let answers = ask(&mut model, &desk, "Run ls");
    model.pump_sessions();
    let shown = model
        .session_view("one")
        .expect("view")
        .permission
        .expect("pending");
    assert_eq!(shown.title, "Run ls");
    assert_eq!(
        shown.options,
        [
            ("allow".to_owned(), "Allow".to_owned()),
            ("deny".to_owned(), "Deny".to_owned())
        ]
    );
    assert!(answers.try_recv().is_err(), "the pump answers nothing");
}

#[test]
fn choosing_option_n_answers_with_that_option_id() {
    let (mut model, _events, _heard, _dir) = with_session();
    let desk = desk_of(&mut model);
    let answers = ask(&mut model, &desk, "Run ls");
    assert!(answer(&mut model, 1));
    assert_eq!(
        selected(&answers.try_recv().expect("answered")).as_deref(),
        Some("deny")
    );
    assert!(
        model
            .session_view("one")
            .expect("view")
            .permission
            .is_none()
    );
}

#[test]
fn an_option_out_of_range_answers_nothing() {
    let (mut model, _events, _heard, _dir) = with_session();
    let desk = desk_of(&mut model);
    let answers = ask(&mut model, &desk, "Run ls");
    assert!(!answer(&mut model, 2));
    assert!(answers.try_recv().is_err());
    assert!(
        model
            .session_view("one")
            .expect("view")
            .permission
            .is_some()
    );
    // Nothing pending: nothing to answer either.
    assert!(answer(&mut model, 0));
    assert!(!answer(&mut model, 0));
}

#[test]
fn closing_or_changing_the_pane_keeps_the_request_held() {
    let (mut model, _events, _heard, _dir) = with_session();
    let desk = desk_of(&mut model);
    let answers = ask(&mut model, &desk, "Run ls");
    model.open_session("one");
    model.close_session_pane();
    assert!(answers.try_recv().is_err(), "Esc answers nothing");
    assert!(
        model
            .session_view("one")
            .expect("view")
            .permission
            .is_some()
    );
    assert!(answer(&mut model, 0));
    assert_eq!(
        selected(&answers.try_recv().expect("answered")).as_deref(),
        Some("allow")
    );
}

#[test]
fn stop_answers_cancelled_and_leaves_no_dead_request() {
    let (mut model, _events, heard, _dir) = with_session();
    assert_eq!(model.send_prompt("one", "go"), gvade::model::Sent::Sent);
    let desk = desk_of(&mut model);
    let answers = ask(&mut model, &desk, "Run ls");
    assert!(model.cancel_turn("one"));
    assert_eq!(heard.lock().expect("lock").cancels, 1);
    assert_eq!(
        answers.try_recv().expect("answered"),
        RequestPermissionOutcome::Cancelled
    );
    assert!(
        model
            .session_view("one")
            .expect("view")
            .permission
            .is_none(),
        "the box goes with the turn"
    );
}

#[test]
fn an_answer_for_a_request_no_longer_in_front_answers_nothing() {
    let (mut model, _events, _heard, _dir) = with_session();
    let desk = desk_of(&mut model);
    let first = ask(&mut model, &desk, "First");
    let seen = model
        .session_view("one")
        .and_then(|view| view.permission)
        .expect("pending")
        .version;
    assert!(model.answer_permission("one", seen, 1));
    let second = ask(&mut model, &desk, "Second");
    // A repeat or a late click, made for the first box, must not answer the second.
    assert!(!model.answer_permission("one", seen, 0));
    assert!(second.try_recv().is_err());
    assert!(first.try_recv().is_ok());
}

#[test]
fn an_answer_the_agent_no_longer_waits_for_is_reported() {
    let (mut model, _events, _heard, _dir) = with_session();
    let desk = desk_of(&mut model);
    let answers = ask(&mut model, &desk, "Run ls");
    drop(answers);
    drop(desk);
    // The desk is gone: the reply is dead, select says so.
    let before = model.notices().len();
    assert!(!answer(&mut model, 0));
    assert!(model.notices().len() > before);
}

#[test]
fn the_queue_of_an_ended_session_is_forgotten() {
    let (mut model, events, _heard, _dir) = with_session();
    let desk = desk_of(&mut model);
    let _answers = ask(&mut model, &desk, "Run ls");
    events
        .send(AgentEvent::Ended(ProcessEnd {
            status: None,
            killed: true,
            stderr_tail: String::new(),
            write_failed: None,
        }))
        .expect("sent");
    model.pump_sessions();
    model.pump_sessions();
    model.pump_sessions();
    assert!(model.held_queues() == 0);
}

#[test]
fn a_dead_agent_fails_closed_as_cancelled() {
    let (mut model, events, _heard, _dir) = with_session();
    let desk = desk_of(&mut model);
    let answers = ask(&mut model, &desk, "Run ls");
    events
        .send(AgentEvent::Ended(ProcessEnd {
            status: None,
            killed: true,
            stderr_tail: String::new(),
            write_failed: None,
        }))
        .expect("sent");
    model.pump_sessions();
    model.pump_sessions();
    assert_eq!(
        answers.try_recv().expect("answered"),
        RequestPermissionOutcome::Cancelled
    );
    assert!(
        model
            .session_view("one")
            .expect("view")
            .permission
            .is_none()
    );
}

#[test]
fn dropping_the_model_fails_closed_as_cancelled() {
    let (mut model, _events, _heard, _dir) = with_session();
    let desk = desk_of(&mut model);
    let answers = ask(&mut model, &desk, "Run ls");
    drop(model);
    assert_eq!(
        answers.try_recv().expect("answered"),
        RequestPermissionOutcome::Cancelled
    );
}

#[test]
fn a_second_request_is_queued_and_shown_after_the_first() {
    let (mut model, _events, _heard, _dir) = with_session();
    let desk = desk_of(&mut model);
    let first = ask(&mut model, &desk, "First");
    let second = ask(&mut model, &desk, "Second");
    let shown = model
        .session_view("one")
        .expect("view")
        .permission
        .expect("pending");
    assert_eq!((shown.title.as_str(), shown.queued), ("First", 1));
    assert!(second.try_recv().is_err(), "queued, not answered");
    answer(&mut model, 0);
    assert_eq!(
        selected(&first.try_recv().expect("answered")).as_deref(),
        Some("allow")
    );
    let shown = model
        .session_view("one")
        .expect("view")
        .permission
        .expect("pending");
    assert_eq!((shown.title.as_str(), shown.queued), ("Second", 0));
    answer(&mut model, 1);
    assert_eq!(
        selected(&second.try_recv().expect("answered")).as_deref(),
        Some("deny")
    );
}

#[test]
fn digits_belong_to_the_request_while_pending_and_to_the_box_otherwise() {
    let digit = |n: &str| Key::Character(n.into());
    let none = Modifiers::empty();
    // With a request pending the input box is disabled and 1..n pick the option; others pick nothing.
    assert_eq!(permission_key(&digit("1"), none, 2, true), Some(0));
    assert_eq!(permission_key(&digit("2"), none, 2, true), Some(1));
    assert_eq!(permission_key(&digit("3"), none, 2, true), None);
    assert_eq!(permission_key(&digit("0"), none, 2, true), None);
    assert_eq!(
        permission_key(&digit("1"), Modifiers::CONTROL, 2, true),
        None
    );
    assert_eq!(
        permission_key(&Key::Named(NamedKey::Enter), none, 2, true),
        None
    );
    // With none pending the pane never asks; `input_key` leaves the digit to the editor.
    assert_eq!(input_key(&digit("1"), none, false, false), InputKey::Edit);
    // A digit typed while the box does not have the focus is not an answer.
    assert_eq!(permission_key(&digit("1"), none, 2, false), None);
    // Options past the ninth have no key, so their label shows no number.
    assert_eq!(gvade::strings::permission_option(9, "Nine"), "9 Nine");
    assert_eq!(gvade::strings::permission_option(10, "Ten"), "Ten");
}
