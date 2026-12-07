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
    CurrentModeUpdate, Meta, PermissionOption, PermissionOptionKind, RequestPermissionOutcome,
    RequestPermissionRequest, SessionId, SessionUpdate, ToolCall, ToolCallLocation, ToolCallUpdate,
    ToolCallUpdateFields, ToolKind,
};
use gvade_core::agent::permission::{AUTO_APPROVE_WARNING, PermissionDesk, PermissionPolicy};
use gvade_core::agent::{Agent, AgentError, AgentEvent};
use gvade_core::approval::{RuleSet, append_allow, personal_rules_path};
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
    root: PathBuf,
    config: PathBuf,
    _dir: tempfile::TempDir,
}

const SETTINGS: &str = r#"{"permissions": {"allow": ["Edit(/src/**)"], "deny": ["Edit(/secret/**)"], "ask": ["Edit(/docs/**)"]}}"#;

/// A live session whose workspace root holds `.claude/settings.json` with one rule of each kind, and a config
/// folder of its own with no personal rules.
fn with_rules() -> Setup {
    with_settings(SETTINGS)
}

/// [`with_rules`] with `settings` as the root's `.claude/settings.json`; "Always" writes the personal file of the
/// setup's own config folder.
fn with_settings(settings: &str) -> Setup {
    with_agent(settings, "fake")
}

/// [`with_settings`] for a session whose record names `agent`.
fn with_agent(settings: &str, agent: &str) -> Setup {
    let dir = scratch();
    let root = repo(dir.path(), "project");
    let root = Workspace::open(&GitCli::default(), &root)
        .expect("opens")
        .root;
    fs::create_dir_all(root.join(".claude")).expect("folder");
    fs::write(root.join(".claude/settings.json"), settings).expect("settings");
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
        agent: agent.to_owned(),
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
    let (rules_root, rules_config, rules_worktree) =
        (root.clone(), config.clone(), worktree.clone());
    requests.set_rules(Arc::new(move || {
        Some(RuleSet::load(&rules_root, &rules_config).with_worktree(&rules_worktree))
    }));
    let (writer_root, writer_config) = (root.clone(), config.clone());
    requests.set_writer(Arc::new(move |rule| {
        append_allow(&writer_config, &writer_root, rule)
    }));
    let desk = PermissionDesk::new(requests.policy());
    Setup {
        model,
        desk,
        worktree,
        events: sender,
        root,
        config,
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

/// The agent runs `command` in a shell, offering `options` as `(id, kind)`.
fn ask_bash(
    setup: &Setup,
    command: &str,
    options: &[(&str, PermissionOptionKind)],
) -> Receiver<RequestPermissionOutcome> {
    let mut input = Meta::new();
    input.insert("command".to_owned(), command.into());
    // `Meta` holds `serde_json` values: an object is one, taken back out.
    let mut holder = Meta::new();
    holder.insert(String::new(), input.into());
    let raw_input = holder.remove("").expect("value");
    let fields = ToolCallUpdateFields::new()
        .kind(ToolKind::Execute)
        .title("Run it".to_owned())
        .raw_input(raw_input);
    let options = options
        .iter()
        .map(|(id, kind)| PermissionOption::new(id.to_string(), id.to_string(), *kind))
        .collect();
    let request = RequestPermissionRequest::new("s", ToolCallUpdate::new("t", fields), options);
    let (sender, answers) = mpsc::channel();
    setup.desk.ask(&request, move |outcome| {
        let _ = sender.send(outcome);
    });
    answers
}

/// The request in front, after the pump has run.
fn front(setup: &mut Setup) -> gvade::sessions::PermissionAsk {
    setup.model.pump_sessions();
    setup
        .model
        .session_view("one")
        .expect("view")
        .permission
        .expect("a request waits")
}

const BOTH: &[(&str, PermissionOptionKind)] = &[
    ("allow", PermissionOptionKind::AllowOnce),
    ("always", PermissionOptionKind::AllowAlways),
    ("deny", PermissionOptionKind::RejectOnce),
];

#[test]
fn always_answers_allow_once_and_appends_the_exact_rule_to_the_personal_file_only() {
    let mut setup = with_rules();
    let answers = ask(&setup, ToolKind::Edit, Some("lib/a.rs"));
    let shown = front(&mut setup);
    assert_eq!(shown.always.as_deref(), Some("Edit(/lib/a.rs)"));
    assert!(setup.model.answer_permission_always("one", shown.version));
    assert_eq!(
        selected(&answers.try_recv().expect("answered")).as_deref(),
        Some("allow")
    );
    let saved = fs::read_to_string(personal_rules_path(&setup.config, &setup.root)).expect("saved");
    assert_eq!(
        saved.split_whitespace().collect::<String>(),
        r#"{"permissions":{"allow":["Edit(/lib/a.rs)"]}}"#
    );
    assert_eq!(
        fs::read_to_string(setup.root.join(".claude/settings.json")).expect("settings"),
        SETTINGS,
        "the repo's settings are never written"
    );
    assert!(!setup.root.join(".claude/settings.local.json").exists());
    assert!(
        !setup
            .model
            .notices()
            .iter()
            .any(|notice| notice.contains("not saved")),
        "{:?}",
        setup.model.notices()
    );
    // The rule applies from the next request on.
    let again = ask(&setup, ToolKind::Edit, Some("lib/a.rs"));
    assert_eq!(
        selected(&again.try_recv().expect("answered")).as_deref(),
        Some("allow")
    );
}

#[test]
fn always_answers_allow_once_never_allow_always_for_a_shell_command() {
    let mut setup = with_rules();
    let answers = ask_bash(&setup, "cargo test -q", BOTH);
    let shown = front(&mut setup);
    assert_eq!(shown.always.as_deref(), Some("Bash(cargo test -q)"));
    assert!(setup.model.answer_permission_always("one", shown.version));
    assert_eq!(
        selected(&answers.try_recv().expect("answered")).as_deref(),
        Some("allow")
    );
}

#[test]
fn always_is_hidden_for_a_shell_command_with_a_star() {
    let mut setup = with_rules();
    let answers = ask_bash(&setup, "rm -rf build/*", BOTH);
    let shown = front(&mut setup);
    assert_eq!(shown.always, None);
    assert!(!setup.model.answer_permission_always("one", shown.version));
    assert!(answers.try_recv().is_err(), "nothing answered");
    assert!(!personal_rules_path(&setup.config, &setup.root).exists());
}

#[test]
fn always_is_hidden_when_the_request_has_no_rule_of_its_own() {
    let mut setup = with_rules();
    // An edit naming the workspace itself: `always_rule` refuses it.
    let _answers = ask(&setup, ToolKind::Edit, Some(""));
    let shown = front(&mut setup);
    assert_eq!(shown.always, None);
    assert!(!setup.model.answer_permission_always("one", shown.version));
}

#[test]
fn always_is_hidden_without_an_allow_once_option() {
    let mut setup = with_rules();
    let answers = ask_bash(
        &setup,
        "cargo build",
        &[
            ("always", PermissionOptionKind::AllowAlways),
            ("deny", PermissionOptionKind::RejectOnce),
        ],
    );
    let shown = front(&mut setup);
    assert_eq!(shown.always, None);
    assert!(!setup.model.answer_permission_always("one", shown.version));
    assert!(answers.try_recv().is_err(), "nothing answered");
}

#[test]
fn an_always_rule_that_cannot_be_written_gives_a_notice_and_still_allows_once() {
    let mut setup = with_rules();
    // The personal file's folder is a file: nothing can be written under it.
    let path = personal_rules_path(&setup.config, &setup.root);
    fs::create_dir_all(path.parent().unwrap().parent().unwrap()).expect("folder");
    fs::write(path.parent().unwrap(), "not a folder").expect("blocker");
    let answers = ask_bash(&setup, "cargo build", BOTH);
    let shown = front(&mut setup);
    assert!(setup.model.answer_permission_always("one", shown.version));
    assert_eq!(
        selected(&answers.try_recv().expect("answered")).as_deref(),
        Some("allow")
    );
    let notices: Vec<&String> = setup
        .model
        .notices()
        .iter()
        .filter(|notice| notice.contains("not saved"))
        .collect();
    assert_eq!(notices.len(), 1, "{:?}", setup.model.notices());
    assert!(
        notices[0].starts_with("`Bash(cargo build)` was not saved to your rules ("),
        "{notices:?}"
    );
}

#[test]
fn an_unreadable_settings_file_is_told_once() {
    let mut setup = with_settings("{ not json");
    let _first = ask(&setup, ToolKind::Edit, Some("src/a.rs"));
    setup.model.pump_sessions();
    let _second = ask(&setup, ToolKind::Edit, Some("src/b.rs"));
    setup.model.pump_sessions();
    let told: Vec<&String> = setup
        .model
        .notices()
        .iter()
        .filter(|notice| notice.contains("settings.json") && notice.contains("could not be read"))
        .collect();
    assert_eq!(told.len(), 1, "{:?}", setup.model.notices());
    assert!(told[0].starts_with("Approval rules: "), "{told:?}");
}

#[test]
fn always_on_a_withdrawn_or_stale_request_writes_nothing() {
    let mut setup = with_rules();
    let answers = ask(&setup, ToolKind::Edit, Some("lib/a.rs"));
    let shown = front(&mut setup);
    assert!(shown.always.is_some());
    assert!(
        !setup
            .model
            .answer_permission_always("one", shown.version + 1)
    );
    // The agent stops waiting: the request is withdrawn before the person picks.
    setup.desk.cancel_turn();
    let _ = answers.try_recv();
    assert!(!setup.model.answer_permission_always("one", shown.version));
    assert!(
        !personal_rules_path(&setup.config, &setup.root).exists(),
        "no lasting allow for a request nobody waits for"
    );
}

#[test]
fn always_is_hidden_when_an_ask_rule_sent_the_request() {
    let mut setup = with_rules();
    let answers = ask(&setup, ToolKind::Edit, Some("docs/a.md"));
    let shown = front(&mut setup);
    assert!(
        matches!(shown.reason, AskReason::AskRule(_)),
        "{:?}",
        shown.reason
    );
    assert_eq!(shown.always, None);
    assert!(!setup.model.answer_permission_always("one", shown.version));
    assert!(answers.try_recv().is_err(), "nothing answered");
}

#[test]
fn the_production_writer_writes_the_personal_file_and_fails_without_a_config_folder() {
    let dir = scratch();
    let root = dir.path().join("project");
    fs::create_dir_all(&root).expect("root");
    let config = dir.path().join("config");
    let write = gvade::sessions::rule_writer_in(Some(config.clone()), &root);
    assert!(write("Bash(cargo build)").expect("written"));
    assert!(!write("Bash(cargo build)").expect("already there"));
    let saved = fs::read_to_string(personal_rules_path(&config, &root)).expect("saved");
    assert_eq!(
        saved.split_whitespace().collect::<String>(),
        r#"{"permissions":{"allow":["Bash(cargobuild)"]}}"#,
        "the rule is the only one written (whitespace dropped)"
    );
    assert!(!root.join(".claude").exists(), "the repo is never written");
    let none = gvade::sessions::rule_writer_in(None, &root);
    let error = none("Bash(cargo build)").unwrap_err();
    assert!(error.to_string().contains("no config folder"), "{error}");
}

#[test]
fn the_key_after_the_options_answers_like_the_always_button() {
    let mut setup = with_rules();
    let answers = ask_bash(&setup, "cargo build", BOTH);
    let shown = front(&mut setup);
    assert_eq!(shown.options.len(), 3);
    assert!(setup.model.answer_permission_key("one", shown.version, 3));
    assert_eq!(
        selected(&answers.try_recv().expect("answered")).as_deref(),
        Some("allow")
    );
    let saved = fs::read_to_string(personal_rules_path(&setup.config, &setup.root)).expect("saved");
    assert!(saved.contains("\"Bash(cargo build)\""), "{saved}");
}

#[test]
fn a_hidden_always_has_no_key() {
    let mut setup = with_rules();
    let answers = ask_bash(&setup, "rm -rf build/*", BOTH);
    let shown = front(&mut setup);
    assert_eq!(shown.always, None);
    assert!(!setup.model.answer_permission_key("one", shown.version, 3));
    assert!(answers.try_recv().is_err(), "nothing answered");
}

/// The pane's mode warning after the agent reported `mode`.
fn mode_warning(setup: &mut Setup, mode: &str) -> Option<String> {
    setup
        .events
        .send(AgentEvent::Update(Box::new(
            SessionUpdate::CurrentModeUpdate(CurrentModeUpdate::new(mode.to_owned())),
        )))
        .expect("sent");
    setup.model.pump_sessions();
    setup
        .model
        .session_view("one")
        .expect("view")
        .mode_warning()
}

/// T8 done-when 8: an agent that moves itself to a mode that approves by itself is warned of in the pane, for every
/// agent, and the warning goes when it moves back to a mode that asks.
#[test]
fn a_mode_update_to_an_auto_approve_mode_warns_until_a_safe_mode() {
    for (agent, risky, safe) in [
        ("claude", "bypassPermissions", "default"),
        ("gemini", "yolo", "default"),
        ("codex", "agent-full-access", "read-only"),
    ] {
        let mut setup = with_agent(SETTINGS, agent);
        assert_eq!(mode_warning(&mut setup, safe), None, "{agent}");
        let warning = mode_warning(&mut setup, risky).expect(agent);
        assert!(warning.contains(&format!("`{risky}`")), "{warning}");
        assert!(warning.contains("without asking"), "{warning}");
        assert_eq!(mode_warning(&mut setup, safe), None, "{agent} cleared");
    }
}

/// The fallback names the agent as the person knows it, not by its id.
#[test]
fn the_mode_warning_names_the_agent() {
    let mut setup = with_agent(SETTINGS, "codex");
    let warning = mode_warning(&mut setup, "agent").expect("a warning");
    assert!(warning.starts_with("Codex is in `agent` mode"), "{warning}");
}

/// The warning Claude's adapter writes in the update's meta (as `Mapper::mode` sends it) is the one shown, and it
/// goes with the next update that carries none.
#[test]
fn the_adapter_warning_of_a_mode_update_is_the_one_shown() {
    let mut setup = with_agent(SETTINGS, "claude");
    let text = "Claude is in `acceptEdits` mode, which would approve edits without asking.";
    let mut meta = Meta::new();
    meta.insert(AUTO_APPROVE_WARNING.to_owned(), text.into());
    let update = CurrentModeUpdate::new("acceptEdits".to_owned()).meta(meta);
    setup
        .events
        .send(AgentEvent::Update(Box::new(
            SessionUpdate::CurrentModeUpdate(update),
        )))
        .expect("sent");
    setup.model.pump_sessions();
    assert_eq!(
        setup
            .model
            .session_view("one")
            .expect("view")
            .mode_warning()
            .as_deref(),
        Some(text)
    );
    assert_eq!(mode_warning(&mut setup, "default"), None);
}

/// The mode a session starts in reaches the pane as the first update the client sends (see `agent_client.rs`):
/// one that approves by itself warns before any turn.
#[test]
fn a_session_that_starts_in_an_auto_approve_mode_warns_at_once() {
    let mut setup = with_agent(SETTINGS, "gemini");
    let warning = mode_warning(&mut setup, "yolo").expect("a warning");
    assert!(
        warning.starts_with("Gemini CLI is in `yolo` mode"),
        "{warning}"
    );
}
