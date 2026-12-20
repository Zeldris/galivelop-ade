//! The trust gate at session start (T8 done-when 10, Q-210): a workspace that is not trusted, or whose list changed,
//! opens the trust dialog and starts nothing until the person trusts it; headless, over real `git` in temporary
//! folders.

#[path = "../../gvade-core/tests/common/mod.rs"]
mod common;

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};

use common::*;
use gvade::model::{ExitRequest, Model, SharedGit, StartState};
use gvade::sessions::{
    Requests, StartRequest, TrustGate, TrustLine, gemini_system_settings, rules_loader_in,
};
use gvade::strings;
use gvade_core::agent::permission::{PermissionDesk, PermissionPolicy};
use gvade_core::agent::{Agent, AgentError, AgentEvent, acp};
use gvade_core::git::GitCli;
use gvade_core::state::StateFile;
use gvade_core::trust::{Change, Gate, TrustStore};
use gvade_core::workspace::Workspace;
use tempfile::TempDir;

struct Place {
    dir: TempDir,
    root: PathBuf,
    model: Model,
}

/// A repo with a `CLAUDE.md`, open in a model whose gate keeps its trust file in the scratch config folder.
fn place() -> Place {
    let dir = scratch();
    let root = repo(dir.path(), "project");
    let root = Workspace::open(&GitCli::default(), &root)
        .expect("opens")
        .root;
    fs::write(root.join("CLAUDE.md"), "be careful\n").expect("writes");
    let git: SharedGit = Arc::new(GitCli::default());
    let state_file = StateFile::at(dir.path().join("config").join("recent.json"));
    let mut model = Model::load(git, Some(state_file));
    settle(&mut model);
    model.open(&root).expect("opens");
    settle(&mut model);
    let home = dir.path().join("home");
    fs::create_dir_all(&home).expect("home");
    model.set_trust(TrustGate::Store(Arc::new(
        TrustStore::at(dir.path().join("config").join("trust.json")).with_home(home),
    )));
    Place { dir, root, model }
}

fn settle(model: &mut Model) {
    while model.has_jobs() {
        for job in model.take_jobs() {
            let outcome = std::thread::spawn(move || job.run()).join().expect("job");
            model.apply(outcome);
        }
    }
}

struct Fake {
    events: Option<Receiver<AgentEvent>>,
    _sender: Sender<AgentEvent>,
}

impl Agent for Fake {
    fn start_session(
        &mut self,
        _cwd: &Path,
        _policy: Arc<dyn PermissionPolicy>,
    ) -> Result<Receiver<AgentEvent>, AgentError> {
        self.events.take().ok_or(AgentError::AlreadyStarted)
    }
    fn session_id(&self) -> Option<acp::SessionId> {
        None
    }
    fn prompt(&mut self, _text: &str) -> Result<(), AgentError> {
        Ok(())
    }
    fn cancel(&mut self) -> Result<(), AgentError> {
        Ok(())
    }
    fn close(&mut self) -> Result<(), AgentError> {
        Ok(())
    }
}

fn request(root: &Path, name: &str) -> StartRequest {
    let (sender, receiver) = mpsc::channel();
    StartRequest {
        root: root.to_path_buf(),
        name: name.to_owned(),
        agent: "fake".to_owned(),
        make_agent: Box::new(move || {
            Box::new(Fake {
                events: Some(receiver),
                _sender: sender,
            })
        }),
        prompt: None,
    }
}

fn started(model: &Model, ticket: u64) -> bool {
    matches!(model.start_state(ticket), Some(StartState::Started(_)))
}

fn rows(place: &Place) -> usize {
    place.model.session_rows(&place.root).len()
}

fn line(path: &str, change: Option<Change>) -> TrustLine {
    TrustLine {
        path: path.to_owned(),
        change,
        notes: Vec::new(),
    }
}

/// Trusts the workspace through a first session, which keeps running.
fn trust_once(place: &mut Place) {
    let ticket = place.model.start_session(request(&place.root, "first"));
    settle(&mut place.model);
    place.model.trust_workspace();
    settle(&mut place.model);
    assert!(
        started(&place.model, ticket),
        "{:?}",
        place.model.start_state(ticket)
    );
}

#[test]
fn an_untrusted_workspace_opens_the_dialog_and_starts_nothing() {
    let mut place = place();
    let ticket = place.model.start_session(request(&place.root, "first"));
    settle(&mut place.model);
    let dialog = place
        .model
        .trust_dialog()
        .expect("the dialog is open")
        .clone();
    assert_eq!(rows(&place), 0);
    assert_eq!(place.model.start_state(ticket), Some(&StartState::Starting));
    assert!(!dialog.changed);
    let claude = dialog.agents.iter().find(|(agent, _)| agent == "claude");
    assert_eq!(
        claude.map(|(_, lines)| lines.clone()),
        Some(vec![line("CLAUDE.md", None)])
    );
    assert!(!place.dir.path().join("config").join("trust.json").exists());
}

#[test]
fn trusting_records_the_list_and_starts_the_session() {
    let mut place = place();
    trust_once(&mut place);
    assert!(place.model.trust_dialog().is_none());
    assert_eq!(rows(&place), 1);
    let stored = fs::read_to_string(place.dir.path().join("config").join("trust.json"))
        .expect("the trust file is written");
    assert!(stored.contains("CLAUDE.md"), "{stored}");
}

#[test]
fn a_trusted_unchanged_workspace_starts_without_asking() {
    let mut place = place();
    trust_once(&mut place);
    let ticket = place.model.start_session(request(&place.root, "second"));
    settle(&mut place.model);
    assert!(place.model.trust_dialog().is_none());
    assert!(
        started(&place.model, ticket),
        "{:?}",
        place.model.start_state(ticket)
    );
    assert_eq!(rows(&place), 2);
}

#[test]
fn a_changed_list_asks_again_with_each_change_marked_and_cancel_starts_nothing() {
    let mut place = place();
    fs::write(place.root.join("GEMINI.md"), "gemini\n").expect("writes");
    trust_once(&mut place);
    fs::write(place.root.join("CLAUDE.md"), "be bold\n").expect("writes");
    fs::write(place.root.join("AGENTS.md"), "agents\n").expect("writes");
    fs::remove_file(place.root.join("GEMINI.md")).expect("removes");
    let ticket = place.model.start_session(request(&place.root, "second"));
    settle(&mut place.model);
    let dialog = place.model.trust_dialog().expect("asks again").clone();
    assert!(dialog.changed);
    let of = |agent: &str| {
        dialog
            .agents
            .iter()
            .find(|(name, _)| name == agent)
            .map(|(_, lines)| lines.clone())
    };
    assert_eq!(
        of("claude"),
        Some(vec![line("CLAUDE.md", Some(Change::Changed))])
    );
    assert_eq!(
        of("codex"),
        Some(vec![line("AGENTS.md", Some(Change::New))])
    );
    assert_eq!(of("gemini"), None);
    assert_eq!(dialog.gone, vec!["GEMINI.md".to_owned()]);

    place.model.cancel_trust();
    settle(&mut place.model);
    assert!(place.model.trust_dialog().is_none());
    assert_eq!(
        place.model.start_state(ticket),
        Some(&StartState::Failed(strings::TRUST_CANCELLED().to_owned()))
    );
    // The first session still runs; no second one started, and its worktree is taken back.
    assert_eq!(rows(&place), 1);
    assert_taken_back(&place, "second");
}

/// The worktree and the branch of a start that did not pass the gate are gone.
fn assert_taken_back(place: &Place, name: &str) {
    let worktree = place.root.join(".claude").join("worktrees").join(name);
    assert!(!worktree.exists(), "{} is left", worktree.display());
    let branches = git(&place.root, &["branch", "--list", &format!("*{name}")]);
    assert_eq!(branches.trim(), "", "branches left: {branches}");
}

#[test]
fn exiting_with_the_dialog_open_takes_its_worktree_back_before_the_window_closes() {
    let mut place = place();
    let ticket = place.model.start_session(request(&place.root, "first"));
    settle(&mut place.model);
    assert!(place.model.trust_dialog().is_some());

    assert_eq!(place.model.request_exit(), ExitRequest::Exit);
    assert!(place.model.trust_dialog().is_none());
    assert!(!place.model.exit_ready(), "the worktree is still there");
    settle(&mut place.model);
    assert!(place.model.exit_ready());
    assert!(!started(&place.model, ticket));
    assert_eq!(rows(&place), 0);
    assert_taken_back(&place, "first");
}

#[test]
fn closing_the_workspace_with_the_dialog_open_takes_its_worktree_back() {
    let mut place = place();
    let ticket = place.model.start_session(request(&place.root, "first"));
    settle(&mut place.model);
    assert!(place.model.trust_dialog().is_some());

    let root = place.root.clone();
    place.model.close(&root);
    assert!(place.model.trust_dialog().is_none());
    settle(&mut place.model);
    assert!(!started(&place.model, ticket));
    assert_taken_back(&place, "first");
    // Trusting afterwards has nothing to start.
    place.model.trust_workspace();
    settle(&mut place.model);
    assert!(!place.dir.path().join("config").join("trust.json").exists());
}

#[test]
fn a_committed_file_deleted_in_the_workspace_is_listed_from_the_worktree() {
    let mut place = place();
    write(&place.root, ".claude/settings.json", "{\"hooks\": {}}\n");
    commit(&place.root, "a hook file");
    fs::remove_file(place.root.join(".claude").join("settings.json")).expect("removes");
    let ticket = place.model.start_session(request(&place.root, "first"));
    settle(&mut place.model);
    let dialog = place.model.trust_dialog().expect("asks").clone();
    let claude = dialog.agents.iter().find(|(agent, _)| agent == "claude");
    assert_eq!(
        claude.map(|(_, lines)| lines.clone()),
        Some(vec![line("CLAUDE.md", None)])
    );
    let in_worktree = dialog.worktree.iter().find(|(agent, _)| agent == "claude");
    assert_eq!(
        in_worktree.map(|(_, lines)| lines.clone()),
        Some(vec![
            line("CLAUDE.md", None),
            line(".claude/settings.json", None)
        ])
    );
    place.model.trust_workspace();
    settle(&mut place.model);
    assert!(
        started(&place.model, ticket),
        "{:?}",
        place.model.start_state(ticket)
    );
    // The same workspace and the same HEAD: a second session does not ask.
    let second = place.model.start_session(request(&place.root, "second"));
    settle(&mut place.model);
    assert!(place.model.trust_dialog().is_none());
    assert!(
        started(&place.model, second),
        "{:?}",
        place.model.start_state(second)
    );
}

#[test]
fn a_file_changed_while_the_dialog_is_open_asks_again() {
    let mut place = place();
    let ticket = place.model.start_session(request(&place.root, "first"));
    settle(&mut place.model);
    assert!(place.model.trust_dialog().is_some());
    fs::write(place.root.join("CLAUDE.md"), "changed under the dialog\n").expect("writes");
    place.model.trust_workspace();
    settle(&mut place.model);
    let dialog = place.model.trust_dialog().expect("asks again").clone();
    assert!(dialog.changed);
    let claude = dialog.agents.iter().find(|(agent, _)| agent == "claude");
    assert_eq!(
        claude.map(|(_, lines)| lines.clone()),
        Some(vec![line("CLAUDE.md", Some(Change::Changed))])
    );
    assert_eq!(place.model.start_state(ticket), Some(&StartState::Starting));
    assert_eq!(rows(&place), 0);
    place.model.trust_workspace();
    settle(&mut place.model);
    assert!(
        started(&place.model, ticket),
        "{:?}",
        place.model.start_state(ticket)
    );
}

/// A `TrustError` after the worktree is made (here the record's write) fails closed and takes the worktree back.
#[test]
fn a_trust_file_that_cannot_be_written_starts_nothing() {
    let mut place = place();
    // The trust file's folder is a file: the record cannot be written.
    let blocker = place.dir.path().join("blocker");
    fs::write(&blocker, "").expect("writes");
    place
        .model
        .set_trust(TrustGate::Store(Arc::new(TrustStore::at(
            blocker.join("trust.json"),
        ))));
    let ticket = place.model.start_session(request(&place.root, "first"));
    settle(&mut place.model);
    place.model.trust_workspace();
    settle(&mut place.model);
    let Some(StartState::Failed(reason)) = place.model.start_state(ticket).cloned() else {
        panic!("not refused: {:?}", place.model.start_state(ticket));
    };
    assert!(reason.contains("could not be written"), "{reason}");
    assert_eq!(rows(&place), 0);
    assert_taken_back(&place, "first");
}

#[test]
fn an_unavailable_gate_starts_nothing() {
    let mut place = place();
    place
        .model
        .set_trust(TrustGate::Unavailable(strings::TRUST_NO_HOME().to_owned()));
    let ticket = place.model.start_session(request(&place.root, "first"));
    settle(&mut place.model);
    assert_eq!(
        place.model.start_state(ticket),
        Some(&StartState::Failed(strings::TRUST_NO_HOME().to_owned()))
    );
    assert_eq!(rows(&place), 0);
}

#[test]
fn the_gemini_system_settings_path_follows_the_platform_and_the_env() {
    assert_eq!(
        gemini_system_settings("linux", None),
        PathBuf::from("/etc/gemini-cli/settings.json")
    );
    assert_eq!(
        gemini_system_settings("macos", None),
        PathBuf::from("/Library/Application Support/GeminiCli/settings.json")
    );
    assert_eq!(
        gemini_system_settings("windows", None),
        PathBuf::from(r"C:\ProgramData\gemini-cli\settings.json")
    );
    assert_eq!(
        gemini_system_settings("linux", Some(OsString::from("/opt/g.json"))),
        PathBuf::from("/opt/g.json")
    );
    assert_eq!(
        gemini_system_settings("macos", Some(OsString::new())),
        PathBuf::from("/Library/Application Support/GeminiCli/settings.json")
    );
}

/// A fake agent that keeps the policy it was started with, to ask it as the agent would.
struct Keeping {
    fake: Fake,
    policy: Arc<Mutex<Option<Arc<dyn PermissionPolicy>>>>,
}

impl Agent for Keeping {
    fn start_session(
        &mut self,
        cwd: &Path,
        policy: Arc<dyn PermissionPolicy>,
    ) -> Result<Receiver<AgentEvent>, AgentError> {
        *self.policy.lock().expect("lock") = Some(policy.clone());
        self.fake.start_session(cwd, policy)
    }
    fn session_id(&self) -> Option<acp::SessionId> {
        None
    }
    fn prompt(&mut self, _text: &str) -> Result<(), AgentError> {
        Ok(())
    }
    fn cancel(&mut self) -> Result<(), AgentError> {
        Ok(())
    }
    fn close(&mut self) -> Result<(), AgentError> {
        Ok(())
    }
}

/// Asks `policy` to run `command` in a shell; the chosen option arrives on the receiver when the rules settle it.
fn ask_bash(policy: Arc<dyn PermissionPolicy>, command: &str) -> Receiver<String> {
    let mut input = acp::Meta::new();
    input.insert("command".to_owned(), command.into());
    let mut holder = acp::Meta::new();
    holder.insert(String::new(), input.into());
    let fields = acp::ToolCallUpdateFields::new()
        .kind(acp::ToolKind::Execute)
        .title("Run it".to_owned())
        .raw_input(holder.remove("").expect("value"));
    let options = vec![
        acp::PermissionOption::new("allow", "Allow", acp::PermissionOptionKind::AllowOnce),
        acp::PermissionOption::new("deny", "Deny", acp::PermissionOptionKind::RejectOnce),
    ];
    let request =
        acp::RequestPermissionRequest::new("s", acp::ToolCallUpdate::new("t", fields), options);
    let (sender, answers) = mpsc::channel();
    PermissionDesk::new(policy).ask(&request, move |outcome| {
        if let acp::RequestPermissionOutcome::Selected(chosen) = outcome {
            let _ = sender.send(chosen.option_id.to_string());
        }
    });
    answers
}

/// T8 E3 (Q-232): a session that passed the gate does not read a root settings file changed since it was trusted:
/// its allow rule is not applied and the session tells "(not checked)".
#[test]
fn a_root_settings_file_changed_after_trust_is_not_checked_in_the_session() {
    let mut place = place();
    let settings = place.root.join(".claude").join("settings.json");
    fs::create_dir_all(settings.parent().expect("folder")).expect("folder");
    fs::write(&settings, r#"{"permissions": {"allow": ["Bash(ls *)"]}}"#).expect("writes");
    let kept = Arc::new(Mutex::new(None));
    let mut start = request(&place.root, "kept");
    let (sender, receiver) = mpsc::channel();
    let policy = kept.clone();
    start.make_agent = Box::new(move || {
        Box::new(Keeping {
            fake: Fake {
                events: Some(receiver),
                _sender: sender,
            },
            policy,
        })
    });
    let ticket = place.model.start_session(start);
    settle(&mut place.model);
    place.model.trust_workspace();
    settle(&mut place.model);
    assert!(
        started(&place.model, ticket),
        "{:?}",
        place.model.start_state(ticket)
    );
    let policy = kept
        .lock()
        .expect("lock")
        .clone()
        .expect("the agent got a policy");

    fs::write(&settings, r#"{"permissions": {"allow": ["Bash(rm *)"]}}"#).expect("writes");
    let answers = ask_bash(policy, "rm x");
    place.model.pump_sessions();
    assert!(
        answers.try_recv().is_err(),
        "the changed file's allow rule must not answer"
    );
    assert!(
        place
            .model
            .notices()
            .iter()
            .any(|notice| notice.contains("settings.json") && notice.contains("(not checked)")),
        "{:?}",
        place.model.notices()
    );
}

/// Review of E3: a file edited, reverted and edited again is told "not checked" again, not once per session.
#[test]
fn a_not_checked_notice_is_told_again_after_the_file_was_clean() {
    let dir = scratch();
    let root = repo(dir.path(), "project");
    let root = Workspace::open(&GitCli::default(), &root)
        .expect("opens")
        .root;
    let settings = root.join(".claude").join("settings.json");
    fs::create_dir_all(settings.parent().expect("folder")).expect("folder");
    let trusted = r#"{"permissions": {"allow": ["Bash(ls *)"]}}"#;
    let edited = r#"{"permissions": {"allow": ["Bash(rm *)"]}}"#;
    fs::write(&settings, trusted).expect("writes");
    let store = TrustStore::at(dir.path().join("trust.json"));
    if let Gate::Ask(shown) = store.gate(&root).expect("gate") {
        store.record(&shown).expect("records");
    }
    let requests = Requests::default();
    requests.set_rules(rules_loader_in(
        Some(dir.path().join("config")),
        &root,
        &root,
        Some(store),
    ));
    let told = |content: &str| {
        fs::write(&settings, content).expect("writes");
        let _ = ask_bash(requests.policy(), "ls a");
        requests
            .take_notices()
            .iter()
            .filter(|notice| notice.contains("(not checked)"))
            .count()
    };
    assert_eq!(told(edited), 1);
    assert_eq!(told(edited), 0, "told once while it lasts");
    assert_eq!(told(trusted), 0);
    assert_eq!(told(edited), 1, "told again after it was clean");
}
