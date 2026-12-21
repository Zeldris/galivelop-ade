//! The session pane's input and the rule that the ADE injects nothing (T7 done-when 15 and 18): headless over the
//! model, with a fake agent that records what it is asked.

#[path = "../../gvade-core/tests/common/mod.rs"]
mod common;

use std::path::Path;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use common::*;
use freya::prelude::{Key, Modifiers, NamedKey};
use gvade::model::{Model, Sent};
use gvade::sessions::StartRequest;
use gvade::views::keyboard::{InputKey, input_key};
use gvade_core::agent::acp::{SessionId, StopReason};
use gvade_core::agent::permission::PermissionPolicy;
use gvade_core::agent::{Agent, AgentError, AgentEvent, Spend};
use gvade_core::git::GitCli;
use gvade_core::session::transcript::Entry;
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

fn turn_ends() -> AgentEvent {
    AgentEvent::TurnEnded {
        stop_reason: StopReason::EndTurn,
        spend: Spend::default(),
    }
}

fn user_entries(model: &Model) -> Vec<String> {
    model
        .session_view("one")
        .expect("view")
        .transcript
        .entries()
        .iter()
        .filter_map(|one| match one {
            Entry::User(words) => Some(words.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_prompt_goes_to_the_agent_exactly_as_typed_and_is_noted_once() {
    let (mut model, _events, heard, _dir) = with_session();
    let typed = "  fix it\n\n  then `test` it  \n";
    assert_eq!(model.send_prompt("one", typed), Sent::Sent);
    assert_eq!(heard.lock().expect("lock").prompts, [typed]);
    model.pump_sessions();
    assert_eq!(user_entries(&model), [typed]);
}

#[test]
fn while_a_turn_runs_send_waits_and_nothing_is_queued() {
    let (mut model, events, heard, _dir) = with_session();
    assert_eq!(model.send_prompt("one", "first"), Sent::Sent);
    model.pump_sessions();
    assert!(model.session_view("one").expect("view").turn_running);
    assert_eq!(model.send_prompt("one", "second"), Sent::Busy);
    assert_eq!(heard.lock().expect("lock").prompts, ["first"]);
    events.send(turn_ends()).expect("sent");
    model.pump_sessions();
    assert!(!model.session_view("one").expect("view").turn_running);
    // Nothing was queued: the second prompt is sent only when asked again.
    assert_eq!(heard.lock().expect("lock").prompts, ["first"]);
    assert_eq!(model.send_prompt("one", "second"), Sent::Sent);
    assert_eq!(user_entries(&model), ["first", "second"]);
}

#[test]
fn a_blank_prompt_is_not_sent_and_an_unknown_session_is_not_running() {
    let (mut model, _events, heard, _dir) = with_session();
    assert_eq!(model.send_prompt("one", " \n\t"), Sent::Empty);
    assert_eq!(model.send_prompt("nobody", "hi"), Sent::NotRunning);
    assert!(heard.lock().expect("lock").prompts.is_empty());
}

#[test]
fn stop_cancels_the_turn_only_when_one_runs() {
    let (mut model, _events, heard, _dir) = with_session();
    assert!(!model.cancel_turn("one"));
    assert_eq!(heard.lock().expect("lock").cancels, 0);
    model.send_prompt("one", "go");
    model.pump_sessions();
    assert!(model.cancel_turn("one"));
    assert_eq!(heard.lock().expect("lock").cancels, 1);
}

#[test]
fn the_keys_of_the_input_box() {
    let none = Modifiers::empty();
    let enter = Key::Named(NamedKey::Enter);
    let c = Key::Character("c".into());
    assert_eq!(input_key(&enter, none, false, false), InputKey::Send);
    assert_eq!(input_key(&enter, none, false, true), InputKey::Wait);
    assert_eq!(
        input_key(&enter, Modifiers::SHIFT, false, false),
        InputKey::NewLine
    );
    assert_eq!(
        input_key(&enter, Modifiers::SHIFT, false, true),
        InputKey::NewLine
    );
    assert_eq!(
        input_key(&c, Modifiers::CONTROL, false, true),
        InputKey::Cancel
    );
    // With a selection Ctrl+C copies; it never cancels then.
    assert_eq!(
        input_key(&c, Modifiers::CONTROL, true, true),
        InputKey::Edit
    );
    assert_eq!(input_key(&c, none, false, true), InputKey::Edit);
    assert_eq!(
        input_key(&Key::Character("a".into()), none, false, true),
        InputKey::Edit
    );
}

#[test]
fn starting_a_session_writes_no_file_and_sends_the_first_prompt_as_is() {
    let dir = scratch();
    let root = repo(dir.path(), "project");
    let root = Workspace::open(&GitCli::default(), &root)
        .expect("opens")
        .root;
    let before = files_of(&root);
    let (_sender, receiver) = mpsc::channel();
    let heard = Arc::new(Mutex::new(Heard::default()));
    let agent = Fake {
        heard: heard.clone(),
        events: Some(receiver),
    };
    let request = StartRequest {
        root: root.clone(),
        name: "plain".to_owned(),
        agent: "fake".to_owned(),
        make_agent: Box::new(move || Box::new(agent)),
        prompt: Some("  Do the thing\nsecond line ".to_owned()),
    };
    let mut model = Model::load(Arc::new(GitCli::default()), None);
    model.open(&root).expect("opens");
    settle(&mut model);
    model.start_session(request);
    settle(&mut model);
    let id = model.session_rows(&root)[0].id.clone();
    let worktree = model.session_view(&id).expect("view").worktree;
    // The worktree holds what git checked out and nothing else: no rules, no settings, no instructions.
    let mut expected: Vec<String> = git_out(&root, &["ls-files"])
        .lines()
        .map(str::to_owned)
        .collect();
    let mut here = files_of(&worktree);
    expected.sort();
    here.sort();
    assert_eq!(here, expected);
    // Nor did it touch the repository's own files.
    let outside = |files: Vec<String>| -> Vec<String> {
        files
            .into_iter()
            .filter(|one| !one.starts_with(".claude/worktrees"))
            .collect()
    };
    assert_eq!(outside(files_of(&root)), outside(before));
    assert!(
        git_out(&worktree, &["status", "--porcelain"])
            .trim()
            .is_empty()
    );
    assert_eq!(
        heard.lock().expect("lock").prompts,
        ["  Do the thing\nsecond line "]
    );
}

fn files_of(folder: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut pending = vec![folder.to_path_buf()];
    while let Some(next) = pending.pop() {
        for entry in std::fs::read_dir(&next).expect("reads").flatten() {
            let path = entry.path();
            if entry.file_name() == ".git" {
                continue;
            }
            if path.is_dir() {
                pending.push(path);
            } else {
                let rel = path.strip_prefix(folder).expect("inside");
                found.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    found
}

fn git_out(at: &Path, args: &[&str]) -> String {
    let out = std::process::Command::new("git")
        .arg("-C")
        .arg(at)
        .args(args)
        .output()
        .expect("git");
    String::from_utf8(out.stdout).expect("utf8")
}

/// Whether an element of the pane says `name` to assistive technology.
fn spoken(runner: &freya_testing::prelude::TestingRunner, name: &str) -> bool {
    runner
        .find(|_, element| (element.accessibility().builder.label()? == name).then_some(()))
        .is_some()
}

#[test]
fn a_folded_thought_says_that_it_unfolds() {
    use freya::prelude::*;
    let (mut model, events, _heard, _dir) = with_session();
    events
        .send(AgentEvent::Update(Box::new(
            gvade_core::agent::acp::SessionUpdate::AgentThoughtChunk(
                gvade_core::agent::acp::ContentChunk::new("hmm".to_owned().into()),
            ),
        )))
        .expect("sent");
    model.pump_sessions();
    model.open_session("one");
    settle(&mut model);
    let model = std::cell::RefCell::new(Some(model));
    let (mut runner, ()) = freya_testing::prelude::TestingRunner::new(
        move || {
            let taken = model.borrow_mut().take();
            let shared = use_state(|| taken.expect("the model is taken once"));
            use_provide_context(move || shared);
            rect()
                .expanded()
                .child(gvade::views::session_pane::SessionPane)
                .into_element()
        },
        (800., 600.).into(),
        |_| {},
        1.,
    );
    runner.sync_and_update();
    runner.sync_and_update();
    assert!(spoken(&runner, "thinking, folded: press to unfold"));
}
