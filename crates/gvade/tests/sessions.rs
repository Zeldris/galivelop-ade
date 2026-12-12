//! The sessions in the interface (T7 done-when 12 and the wiring of chunk C): ended on start, started off the UI
//! thread, listed in the sidebar and counted in the window title; headless, over real `git` in temporary folders.
#![cfg_attr(not(unix), allow(dead_code, unused_imports))]

#[path = "../../gvade-core/tests/common/mod.rs"]
mod common;

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};

use common::*;
use freya::prelude::*;
use freya_testing::prelude::*;
use gvade::model::{Model, SharedGit, StartState};
use gvade::sessions::{Shown, StartRequest};
use gvade::strings;
use gvade::views::sidebar::Sidebar;
use gvade_core::agent::permission::PermissionPolicy;
use gvade_core::agent::{Agent, AgentError, AgentEvent, acp};
use gvade_core::git::GitCli;
use gvade_core::session::lock::{lock_reason, lock_worktree, locked_worktrees};
use gvade_core::session::{SessionRecord, SessionState};
use gvade_core::state::{AppState, StateFile};
use gvade_core::tokens::OSCURO;
use gvade_core::workspace::Workspace;
use tempfile::TempDir;

fn git_cli() -> SharedGit {
    Arc::new(GitCli::default())
}

struct Place {
    dir: TempDir,
    state_file: StateFile,
}

fn place() -> Place {
    let dir = scratch();
    let state_file = StateFile::at(dir.path().join("config").join("recent.json"));
    Place { dir, state_file }
}

impl Place {
    fn repo(&self, name: &str) -> PathBuf {
        let root = repo(self.dir.path(), name);
        Workspace::open(&GitCli::default(), &root)
            .expect("opens")
            .root
    }
}

/// Runs every queued job on a thread of its own, as the interface does, until none is left.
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
    prompts: Sender<String>,
    _heard: Receiver<String>,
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
    fn prompt(&mut self, text: &str) -> Result<(), AgentError> {
        self.prompts.send(text.to_owned()).expect("listening");
        Ok(())
    }
    fn cancel(&mut self) -> Result<(), AgentError> {
        Ok(())
    }
    fn close(&mut self) -> Result<(), AgentError> {
        Ok(())
    }
}

fn request(root: &Path, name: &str, prompt: Option<&str>) -> StartRequest {
    let (sender, receiver) = mpsc::channel();
    let (prompts, heard) = mpsc::channel();
    StartRequest {
        root: root.to_path_buf(),
        name: name.to_owned(),
        agent: "fake".to_owned(),
        make_agent: Box::new(move || {
            Box::new(Fake {
                events: Some(receiver),
                prompts,
                _heard: heard,
                _sender: sender,
            })
        }),
        prompt: prompt.map(str::to_owned),
    }
}

fn record(root: &Path, name: &str, id: &str, state: Option<SessionState>) -> SessionRecord {
    SessionRecord {
        id: id.to_owned(),
        name: name.to_owned(),
        agent: "fake".to_owned(),
        workspace_root: root.to_path_buf(),
        worktree: root.join(".claude").join("worktrees").join(name),
        branch: format!("claude/{name}"),
        base_commit: "0".repeat(40),
        base_branch: None,
        created: std::time::UNIX_EPOCH,
        ended: None,
        state,
        agent_session_id: None,
    }
}

fn save_state(place: &Place, root: &Path, records: Vec<SessionRecord>) {
    let mut state = AppState::default();
    state.open_workspace(root.to_path_buf());
    for one in records {
        state.add_session(one);
    }
    place.state_file.save(&state).expect("saved");
}

#[test]
fn a_session_left_unfinished_is_ended_when_the_app_starts() {
    let place = place();
    let root = place.repo("project");
    save_state(
        &place,
        &root,
        vec![record(&root, "one", "s-1", Some(SessionState::Working))],
    );
    let mut model = Model::load(git_cli(), Some(place.state_file.clone()));
    settle(&mut model);
    let rows = model.session_rows(&root);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].shown, Shown::Ended);
    assert_eq!(model.running_sessions(&root), 0);
    // The file says so too, not only the model.
    let saved = place.state_file.load().expect("loads").state;
    assert!(saved.session("s-1").expect("kept").ended.is_some());
}

/// A process that runs for a while: another gvade, as far as the lock can tell.
fn other_process() -> Child {
    #[cfg(windows)]
    let (program, args) = ("ping", ["-n", "60", "127.0.0.1"]);
    #[cfg(not(windows))]
    let (program, args) = ("sleep", ["60", ""]);
    let mut command = Command::new(program);
    command.args(args.iter().filter(|arg| !arg.is_empty()));
    command
        .stdout(Stdio::null())
        .spawn()
        .expect("a process to stand for another gvade")
}

#[test]
fn a_session_locked_by_another_running_gvade_is_left_alone() {
    let place = place();
    let root = place.repo("project");
    let git = GitCli::default();
    let created = gvade_core::session::create_session(&git, &root, "theirs").expect("created");
    let mut other = other_process();
    lock_worktree(&git, &root, &created.worktree, other.id(), "s-theirs").expect("locked");
    assert_eq!(locked_worktrees(&git, &root).expect("lists").len(), 1);
    let mut theirs = record(&root, "theirs", "s-theirs", Some(SessionState::Working));
    theirs.worktree = created.worktree.clone();
    // Made after the other gvade started, as a session is.
    theirs.created = std::time::SystemTime::now();
    let gone = record(&root, "gone", "s-gone", Some(SessionState::Working));
    save_state(&place, &root, vec![theirs, gone]);

    let model = Model::load(git_cli(), Some(place.state_file.clone()));
    let shown: Vec<_> = model.session_rows(&root).iter().map(|r| r.shown).collect();
    let _ = other.kill();
    let _ = other.wait();
    assert_eq!(shown, vec![Shown::Working, Shown::Ended]);
}

/// A pid that a live but unrelated process has (it began after the session was made) must not keep the session.
#[test]
fn a_lock_whose_pid_was_reused_by_an_unrelated_process_does_not_keep_the_session() {
    let place = place();
    let root = place.repo("project");
    let git = GitCli::default();
    let created = gvade_core::session::create_session(&git, &root, "stale").expect("created");
    let mut unrelated = other_process();
    lock_worktree(&git, &root, &created.worktree, unrelated.id(), "s-stale").expect("locked");
    let mut stale = record(&root, "stale", "s-stale", Some(SessionState::Working));
    stale.worktree = created.worktree.clone();
    // The session is older than that process.
    stale.created = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
    save_state(&place, &root, vec![stale]);

    let model = Model::load(git_cli(), Some(place.state_file.clone()));
    let shown: Vec<_> = model.session_rows(&root).iter().map(|r| r.shown).collect();
    let _ = unrelated.kill();
    let _ = unrelated.wait();
    assert_eq!(shown, vec![Shown::Ended]);
}

#[test]
fn a_session_starts_off_the_ui_thread_with_its_worktree_locked_and_recorded() {
    let place = place();
    let root = place.repo("project");
    let mut model = Model::load(git_cli(), Some(place.state_file.clone()));
    settle(&mut model);
    model.open(&root).expect("opens");
    settle(&mut model);
    let ticket = model.start_session(request(&root, "first", None));
    // Nothing blocked: the session is not there until its job has run.
    assert_eq!(model.start_state(ticket), Some(&StartState::Starting));
    assert!(model.session_rows(&root).is_empty());
    assert!(model.has_jobs());
    settle(&mut model);
    let Some(StartState::Started(id)) = model.start_state(ticket).cloned() else {
        panic!("not started: {:?}", model.start_state(ticket));
    };
    let rows = model.session_rows(&root);
    assert_eq!(
        (rows[0].id.as_str(), rows[0].shown),
        (id.as_str(), Shown::Idle)
    );
    let locks = locked_worktrees(&GitCli::default(), &root).expect("lists");
    let reason = locks[0].reason.clone().expect("a reason");
    assert_eq!(reason, lock_reason(std::process::id(), &id));
    let saved = place.state_file.load().expect("loads").state;
    assert!(saved.session(&id).is_some());
}

#[test]
fn a_refused_name_comes_back_with_its_reason() {
    let place = place();
    let root = place.repo("project");
    let mut model = Model::load(git_cli(), None);
    model.open(&root).expect("opens");
    settle(&mut model);
    let ticket = model.start_session(request(&root, "bad name", None));
    settle(&mut model);
    let Some(StartState::Failed(reason)) = model.start_state(ticket) else {
        panic!("not refused");
    };
    assert!(!reason.is_empty());
    assert!(model.session_rows(&root).is_empty());
}

#[test]
fn the_first_prompt_makes_the_session_work() {
    let place = place();
    let root = place.repo("project");
    let mut model = Model::load(git_cli(), None);
    model.open(&root).expect("opens");
    settle(&mut model);
    model.start_session(request(&root, "busy", Some("hello")));
    settle(&mut model);
    assert_eq!(model.session_rows(&root)[0].shown, Shown::Working);
}

#[test]
fn the_title_counts_the_sessions_that_need_input() {
    assert_eq!(strings::window_title("App", 0), "App");
    assert_eq!(strings::window_title("App", 3), "(3) App");
    let place = place();
    let model = Model::load(git_cli(), Some(place.state_file.clone()));
    assert_eq!(model.needing_input(), 0);
    assert_eq!(model.window_title(), gvade_core::app_name());
}

#[test]
fn each_state_has_its_icon_and_colour() {
    let working = record(Path::new("/r"), "a", "1", Some(SessionState::Working));
    let waiting = record(Path::new("/r"), "a", "2", Some(SessionState::NeedsInput));
    let idle = record(Path::new("/r"), "a", "3", Some(SessionState::Idle));
    let mut ended = record(Path::new("/r"), "a", "4", Some(SessionState::Idle));
    ended.ended = Some(std::time::UNIX_EPOCH);
    let mut failed = record(Path::new("/r"), "a", "5", Some(SessionState::Failed));
    failed.ended = Some(std::time::UNIX_EPOCH);
    let all = [&working, &waiting, &idle, &ended, &failed].map(Shown::of);
    assert_eq!(
        all.map(Shown::glyph),
        [
            Some("\u{25cf}"),
            Some("\u{25ec}"),
            Some("\u{2713}"),
            None,
            Some("\u{2717}")
        ]
    );
    assert_eq!(
        all.map(Shown::color),
        [
            OSCURO.estado.trabajando,
            OSCURO.estado.esperando,
            OSCURO.estado.hecho,
            OSCURO.estado.cancelado,
            OSCURO.estado.fallido
        ]
    );
    assert_eq!(all.map(Shown::running), [true, true, true, false, false]);
}

fn has_text(runner: &TestingRunner, wanted: &str) -> bool {
    runner
        .find(|_, element| Label::try_downcast(element).filter(|label| label.text == wanted))
        .is_some()
}

#[test]
fn the_sidebar_lists_sessions_under_their_workspace_with_the_running_count() {
    let place = place();
    let root = place.repo("project");
    let mut model = Model::load(git_cli(), None);
    model.open(&root).expect("opens");
    settle(&mut model);
    model.start_session(request(&root, "alpha", Some("go")));
    model.start_session(request(&root, "beta", None));
    settle(&mut model);
    let model = std::cell::RefCell::new(Some(model));
    let (mut runner, ()) = TestingRunner::new(
        move || {
            let taken = model.borrow_mut().take();
            let shared = use_state(|| taken.expect("the model is taken once"));
            use_provide_context(move || shared);
            rect()
                .width(Size::px(300.))
                .height(Size::px(600.))
                .child(Sidebar { folded: false })
        },
        (1280., 800.).into(),
        |_| {},
        1.,
    );
    runner.sync_and_update();
    runner.sync_and_update();
    assert!(has_text(&runner, "alpha"), "no row for alpha");
    assert!(has_text(&runner, "beta"), "no row for beta");
    let glyph = |wanted: &str, ink: Color| {
        runner
            .find(|_, element| {
                Label::try_downcast(element).filter(|label| {
                    label.text == wanted && label.text_style_data.color == Some(ink.into())
                })
            })
            .is_some()
    };
    let ink = |c: gvade_core::tokens::Rgba| Color::from_argb(c.a, c.r, c.g, c.b);
    assert!(
        glyph("\u{25cf}", ink(OSCURO.estado.trabajando)),
        "alpha works"
    );
    assert!(glyph("\u{2713}", ink(OSCURO.estado.hecho)), "beta is idle");
    let count = strings::running_sessions(2);
    assert!(
        runner
            .find(|_, element| Label::try_downcast(element)
                .filter(|label| label.text.contains(&count)))
            .is_some(),
        "no running count"
    );
}
