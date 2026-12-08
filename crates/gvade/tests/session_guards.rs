//! The guards in the pane's approval policy (T8 done-when 4 and 5, Q-231): an ACP agent's request no deny rule
//! settled runs the workspace's `PreToolUse` hooks on their own thread before it is answered. A guard's deny denies
//! (also after an allow rule), its ask goes to the person with its name and reason, its allow never stands for a
//! rule; a hook that gives no answer is a notice; Claude Code runs its own hooks, so its sessions run none.

#[path = "../../gvade-core/tests/common/mod.rs"]
mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, SystemTime};

use common::*;
use gvade::model::Model;
use gvade::sessions::{AskReason, session_guards};
use gvade_core::agent::acp::{
    PermissionOption, PermissionOptionKind, RequestPermissionOutcome, RequestPermissionRequest,
    SessionId, ToolCallLocation, ToolCallUpdate, ToolCallUpdateFields, ToolKind,
};
use gvade_core::agent::permission::{PermissionDesk, PermissionPolicy};
use gvade_core::agent::{Agent, AgentError, AgentEvent};
use gvade_core::approval::RuleSet;
use gvade_core::git::GitCli;
use gvade_core::session::transcript::Entry;
use gvade_core::session::{LiveSession, SessionRecord, create_session};
use gvade_core::trust::TrustStore;
use gvade_core::workspace::Workspace;

/// How long a test waits for the guards' thread; only a broken wiring ever waits this long.
const PATIENCE: Duration = Duration::from_secs(30);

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
    desk: Arc<PermissionDesk>,
    worktree: PathBuf,
    /// Where the hook scripts and their markers live, outside the repo.
    scripts: PathBuf,
    _dir: tempfile::TempDir,
}

/// A session of `agent` whose root's `.claude/settings.json` allows `Edit(/src/**)`, denies `Edit(/secret/**)`
/// and runs `script` (a bash body, saved as `careful.sh`) for every `Edit`; `trust` reads the guards through
/// a trust store with nothing trusted.
fn with_guard(agent: &str, script: &str, trust: bool) -> Setup {
    let dir = scratch();
    let scripts = dir.path().join("scripts");
    fs::create_dir_all(&scripts).expect("scripts");
    let hook = scripts.join("careful.sh");
    fs::write(&hook, script).expect("hook");
    let root = repo(dir.path(), "project");
    let root = Workspace::open(&GitCli::default(), &root)
        .expect("opens")
        .root;
    // The hook's path goes into a JSON string and then through `bash -c`: written with `/` (Git Bash takes
    // `C:/x`) and single-quoted, it needs no JSON escape and bash keeps it whole; a Windows `\` would be a JSON
    // escape and, unquoted, eaten by bash.
    let hook = gvade_core::trust::slashes(&hook);
    assert!(!hook.contains(['\'', '"']), "a quote in {hook}");
    let settings = format!(
        r#"{{"permissions": {{"allow": ["Edit(/src/**)"], "deny": ["Edit(/secret/**)"]}},
        "hooks": {{"PreToolUse": [{{"matcher": "Edit", "hooks": [
            {{"type": "command", "command": "bash '{hook}'", "timeout": 60}}]}}]}}}}"#
    );
    fs::create_dir_all(root.join(".claude")).expect("folder");
    fs::write(root.join(".claude/settings.json"), settings).expect("settings");
    let config = dir.path().join("config");
    let mut model = Model::load(Arc::new(GitCli::default()), None);
    model.open(&root).expect("opens");
    let created = create_session(&GitCli::default(), &root, "work").expect("created");
    let (_sender, receiver) = mpsc::channel();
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
    let (rules_root, rules_worktree) = (root.clone(), worktree.clone());
    requests.set_rules(Arc::new(move || {
        Some(RuleSet::load(&rules_root, &config).with_worktree(&rules_worktree))
    }));
    let store = trust.then(|| TrustStore::at(dir.path().join("trust.json")));
    if let Some(guards) = session_guards(agent, &root, &worktree, "one", store) {
        requests.set_guards(guards);
    }
    let desk = Arc::new(PermissionDesk::new(requests.policy()));
    Setup {
        model,
        desk,
        worktree,
        scripts,
        _dir: dir,
    }
}

fn request(setup: &Setup, path: &str) -> RequestPermissionRequest {
    let fields = ToolCallUpdateFields::new()
        .kind(ToolKind::Edit)
        .title("Do it".to_owned())
        .locations(vec![ToolCallLocation::new(setup.worktree.join(path))]);
    RequestPermissionRequest::new(
        "s",
        ToolCallUpdate::new("t", fields),
        vec![
            PermissionOption::new("allow", "Allow", PermissionOptionKind::AllowOnce),
            PermissionOption::new("deny", "Deny", PermissionOptionKind::RejectOnce),
        ],
    )
}

/// The agent asks to edit `path` in the worktree.
fn ask(setup: &Setup, path: &str) -> Receiver<RequestPermissionOutcome> {
    let (sender, answers) = mpsc::channel();
    setup.desk.ask(&request(setup, path), move |outcome| {
        let _ = sender.send(outcome);
    });
    answers
}

fn answer(answers: &Receiver<RequestPermissionOutcome>) -> Option<String> {
    match answers.recv_timeout(PATIENCE).expect("answered") {
        RequestPermissionOutcome::Selected(chosen) => Some(chosen.option_id.to_string()),
        _ => None,
    }
}

/// The ADE's transcript lines once `done` holds for them (or [`PATIENCE`] ran out).
fn notes_when(setup: &mut Setup, done: impl Fn(&[String]) -> bool) -> Vec<String> {
    let start = std::time::Instant::now();
    loop {
        setup.model.pump_sessions();
        let lines: Vec<String> = setup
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
            .collect();
        if done(&lines) || start.elapsed() > PATIENCE {
            return lines;
        }
        thread::sleep(Duration::from_millis(20));
    }
}

/// What the box shows once a request reaches the person: its reason and its "Always".
fn shown(setup: &mut Setup) -> Option<(AskReason, Option<String>)> {
    let start = std::time::Instant::now();
    loop {
        setup.model.pump_sessions();
        let ask = setup.model.session_view("one").expect("view").permission;
        if let Some(ask) = ask {
            return Some((ask.reason, ask.always));
        }
        if start.elapsed() > PATIENCE {
            return None;
        }
        thread::sleep(Duration::from_millis(20));
    }
}

const DENY: &str = "echo 'not here' >&2\nexit 2\n";

fn decide(verdict: &str) -> String {
    format!(
        "echo '{{\"hookSpecificOutput\": {{\"hookEventName\": \"PreToolUse\", \"permissionDecision\": \"{verdict}\", \"permissionDecisionReason\": \"look first\"}}}}'\n"
    )
}

#[test]
fn a_guard_deny_wins_over_an_allow_rule() {
    let mut setup = with_guard("gemini", DENY, false);
    let answers = ask(&setup, "src/main.rs");
    assert_eq!(answer(&answers).as_deref(), Some("deny"));
    let notes = notes_when(&mut setup, |lines| !lines.is_empty());
    assert_eq!(notes, ["Denied by guard `careful.sh`: not here (Do it)"]);
}

#[test]
fn a_deny_rule_runs_no_guard() {
    let mut setup = with_guard("gemini", "touch \"$(dirname \"$0\")/ran\"\n", false);
    let answers = ask(&setup, "secret/key.txt");
    assert_eq!(answer(&answers).as_deref(), Some("deny"));
    assert_eq!(
        notes_when(&mut setup, |lines| !lines.is_empty()),
        ["Denied by `Edit(/secret/**)`: Do it"]
    );
    assert!(!setup.scripts.join("ran").exists(), "the guard did not run");
    // The same guard runs for a request the deny rule does not settle: the marker is the guard's.
    let answers = ask(&setup, "src/main.rs");
    assert_eq!(answer(&answers).as_deref(), Some("allow"));
    assert!(setup.scripts.join("ran").exists(), "the guard ran");
}

#[test]
fn a_guard_ask_reaches_the_person_with_its_reason_and_no_always() {
    let mut setup = with_guard("gemini", &decide("ask"), false);
    let answers = ask(&setup, "src/main.rs");
    assert_eq!(
        shown(&mut setup),
        Some((
            AskReason::GuardAsk {
                guard: "careful.sh".to_owned(),
                message: "look first".to_owned()
            },
            None
        ))
    );
    assert!(answers.try_recv().is_err(), "held for the person");
}

#[test]
fn a_guard_allow_does_not_allow_what_no_rule_allows() {
    let mut setup = with_guard("gemini", &decide("allow"), false);
    let answers = ask(&setup, "other/b.txt");
    assert_eq!(
        shown(&mut setup).map(|(reason, _)| reason),
        Some(AskReason::NoRule)
    );
    assert!(answers.try_recv().is_err(), "held for the person");
}

#[test]
fn guards_not_checked_send_an_allowed_request_to_the_person() {
    let mut setup = with_guard("gemini", "touch \"$(dirname \"$0\")/ran\"\n", true);
    let answers = ask(&setup, "src/main.rs");
    assert_eq!(
        shown(&mut setup).map(|(reason, _)| reason),
        Some(AskReason::NotChecked)
    );
    assert!(answers.try_recv().is_err(), "held for the person");
    assert!(
        !setup.scripts.join("ran").exists(),
        "an untrusted guard does not run"
    );
}

#[test]
fn a_hook_error_is_a_notice_and_the_rule_stands() {
    let mut setup = with_guard("gemini", "echo boom >&2\nexit 1\n", false);
    let answers = ask(&setup, "src/main.rs");
    assert_eq!(answer(&answers).as_deref(), Some("allow"));
    let notes = notes_when(&mut setup, |lines| lines.len() >= 2);
    assert!(
        notes.contains(&"Guard `careful.sh` failed with exit code 1: boom".to_owned()),
        "{notes:?}"
    );
    assert!(
        notes.contains(&"Allowed by `Edit(/src/**)`: Do it".to_owned()),
        "{notes:?}"
    );
}

#[test]
fn a_claude_session_runs_no_guard() {
    let mut setup = with_guard("claude", DENY, false);
    let answers = ask(&setup, "src/main.rs");
    assert_eq!(
        answer(&answers).as_deref(),
        Some("allow"),
        "Claude runs its own hooks"
    );
    assert_eq!(
        notes_when(&mut setup, |lines| !lines.is_empty()),
        ["Allowed by `Edit(/src/**)`: Do it"]
    );
}

#[test]
fn a_running_hook_does_not_hold_the_agents_reader() {
    // The hook waits until the test releases it (bounded by its own 60 s timeout).
    let script = "dir=$(dirname \"$0\")\nfor _ in $(seq 600); do [ -e \"$dir/release\" ] && break; sleep 0.1; done\necho 'not here' >&2\nexit 2\n";
    let setup = with_guard("gemini", script, false);
    let (sender, answers) = mpsc::channel();
    let (asked, returned) = mpsc::channel();
    let (desk, request) = (setup.desk.clone(), request(&setup, "src/main.rs"));
    thread::spawn(move || {
        desk.ask(&request, move |outcome| {
            let _ = sender.send(outcome);
        });
        let _ = asked.send(());
    });
    returned
        .recv_timeout(PATIENCE)
        .expect("the reader got its call back while the hook still runs");
    assert!(
        answers.try_recv().is_err(),
        "not answered before the hook ends"
    );
    fs::write(setup.scripts.join("release"), "").expect("release");
    match answers.recv_timeout(PATIENCE).expect("answered") {
        RequestPermissionOutcome::Selected(chosen) => {
            assert_eq!(chosen.option_id.to_string(), "deny")
        }
        other => panic!("{other:?}"),
    }
}
