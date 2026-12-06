//! The session pane and header (T7 done-when 14 and 17): headless over the model, with a live session whose agent is
//! a fake that only sends the events the test gives it.

#[path = "../../gvade-core/tests/common/mod.rs"]
mod common;

use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::SystemTime;

use common::*;
use gvade::model::Model;
use gvade_core::agent::acp::{ContentChunk, Cost, SessionId, SessionUpdate, StopReason, ToolCall};
use gvade_core::agent::permission::PermissionPolicy;
use gvade_core::agent::{Agent, AgentError, AgentEvent, Spend};
use gvade_core::git::GitCli;
use gvade_core::session::transcript::Entry;
use gvade_core::session::{LiveSession, SessionRecord, create_session};
use gvade_core::state::StateFile;
use gvade_core::workspace::Workspace;

struct Fake;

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

/// A model with a workspace open and one live session in it, and the sender of that session's events.
fn with_session() -> (Model, Sender<AgentEvent>, tempfile::TempDir) {
    with_session_saved(None)
}

fn with_session_saved(
    state_file: Option<StateFile>,
) -> (Model, Sender<AgentEvent>, tempfile::TempDir) {
    let dir = scratch();
    let root = repo(dir.path(), "project");
    let root = Workspace::open(&GitCli::default(), &root)
        .expect("opens")
        .root;
    let mut model = Model::load(Arc::new(GitCli::default()), state_file);
    model.open(&root).expect("opens");
    settle(&mut model);
    let created = create_session(&GitCli::default(), &root, "work").expect("created");
    write(&created.worktree, "only-here.txt", "x");
    let (sender, receiver) = mpsc::channel();
    let live = LiveSession::new("one", &root, &created.worktree, Box::new(Fake), receiver);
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
    (model, sender, dir)
}

fn update(update: SessionUpdate) -> AgentEvent {
    AgentEvent::Update(Box::new(update))
}

#[test]
fn opening_a_session_shows_its_worktree_in_the_tree_and_esc_returns() {
    let (mut model, _events, _dir) = with_session();
    assert!(model.opened_session().is_none());
    model.open_session("one");
    settle(&mut model);
    let open = model.opened_session().expect("open");
    let names: Vec<_> = open
        .tree
        .rows()
        .iter()
        .map(|row| row.path.to_string_lossy().into_owned())
        .collect();
    assert!(
        names.iter().any(|name| name == "only-here.txt"),
        "{names:?}"
    );
    model.close_session_pane();
    assert!(model.opened_session().is_none());
}

#[test]
fn the_pane_reads_what_the_agent_sent() {
    let (mut model, events, _dir) = with_session();
    events
        .send(update(SessionUpdate::AgentMessageChunk(ContentChunk::new(
            "Hi".to_owned().into(),
        ))))
        .expect("sent");
    events
        .send(update(SessionUpdate::ToolCall(ToolCall::new(
            "t",
            "Read a.rs",
        ))))
        .expect("sent");
    model.pump_sessions();
    let view = model.session_view("one").expect("view");
    assert!(matches!(&view.transcript.entries()[0], Entry::Agent(text) if text == "Hi"));
    assert!(
        matches!(&view.transcript.entries()[1], Entry::Tool(tool) if tool.title == "Read a.rs")
    );
}

#[test]
fn the_header_says_the_cost_when_the_agent_did_and_unknown_when_not() {
    let (mut model, events, _dir) = with_session();
    let view = model.session_view("one").expect("view");
    assert_eq!(view.cost(), "unknown");
    assert!(
        view.base().ends_with(&view.record.base_commit[..7]),
        "{}",
        view.base()
    );
    let spend = Spend {
        cost: Some(Cost::new(1.5, "USD")),
        usage: None,
    };
    events
        .send(AgentEvent::TurnEnded {
            stop_reason: StopReason::EndTurn,
            spend,
        })
        .expect("sent");
    model.pump_sessions();
    assert_eq!(model.session_view("one").expect("view").cost(), "1.50 USD");
}

#[test]
fn escape_is_the_shortcut_that_closes_the_pane() {
    use freya::prelude::*;
    use gvade::views::keyboard::{Shortcut, shortcut};
    assert_eq!(
        shortcut(&Key::Named(NamedKey::Escape), Modifiers::empty()),
        Some(Shortcut::CloseSessionPane)
    );
}

#[test]
fn the_pane_does_not_outlive_its_workspace() {
    let (mut model, _events, dir) = with_session();
    let first = model.state().active_workspace().expect("active").to_owned();
    model.open_session("one");
    assert!(model.opened_session().is_some());
    let other = Workspace::open(&GitCli::default(), &repo(dir.path(), "other"))
        .expect("opens")
        .root;
    model.open(&other).expect("opens");
    settle(&mut model);
    assert!(model.opened_session().is_none(), "the new workspace");
    model.switch(&first);
    assert!(model.opened_session().is_none(), "back again");
    model.open_session("one");
    model.activate_next();
    assert!(model.opened_session().is_none(), "next");
    model.switch(&first);
    model.open_session("one");
    model.close(&first);
    assert!(model.opened_session().is_none(), "closed");
}

#[test]
fn a_session_of_an_earlier_run_says_it_is_not_running_and_has_no_cost() {
    let dir = scratch();
    let file = StateFile::at(dir.path().join("config").join("recent.json"));
    let (mut model, _events, _own) = with_session_saved(Some(file));
    model.pump_sessions();
    let reloaded = Model::load(
        Arc::new(GitCli::default()),
        Some(StateFile::at(dir.path().join("config").join("recent.json"))),
    );
    let view = reloaded.session_view("one").expect("view");
    assert!(!view.live);
    assert_eq!(view.note(), Some("Not running; the transcript is not kept"));
    assert_eq!(view.cost(), "");
    let live = model.session_view("one").expect("view");
    assert_eq!(live.note(), None);
    assert_eq!(live.cost(), "unknown");
}

#[test]
fn a_pump_with_nothing_new_changes_nothing_and_one_with_an_event_does() {
    let (mut model, events, _dir) = with_session();
    // The first tick may record the agent's session id; after that, silence must not notify.
    model.pump_sessions();
    assert!(!model.pump_sessions(), "nothing new, nothing to redraw");
    events
        .send(update(SessionUpdate::AgentMessageChunk(ContentChunk::new(
            "Hi".to_owned().into(),
        ))))
        .expect("sent");
    assert!(model.pump_sessions(), "an event changes the transcript");
    assert!(!model.pump_sessions(), "and then it is quiet again");
}
