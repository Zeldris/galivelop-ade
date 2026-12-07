//! The approval policy in the pane (T8 done-when 11): a request is routed by the workspace root's rules, matched
//! against the session worktree (Q-220), before the person sees it. An allow or deny rule answers it with the
//! agent's allow-once or reject-once option and leaves a transcript line naming the rule; any other reaches the
//! person, and the box says why (no rule, an `ask` rule, not checked).

#[path = "../../gvade-core/tests/common/mod.rs"]
mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::SystemTime;

use common::*;
use gvade::model::Model;
use gvade::sessions::AskReason;
use gvade_core::agent::acp::{
    PermissionOption, PermissionOptionKind, RequestPermissionOutcome, RequestPermissionRequest,
    SessionId, SessionUpdate, ToolCall, ToolCallLocation, ToolCallUpdate, ToolCallUpdateFields,
    ToolKind,
};
use gvade_core::agent::permission::{PermissionDesk, PermissionPolicy};
use gvade_core::agent::{Agent, AgentError, AgentEvent};
use gvade_core::approval::RuleSet;
use gvade_core::git::GitCli;
use gvade_core::session::transcript::Entry;
use gvade_core::session::{LiveSession, SessionRecord, create_session};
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

struct Setup {
    model: Model,
    desk: PermissionDesk,
    worktree: PathBuf,
    events: Sender<AgentEvent>,
    _dir: tempfile::TempDir,
}

/// A live session whose workspace root holds `.claude/settings.json` with one rule of each kind, and a config
/// folder of its own with no personal rules.
fn with_rules() -> Setup {
    let dir = scratch();
    let root = repo(dir.path(), "project");
    let root = Workspace::open(&GitCli::default(), &root)
        .expect("opens")
        .root;
    fs::create_dir_all(root.join(".claude")).expect("folder");
    fs::write(
        root.join(".claude/settings.json"),
        r#"{"permissions": {"allow": ["Edit(/src/**)"], "deny": ["Edit(/secret/**)"], "ask": ["Edit(/docs/**)"]}}"#,
    )
    .expect("settings");
    let config = dir.path().join("config");
    let mut model = Model::load(Arc::new(GitCli::default()), None);
    model.open(&root).expect("opens");
    let created = create_session(&GitCli::default(), &root, "work").expect("created");
    let (sender, receiver) = mpsc::channel();
    let live = LiveSession::new("one", &root, &created.worktree, Box::new(Fake), receiver);
    let worktree = created.worktree.clone();
    let record = SessionRecord {
        id: "one".to_owned(),
        name: "work".to_owned(),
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
    let requests = model.requests("one");
    let (rules_root, rules_worktree) = (root, worktree.clone());
    requests.set_rules(Arc::new(move || {
        Some(RuleSet::load(&rules_root, &config).with_worktree(&rules_worktree))
    }));
    let desk = PermissionDesk::new(requests.policy());
    Setup {
        model,
        desk,
        worktree,
        events: sender,
        _dir: dir,
    }
}

/// The agent asks for `kind` over `path` in the worktree (none: no location), offering allow-once and reject-once.
fn ask(setup: &Setup, kind: ToolKind, path: Option<&str>) -> Receiver<RequestPermissionOutcome> {
    let mut fields = ToolCallUpdateFields::new()
        .kind(kind)
        .title("Do it".to_owned());
    if let Some(path) = path {
        fields = fields.locations(vec![ToolCallLocation::new(setup.worktree.join(path))]);
    }
    let request = RequestPermissionRequest::new(
        "s",
        ToolCallUpdate::new("t", fields),
        vec![
            PermissionOption::new("allow", "Allow", PermissionOptionKind::AllowOnce),
            PermissionOption::new("deny", "Deny", PermissionOptionKind::RejectOnce),
        ],
    );
    let (sender, answers) = mpsc::channel();
    setup.desk.ask(&request, move |outcome| {
        let _ = sender.send(outcome);
    });
    answers
}

fn selected(outcome: &RequestPermissionOutcome) -> Option<String> {
    match outcome {
        RequestPermissionOutcome::Selected(chosen) => Some(chosen.option_id.to_string()),
        _ => None,
    }
}

/// The transcript lines of the ADE's own, after the pump has run.
fn notes(setup: &mut Setup) -> Vec<String> {
    setup.model.pump_sessions();
    setup
        .model
        .session_view("one")
        .expect("view")
        .transcript
        .entries()
        .iter()
        .filter_map(|entry| match entry {
            Entry::Note(line) => Some(line.clone()),
            _ => None,
        })
        .collect()
}

/// The reason the box shows, after the pump has run; `None` when nothing waits for the person.
fn reason(setup: &mut Setup) -> Option<AskReason> {
    setup.model.pump_sessions();
    setup
        .model
        .session_view("one")
        .expect("view")
        .permission
        .map(|ask| ask.reason)
}

#[test]
fn an_allow_rule_answers_allow_once_and_leaves_a_line() {
    let mut setup = with_rules();
    let answers = ask(&setup, ToolKind::Edit, Some("src/main.rs"));
    assert_eq!(
        selected(&answers.try_recv().expect("answered")).as_deref(),
        Some("allow")
    );
    assert_eq!(reason(&mut setup), None, "nothing reaches the person");
    assert_eq!(notes(&mut setup), ["Allowed by `Edit(/src/**)`: Do it"]);
}

#[test]
fn a_deny_rule_answers_reject_once_and_leaves_a_line() {
    let mut setup = with_rules();
    let answers = ask(&setup, ToolKind::Edit, Some("secret/key.txt"));
    assert_eq!(
        selected(&answers.try_recv().expect("answered")).as_deref(),
        Some("deny")
    );
    assert_eq!(reason(&mut setup), None, "nothing reaches the person");
    assert_eq!(notes(&mut setup), ["Denied by `Edit(/secret/**)`: Do it"]);
}

#[test]
fn an_ask_rule_reaches_the_person_naming_the_rule() {
    let mut setup = with_rules();
    let answers = ask(&setup, ToolKind::Edit, Some("docs/a.md"));
    assert_eq!(
        reason(&mut setup),
        Some(AskReason::AskRule("Edit(/docs/**)".to_owned()))
    );
    assert!(answers.try_recv().is_err(), "held for the person");
    assert!(notes(&mut setup).is_empty());
}

#[test]
fn a_request_no_rule_matches_reaches_the_person_saying_so() {
    let mut setup = with_rules();
    let answers = ask(&setup, ToolKind::Edit, Some("other/b.txt"));
    assert_eq!(reason(&mut setup), Some(AskReason::NoRule));
    assert!(answers.try_recv().is_err(), "held for the person");
    assert!(notes(&mut setup).is_empty());
}

#[test]
fn a_shell_request_without_its_command_reaches_the_person_not_checked() {
    let mut setup = with_rules();
    let answers = ask(&setup, ToolKind::Execute, None);
    assert_eq!(reason(&mut setup), Some(AskReason::NotChecked));
    assert!(answers.try_recv().is_err(), "held for the person");
}

#[test]
fn the_box_says_why_it_asks() {
    assert_eq!(
        gvade::strings::ask_reason(&AskReason::AskRule("Bash(git push:*)".to_owned())),
        "The rule `Bash(git push:*)` asks you."
    );
    assert_eq!(
        gvade::strings::ask_reason(&AskReason::NotChecked),
        "Rules and guards not checked."
    );
}

#[test]
fn a_request_a_rule_resolves_does_not_make_the_shown_answer_stale() {
    let mut setup = with_rules();
    let held = ask(&setup, ToolKind::Edit, Some("other/b.txt"));
    setup.model.pump_sessions();
    let shown = setup
        .model
        .session_view("one")
        .expect("view")
        .permission
        .expect("pending");
    // Between the box being drawn and the click, a rule settles another request.
    let allowed = ask(&setup, ToolKind::Edit, Some("src/main.rs"));
    assert!(allowed.try_recv().is_ok(), "the rule answered it");
    assert!(
        setup.model.answer_permission("one", shown.version, 0),
        "the click on the request seen still goes through"
    );
    assert_eq!(
        selected(&held.try_recv().expect("answered")).as_deref(),
        Some("allow")
    );
}

#[test]
fn the_rule_line_lands_under_the_tool_call_it_is_about() {
    let mut setup = with_rules();
    setup
        .events
        .send(AgentEvent::Update(Box::new(SessionUpdate::ToolCall(
            ToolCall::new("t", "Do it"),
        ))))
        .expect("sent");
    let _answers = ask(&setup, ToolKind::Edit, Some("src/main.rs"));
    setup.model.pump_sessions();
    let view = setup.model.session_view("one").expect("view");
    let kinds: Vec<&str> = view
        .transcript
        .entries()
        .iter()
        .map(|entry| match entry {
            Entry::Tool(_) => "tool",
            Entry::Note(_) => "note",
            _ => "other",
        })
        .collect();
    assert_eq!(kinds, ["tool", "note"]);
}
