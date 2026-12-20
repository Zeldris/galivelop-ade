//! The new-session dialog (T7 done-when 13): headless, over real `git` in temporary folders. The agents offered are
//! a program that does not exist, so a start that gets past the name fails at the agent, which the dialog says.

#[path = "../../gvade-core/tests/common/mod.rs"]
mod common;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use common::*;
use freya::prelude::*;
use freya_testing::prelude::*;
use gvade::model::{Model, SharedGit};
use gvade::strings;
use gvade::views::dialog::FolderPicker;
use gvade_core::agent::offered::{Offered, offered_with};
use gvade_core::git::GitCli;
use gvade_core::state::StateFile;
use gvade_core::workspace::Workspace;
use tempfile::TempDir;

fn git_cli() -> SharedGit {
    Arc::new(GitCli::default())
}

fn missing_agents() -> Vec<Offered> {
    offered_with(|program| Some(PathBuf::from("/no/such/dir").join(program)))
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
    /// A repository left open and active in the state file.
    fn open(&self, name: &str) -> PathBuf {
        let root = repo(self.dir.path(), name);
        let root = Workspace::open(&GitCli::default(), &root)
            .expect("opens")
            .root;
        let mut model = Model::load(git_cli(), Some(self.state_file.clone()));
        model.open(&root).expect("opens");
        root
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

/// A model with the workspace open and the agents that are not there.
fn loaded(root: &Path) -> Model {
    let mut model = Model::load(git_cli(), None);
    model.set_agents(missing_agents());
    model.open(root).expect("opens");
    settle(&mut model);
    model
}

#[test]
fn the_dialog_shows_the_suggested_name_the_base_and_the_notices_of_creation() {
    let place = place();
    let root = place.open("project");
    write(&root, "loose.txt", "not committed");
    git(&root, &["config", "core.hooksPath", "/elsewhere/hooks"]);
    let mut model = loaded(&root);
    model.open_new_session(&root);
    settle(&mut model);
    let dialog = model.new_session().expect("open");
    let short = git(&root, &["rev-parse", "--short=7", "HEAD"]);
    assert_eq!(dialog.suggested, "s1");
    assert!(dialog.base.contains(short.trim()), "base: {}", dialog.base);
    let notices = dialog.notices.join("\n");
    assert!(notices.contains("uncommitted changes"), "{notices}");
    assert!(notices.contains("/elsewhere/hooks"), "{notices}");
    assert_eq!(dialog.agents.len(), missing_agents().len());
}

#[test]
fn a_refused_name_says_why_and_leaves_the_dialog_open() {
    let place = place();
    let root = place.open("project");
    let mut model = loaded(&root);
    model.open_new_session(&root);
    settle(&mut model);
    model.submit_new_session("bad name?", "claude", "");
    assert!(model.new_session().expect("open").starting());
    settle(&mut model);
    let dialog = model.new_session().expect("still open");
    assert!(!dialog.starting());
    let reason = dialog.error.as_deref().expect("a reason");
    assert!(reason.contains("cannot be a folder name"), "{reason}");
}

#[test]
fn a_start_that_fails_at_the_agent_says_so_and_does_not_block() {
    let place = place();
    let root = place.open("project");
    let mut model = loaded(&root);
    model.open_new_session(&root);
    settle(&mut model);
    model.submit_new_session("fine", "claude", "hello");
    // Asked, not answered: the job has not run.
    assert!(model.new_session().expect("open").starting());
    assert!(model.has_jobs());
    settle(&mut model);
    let reason = model
        .new_session()
        .and_then(|dialog| dialog.error.clone())
        .expect("a reason");
    assert!(reason.contains("agent did not start"), "{reason}");
}

#[test]
fn the_dialog_opens_at_once_and_waits_for_its_preview_off_the_ui_thread() {
    let place = place();
    let root = place.open("project");
    let mut model = loaded(&root);
    model.open_new_session(&root);
    let dialog = model.new_session().expect("open at once");
    assert!(dialog.pending(), "the preview is a job");
    assert!(model.has_jobs());
    // Create waits for the preview.
    model.submit_new_session("fine", "claude", "");
    assert!(!model.new_session().expect("open").starting());
    settle(&mut model);
    let dialog = model.new_session().expect("open");
    assert!(!dialog.pending());
    assert_eq!(dialog.suggested, "s1");
    assert!(!dialog.base.is_empty());
}

#[test]
fn escape_while_starting_keeps_the_dialog_for_the_failure() {
    let place = place();
    let root = place.open("project");
    let mut model = loaded(&root);
    model.open_new_session(&root);
    settle(&mut model);
    model.submit_new_session("fine", "claude", "");
    model.close_new_session();
    assert!(model.new_session().is_some(), "closed while starting");
    settle(&mut model);
    let reason = model.new_session().and_then(|d| d.error.clone());
    assert!(reason.is_some_and(|r| r.contains("agent did not start")));
}

#[test]
fn a_failure_with_the_dialog_gone_is_a_notice() {
    let place = place();
    let root = place.open("project");
    let mut model = loaded(&root);
    model.open_new_session(&root);
    settle(&mut model);
    model.submit_new_session("fine", "claude", "");
    model.close(&root);
    assert!(model.new_session().is_none());
    settle(&mut model);
    let notices = model.notices().join("\n");
    assert!(notices.contains("agent did not start"), "{notices}");
}

#[test]
fn the_dialog_does_not_outlive_its_workspace() {
    let place = place();
    let root = place.open("project");
    let other = place.open("other");
    let mut model = loaded(&root);
    model.open(&other).expect("opens");
    settle(&mut model);
    model.switch(&root);
    model.open_new_session(&root);
    model.switch(&other);
    assert!(model.new_session().is_none(), "kept on another workspace");
    model.open_new_session(&other);
    model.activate_next();
    assert!(model.new_session().is_none(), "kept after Ctrl+Tab");
    model.switch(&other);
    model.open_new_session(&other);
    model.close(&other);
    assert!(model.new_session().is_none(), "kept for a closed workspace");
    model.switch(&root);
    model.open_new_session(&root);
    assert!(model.new_session().is_some(), "Ctrl+N blocked");
}

#[test]
fn a_workspace_that_is_not_ready_opens_no_dialog() {
    let mut model = Model::load(git_cli(), None);
    model.open_new_session(Path::new("/not/open"));
    assert!(model.new_session().is_none());
}

struct Window {
    runner: TestingRunner,
}

fn start(place: &Place) -> Window {
    let state_file = place.state_file.clone();
    let app = gvade::app_offering(
        git_cli(),
        Some(state_file),
        FolderPicker::new(|_| Box::pin(std::future::ready(None))),
        missing_agents(),
    );
    let (mut runner, ()) = TestingRunner::new(app, (1280., 800.).into(), |_| {}, 1.);
    runner.sync_and_update();
    let mut window = Window { runner };
    window.settle();
    window
}

impl Window {
    fn settle(&mut self) {
        self.runner
            .poll(Duration::from_millis(5), Duration::from_millis(100));
        self.runner.sync_and_update();
    }

    fn wait(&mut self, what: &str, done: impl Fn(&Self) -> bool) {
        let started = Instant::now();
        while !done(self) {
            assert!(
                started.elapsed() < Duration::from_secs(10),
                "timed out waiting for {what}"
            );
            self.runner.poll_n(Duration::from_millis(5), 1);
        }
        self.runner.sync_and_update();
    }

    fn named(&self, name: &str) -> Vec<(f64, f64)> {
        self.runner.find_many(|node, element| {
            (element.accessibility().builder.label() == Some(name)).then(|| {
                let area = node.layout().area;
                (
                    f64::from((area.min_x() + area.max_x()) / 2.),
                    f64::from((area.min_y() + area.max_y()) / 2.),
                )
            })
        })
    }

    fn has(&self, name: &str) -> bool {
        !self.named(name).is_empty()
    }

    fn shows(&self, text: &str) -> bool {
        self.shows_where(|shown| shown.contains(text))
    }

    fn shows_where(&self, wanted: impl Fn(&str) -> bool) -> bool {
        self.runner
            .find(|_, element| Label::try_downcast(element).filter(|label| wanted(&label.text)))
            .is_some()
    }

    fn press(&mut self, key: Key, modifiers: Modifiers) {
        self.runner.send_event(PlatformEvent::Keyboard {
            name: KeyboardEventName::KeyDown,
            key,
            code: Code::Unidentified,
            modifiers,
        });
        self.runner.sync_and_update();
        self.settle();
    }

    fn key(&mut self, key: NamedKey) {
        self.press(Key::Named(key), Modifiers::default());
    }

    fn click(&mut self, name: &str) {
        self.wait(name, |window| window.has(name));
        let at = self.named(name)[0];
        self.runner.move_cursor(at);
        self.runner.click_cursor(at);
        self.settle();
    }
}

fn opened_on(place: &Place) -> Window {
    let mut window = start(place);
    window.wait("the workspace", |window| window.has(strings::FILE_VIEW()));
    window
}

#[test]
fn the_sidebar_entry_opens_the_dialog_and_cancel_and_escape_close_it() {
    let place = place();
    place.open("project");
    let mut window = opened_on(&place);
    window.click(&strings::new_session_in("project"));
    assert!(window.has(strings::NEW_SESSION_DIALOG()), "no dialog");
    assert!(window.shows(&strings::session_base("")), "no base line");
    window.click(strings::CANCEL());
    assert!(!window.has(strings::NEW_SESSION_DIALOG()));
    window.click(&strings::new_session_in("project"));
    assert!(window.has(strings::NEW_SESSION_DIALOG()));
    window.key(NamedKey::Escape);
    assert!(!window.has(strings::NEW_SESSION_DIALOG()));
}

#[test]
fn control_n_opens_the_dialog() {
    let place = place();
    place.open("project");
    let mut window = opened_on(&place);
    // The shortcut acts once the workspace's sessions are loaded, which the sidebar's button shows.
    let ready = strings::new_session_in("project");
    window.wait("the sessions", |window| window.has(&ready));
    window.press(Key::Character("n".into()), Modifiers::ctrl_or_meta());
    assert!(window.has(strings::NEW_SESSION_DIALOG()));
}

#[test]
fn enter_on_a_bad_name_shows_why_in_the_dialog() {
    let place = place();
    place.open("project");
    let mut window = opened_on(&place);
    window.click(&strings::new_session_in("project"));
    // Create waits for the preview (slow on Windows): type once the base is shown.
    let empty = strings::session_base("");
    window.wait("the preview", |window| {
        window.shows_where(|shown| shown.starts_with(&empty) && shown.len() > empty.len())
    });
    window.click(strings::SESSION_NAME_FIELD());
    window.press(Key::Character("?".into()), Modifiers::default());
    window.key(NamedKey::Enter);
    window.wait("the reason", |window| {
        window.shows("cannot be a folder name")
    });
    assert!(
        window.has(strings::NEW_SESSION_DIALOG()),
        "closed on a refusal"
    );
}
