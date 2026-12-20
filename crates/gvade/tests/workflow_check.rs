//! Run check in the workflow band (T11 done-when 16 and 10), headless, over real `git` and the real `check.sh`.

// The workflow's check.sh and its lock are POSIX: on Windows the lock cannot be created (CI run on 6e5cde2), so this file
// runs on unix only and the Windows run is pending (docs/records/pending.md).
#![cfg(unix)]

// The same repositories as the core's tests.
#[path = "../../gvade-core/tests/common/mod.rs"]
mod common;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gvade_core::git::check::{another_check, run_check};
use gvade_core::interpreters::Lookup;
use gvade_core::job::{JobEvent, Jobs};

use common::*;
use freya_testing::prelude::*;
use gvade::model::{Model, SharedGit};
use gvade::sessions::TrustGate;
use gvade::strings;
use gvade::views::dialog::FolderPicker;
use gvade_core::git::GitCli;
use gvade_core::state::StateFile;
use gvade_core::trust::{GitGate, TrustStore};
use gvade_core::workspace::Workspace;
use tempfile::TempDir;

fn git_cli() -> SharedGit {
    Arc::new(GitCli::default())
}

/// A repository open in the state file of one test.
struct Place {
    _dir: TempDir,
    root: PathBuf,
    state_file: StateFile,
    store: Arc<TrustStore>,
}

fn place() -> Place {
    let dir = scratch();
    let root = repo(dir.path(), "alpha");
    let root = Workspace::open(&GitCli::default(), &root)
        .expect("opens")
        .root;
    let state_file = StateFile::at(dir.path().join("config").join("recent.json"));
    let mut model = Model::load(git_cli(), Some(state_file.clone()));
    model.open(&root).expect("opens");
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).expect("home");
    let store =
        Arc::new(TrustStore::at(dir.path().join("config").join("trust.json")).with_home(home));
    Place {
        _dir: dir,
        root,
        state_file,
        store,
    }
}

impl Place {
    fn trust(&self) {
        match self.store.git_gate(&self.root).expect("the gate") {
            GitGate::Ask(shown) => self.store.record(&shown).expect("records"),
            GitGate::Trusted(_) => {}
        }
    }
}

struct Window {
    runner: TestingRunner,
}

fn start(place: &Place) -> Window {
    start_with(place, "0 changes")
}

/// The app over `place`, run until a label holds `first`.
fn start_with(place: &Place, first: &str) -> Window {
    start_sized(place, first, (1280., 800.))
}

/// The same, in a window of `size`.
fn start_sized(place: &Place, first: &str, size: (f32, f32)) -> Window {
    start_scaled(place, first, size, 1.)
}

fn start_scaled(place: &Place, first: &str, size: (f32, f32), scale: f32) -> Window {
    let app = gvade::app_trusting(
        git_cli(),
        Some(place.state_file.clone()),
        FolderPicker::new(|_| Box::pin(async { None })),
        TrustGate::Store(place.store.clone()),
    );
    let (mut runner, ()) = TestingRunner::new(
        app,
        (size.0 * scale, size.1 * scale).into(),
        |_| {},
        f64::from(scale),
    );
    runner.sync_and_update();
    runner.sync_and_update();
    let mut window = Window { runner };
    window.wait(first);
    window
}

impl Window {
    /// The first label that holds `part`.
    fn holding(&self, part: &str) -> Option<String> {
        self.runner
            .find_many(|_, element| {
                Label::try_downcast(element)
                    .filter(|label| label.text.contains(part))
                    .map(|label| label.text.to_string())
            })
            .into_iter()
            .next()
    }

    /// Runs the interface until a label holds `part`, for at most a minute: a loaded machine is slow.
    fn wait(&mut self, part: &str) -> String {
        let started = Instant::now();
        loop {
            if let Some(found) = self.holding(part) {
                self.runner.sync_and_update();
                return found;
            }
            assert!(
                started.elapsed() < Duration::from_secs(60),
                "timed out waiting for {part:?}"
            );
            self.runner.poll_n(Duration::from_millis(5), 1);
        }
    }

    fn settle(&mut self) {
        self.runner
            .poll(Duration::from_millis(5), Duration::from_millis(100));
        self.runner.sync_and_update();
    }

    /// Clicks the one element named `name` for assistive technology.
    fn press(&mut self, name: &str) {
        let found = self.runner.find_many(|node, element| {
            (element.accessibility().builder.label() == Some(name)).then(|| {
                let area = node.layout().area;
                (
                    f64::from((area.min_x() + area.max_x()) / 2.),
                    f64::from((area.min_y() + area.max_y()) / 2.),
                )
            })
        });
        assert_eq!(found.len(), 1, "{name:?}: {found:?}");
        self.runner.move_cursor(found[0]);
        self.runner.click_cursor(found[0]);
        self.settle();
    }
}

/// The bounds of the element named `name`, in logical pixels, if there is one.
fn bounds(window: &Window, scale: f32, name: &str) -> Option<(f32, f32, f32, f32)> {
    window
        .runner
        .find_many(|node, element| {
            (element.accessibility().builder.label() == Some(name)).then(|| {
                let area = node.layout().area;
                (
                    area.min_x() / scale,
                    area.min_y() / scale,
                    area.max_x() / scale,
                    area.max_y() / scale,
                )
            })
        })
        .into_iter()
        .next()
}

fn present(window: &Window, name: &str) -> bool {
    bounds(window, 1., name).is_some()
}

/// Makes the repo a workflow repo whose check is `command`, committed; the real `check.sh` and its helpers.
fn workflow(place: &Place, command: &str) {
    for file in [
        ".claude/gw/scripts/check.sh",
        ".claude/gw/scripts/check-green.sh",
        ".claude/gw/scripts/config.py",
        ".claude/gw/schema/gw.schema.json",
    ] {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(file);
        write(
            &place.root,
            file,
            &std::fs::read_to_string(path).expect("the workflow's file"),
        );
    }
    write(&place.root, ".gitignore", "__pycache__/\n");
    write(
        &place.root,
        ".claude/gw.json",
        &format!(
            "{{\"version\": \"0.10.2\", \"schemaVersion\": 2, \"languages\": {{\"code\": \"en\", \"docs\": {{\"primary\": \"en\", \"others\": []}}}}, \"protectedBranch\": \"main\", \"pushToProtected\": \"pr\", \"content\": [], \"check\": [{command:?}], \"checkWrapper\": \"\"}}\n"
        ),
    );
    write(
        &place.root,
        "docs/handoff.md",
        "# Log\n\n## Current state\n\n| Item | Value |\n|---|---|\n| **Phase / task** | T1 |\n| **Next step** | Go |\n",
    );
    commit(&place.root, "workflow");
}

fn short_head(place: &Place) -> String {
    git(&place.root, &["rev-parse", "--short=12", "HEAD"])
}

#[test]
fn run_check_shows_the_closing_ok_line_with_its_commit() {
    let place = place();
    workflow(&place, "true");
    place.trust();
    let mut window = start_with(&place, strings::RUN_CHECK());
    let commit = short_head(&place);
    window.press(strings::RUN_CHECK());
    let line = window.wait("Last check on");
    window.wait("Run check done");
    let line = window.holding("Last check on").unwrap_or(line);
    assert!(line.contains(&commit), "{line}");
    assert!(line.contains("CHECK ok:"), "{line}");
}

#[test]
fn run_check_shows_a_failed_check_with_its_commit() {
    let place = place();
    workflow(&place, "echo broken; false");
    place.trust();
    let mut window = start_with(&place, strings::RUN_CHECK());
    let commit = short_head(&place);
    window.press(strings::RUN_CHECK());
    let failed = window.wait("Run check failed");
    assert!(failed.contains("CHECK FAILED"), "{failed}");
    let line = window.wait("Last check on");
    assert!(line.contains(&commit), "{line}");
    assert!(line.contains("CHECK FAILED:"), "{line}");
}

#[test]
fn run_check_streams_its_output_in_the_job_strip_and_can_be_cancelled() {
    let place = place();
    workflow(&place, "echo started; sleep 60");
    place.trust();
    let mut window = start_with(&place, strings::RUN_CHECK());
    window.press(strings::RUN_CHECK());
    window.wait("Run check running");
    window.press(strings::SHOW_OUTPUT());
    window.wait("started");
    window.press(strings::CANCEL_JOB());
    window.wait("Run check failed: cancelled");
    assert_eq!(window.holding("Last check on"), None);
}

#[test]
fn a_check_holding_the_lock_is_named_with_its_pid_and_commit() {
    let place = place();
    workflow(&place, "echo started; sleep 60");
    place.trust();
    let commit = short_head(&place);
    let (said, lines) = std::sync::mpsc::channel();
    let first = run_check(
        &GitCli::default(),
        trusted(&place.root),
        &Jobs::new(),
        &place.root,
        &Lookup::from_env(),
        move |event| {
            if let JobEvent::Line(line) = event {
                let _ = said.send(line);
            }
        },
    )
    .expect("a job");
    while lines
        .recv_timeout(Duration::from_secs(60))
        .expect("started")
        != "started"
    {}
    let mut window = start_with(&place, strings::RUN_CHECK());
    window.press(strings::RUN_CHECK());
    let refused = window.wait("Run check failed");
    assert!(
        refused.contains("another check is running (pid "),
        "{refused}"
    );
    assert!(
        refused.contains(&format!(", commit {commit})")),
        "{refused}"
    );
    assert_eq!(window.holding("Last check on"), None);
    first.cancel();
    let result = first.wait();
    assert!(another_check(&result).is_none());
}

#[test]
fn an_untrusted_workspace_has_run_check_disabled_and_says_why() {
    let place = place();
    workflow(&place, "true");
    let mut window = start_with(&place, strings::RUN_CHECK());
    window.wait(strings::TRUST_FIRST());
    window.press(strings::RUN_CHECK());
    assert_eq!(window.holding("Run check running"), None);
    assert_eq!(window.holding("Run check failed"), None);
    assert_eq!(window.holding("Last check on"), None);
    assert!(!present(&window, strings::JOB_STRIP()));
}

#[test]
fn run_check_is_disabled_while_another_git_job_runs() {
    let place = place();
    workflow(&place, "echo started; sleep 60");
    place.trust();
    let mut window = start_with(&place, strings::RUN_CHECK());
    window.press(strings::RUN_CHECK());
    window.wait(strings::GIT_JOB_RUNNING());
    window.press(strings::RUN_CHECK());
    assert_eq!(window.holding("failed"), None);
    window.press(strings::SHOW_OUTPUT());
    window.press(strings::CANCEL_JOB());
    window.wait("cancelled");
}

#[test]
fn a_repo_without_the_workflow_has_no_run_check() {
    let place = place();
    place.trust();
    let window = start(&place);
    assert!(!present(&window, strings::RUN_CHECK()));
}

#[test]
fn the_band_with_run_check_fits_the_smallest_window_at_every_scale() {
    for scale in [1., 2.] {
        let place = place();
        workflow(&place, "true");
        place.trust();
        let mut window = start_scaled(&place, strings::RUN_CHECK(), (960., 600.), scale);
        window.press(strings::RUN_CHECK());
        window.wait("Last check on");
        for name in [strings::RUN_CHECK(), strings::BAND_OPEN()] {
            let (left, top, right, bottom) = bounds(&window, scale, name).expect(name);
            assert!(
                left >= 0. && top >= 0. && right <= 960. && bottom <= 600.,
                "{name} at {scale}: {left} {top} {right} {bottom}"
            );
        }
    }
}
