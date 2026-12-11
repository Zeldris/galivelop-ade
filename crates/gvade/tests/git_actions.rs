//! The header's git buttons (T11 done-when 13 and 18), headless, over real `git` in temporary folders with a bare
//! `origin`.

// The same repositories as the core's tests.
#[path = "../../gvade-core/tests/common/mod.rs"]
mod common;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use common::*;
use freya_testing::prelude::*;
use gvade::model::{GitAction, Model, SharedGit};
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

/// A repository whose `main` tracks a bare `origin`, open in the state file of one test.
struct Place {
    dir: TempDir,
    root: PathBuf,
    origin: PathBuf,
    state_file: StateFile,
    store: Arc<TrustStore>,
}

fn place() -> Place {
    let dir = scratch();
    let root = repo(dir.path(), "alpha");
    let root = Workspace::open(&GitCli::default(), &root)
        .expect("opens")
        .root;
    let origin = bare(dir.path(), "origin.git");
    git(
        &root,
        &["remote", "add", "origin", origin.to_str().expect("UTF-8")],
    );
    git(&root, &["push", "--quiet", "-u", "origin", "main"]);
    let state_file = StateFile::at(dir.path().join("config").join("recent.json"));
    let mut model = Model::load(git_cli(), Some(state_file.clone()));
    model.open(&root).expect("opens");
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).expect("home");
    let store =
        Arc::new(TrustStore::at(dir.path().join("config").join("trust.json")).with_home(home));
    Place {
        dir,
        root,
        origin,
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

    /// A commit someone else pushed to `origin`.
    fn theirs(&self) {
        let clone = self.dir.path().join("theirs");
        git(
            self.dir.path(),
            &[
                "clone",
                "--quiet",
                self.origin.to_str().expect("UTF-8"),
                "theirs",
            ],
        );
        git(&clone, &["config", "user.name", "Other"]);
        git(&clone, &["config", "user.email", "other@example.com"]);
        write(&clone, "theirs.txt", "theirs\n");
        commit(&clone, "theirs");
        git(&clone, &["push", "--quiet", "origin", "main"]);
    }

    /// Another commit someone pushed, after `theirs`.
    fn theirs_again(&self) {
        let clone = self.dir.path().join("theirs");
        write(&clone, "more.txt", "more\n");
        commit(&clone, "more");
        git(&clone, &["push", "--quiet", "origin", "main"]);
    }

    fn sha(&self, at: &Path, name: &str) -> String {
        git(at, &["rev-parse", name])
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
    let app = gvade::app_trusting(
        git_cli(),
        Some(place.state_file.clone()),
        FolderPicker::new(|_| Box::pin(async { None })),
        TrustGate::Store(place.store.clone()),
    );
    let (mut runner, ()) = TestingRunner::new(app, (1280., 800.).into(), |_| {}, 1.);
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

    /// Runs the interface until a label holds `part`, for at most ten seconds.
    fn wait(&mut self, part: &str) -> String {
        let started = Instant::now();
        loop {
            if let Some(found) = self.holding(part) {
                self.runner.sync_and_update();
                return found;
            }
            assert!(
                started.elapsed() < Duration::from_secs(10),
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

#[test]
fn fetch_counts_what_is_behind_and_bring_in_fast_forwards() {
    let place = place();
    place.theirs();
    place.trust();
    let mut window = start(&place);
    let head = place.sha(&place.root, "HEAD");

    window.press(strings::FETCH);
    window.wait("Fetch done");
    window.wait(&strings::ahead_behind(0, 1));
    assert_eq!(place.sha(&place.root, "HEAD"), head);

    window.press(strings::BRING_IN);
    window.wait("Bring in done");
    window.wait(&strings::ahead_behind(0, 0));
    assert_eq!(
        place.sha(&place.root, "HEAD"),
        place.sha(&place.origin, "main")
    );
}

#[test]
fn push_sends_the_branch_to_its_upstream() {
    let place = place();
    commit(&place.root, "mine");
    place.trust();
    let mut window = start(&place);
    window.wait(&strings::ahead_behind(1, 0));

    window.press(strings::PUSH);
    window.wait("Push done");
    window.wait(&strings::ahead_behind(0, 0));
    assert_eq!(
        place.sha(&place.origin, "main"),
        place.sha(&place.root, "HEAD")
    );
}

#[test]
fn a_rejected_push_says_why() {
    let place = place();
    place.theirs();
    commit(&place.root, "mine");
    place.trust();
    let mut window = start(&place);

    window.press(strings::PUSH);
    let line = window.wait("Push failed: ");
    assert!(line.contains("[rejected]"), "{line}");
}

#[test]
fn a_diverged_bring_in_merges_only_after_a_yes() {
    let place = place();
    place.theirs();
    git(&place.root, &["fetch", "--quiet"]);
    commit(&place.root, "mine");
    place.trust();
    let mut window = start(&place);
    let head = place.sha(&place.root, "HEAD");

    window.press(strings::BRING_IN);
    window.wait(&strings::merge_diverged(1, 1));
    window.press(strings::CANCEL);
    assert_eq!(window.holding(strings::MERGE_DIALOG), None);
    assert_eq!(place.sha(&place.root, "HEAD"), head);

    window.press(strings::BRING_IN);
    window.wait(strings::MERGE_DIALOG);
    window.press(strings::MERGE_YES);
    window.wait("Bring in done");
    assert_eq!(window.holding(strings::MERGE_DIALOG), None);
    assert_eq!(place.sha(&place.root, "HEAD^1"), head);
    assert_eq!(
        place.sha(&place.root, "HEAD^2"),
        place.sha(&place.origin, "main")
    );
}

#[test]
fn a_yes_to_the_merge_is_refused_when_the_upstream_moved_meanwhile() {
    let place = place();
    place.theirs();
    git(&place.root, &["fetch", "--quiet"]);
    commit(&place.root, "mine");
    place.trust();
    let mut window = start(&place);
    let head = place.sha(&place.root, "HEAD");

    window.press(strings::BRING_IN);
    window.wait(&strings::merge_diverged(1, 1));
    // A fetch in a terminal while the dialog is open.
    place.theirs_again();
    git(&place.root, &["fetch", "--quiet"]);
    window.press(strings::MERGE_YES);
    let line = window.wait("Bring in failed: ");
    assert!(
        line.contains("the branch or its upstream moved since the merge was asked"),
        "{line}"
    );
    assert_eq!(window.holding(strings::MERGE_DIALOG), None);
    assert_eq!(place.sha(&place.root, "HEAD"), head);
    assert!(!place.root.join(".git").join("MERGE_HEAD").exists());
}

#[test]
fn with_a_merge_in_progress_only_its_abort_runs() {
    let place = place();
    git(&place.root, &["switch", "--quiet", "-c", "other"]);
    write(&place.root, "readme.txt", "theirs\n");
    commit(&place.root, "theirs");
    git(&place.root, &["switch", "--quiet", "main"]);
    write(&place.root, "readme.txt", "mine\n");
    commit(&place.root, "mine");
    assert!(!try_git(&place.root, &["merge", "other"]).status.success());
    place.trust();
    let merge_head = place.root.join(".git").join("MERGE_HEAD");
    let mut window = start_with(&place, strings::MERGE_IN_PROGRESS);

    for name in [strings::FETCH, strings::BRING_IN, strings::PUSH] {
        window.press(name);
        assert_eq!(window.holding(name).as_deref(), Some(name), "{name} ran");
        assert_eq!(window.holding("failed"), None);
        assert_eq!(window.holding("running"), None);
        assert_eq!(window.holding("done"), None);
    }

    window.press(strings::ABORT_MERGE);
    window.wait("Abort merge done");
    window.wait("0 changes");
    assert!(!merge_head.exists());
    assert_eq!(window.holding(strings::MERGE_IN_PROGRESS), None);
}

#[test]
fn an_untrusted_workspace_runs_nothing_until_it_is_trusted() {
    let place = place();
    place.theirs();
    let mut window = start(&place);
    window.wait(strings::TRUST_FIRST);
    let tracked = place.sha(&place.root, "origin/main");

    window.press(strings::FETCH);
    assert_eq!(window.holding("Fetch "), None);
    assert_eq!(place.sha(&place.root, "origin/main"), tracked);

    window.press(strings::TRUST_REPO);
    window.wait(strings::TRUST_DIALOG);
    window.press(strings::TRUST_ONLY);
    let started = Instant::now();
    while window.holding(strings::TRUST_FIRST).is_some() {
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "still untrusted"
        );
        window.runner.poll_n(Duration::from_millis(5), 1);
    }
    window.settle();

    window.press(strings::FETCH);
    window.wait("Fetch done");
    assert_ne!(place.sha(&place.root, "origin/main"), tracked);
}

/// The model's jobs, run here: nothing is left to timing.
fn settle(model: &mut Model) {
    while model.has_jobs() {
        for job in model.take_jobs() {
            let outcome = std::thread::spawn(move || job.run()).join().expect("job");
            model.apply(outcome);
        }
    }
}

#[test]
fn a_second_operation_is_refused_naming_the_one_that_runs_and_the_gate_refuses_before_it() {
    let place = place();
    let mut model = Model::load(git_cli(), Some(place.state_file.clone()));
    model.set_trust(TrustGate::Store(place.store.clone()));
    settle(&mut model);
    let failure = |model: &Model| {
        let actions = &model.active().expect("open").actions;
        actions.result.as_ref().and_then(|r| r.failure.clone())
    };

    model.run_git(GitAction::Fetch);
    model.run_git(GitAction::Push);
    assert_eq!(
        failure(&model).as_deref(),
        Some("`fetch` is already running in this workspace")
    );
    assert_eq!(
        model.active().expect("open").actions.running,
        Some(GitAction::Fetch)
    );

    // Untrusted: the model refuses with the gate's reason even if a view let the press through.
    settle(&mut model);
    let why = failure(&model).expect("refused");
    assert!(why.contains("trust"), "{why}");
}
