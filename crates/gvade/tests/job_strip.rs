//! The job strip (T11 done-when 14 and 8), headless, over real `git` in temporary folders with a bare `origin`.
#![cfg_attr(not(unix), allow(dead_code, unused_imports))]

// The same repositories as the core's tests.
#[path = "../../gvade-core/tests/common/mod.rs"]
mod common;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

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
    #[allow(dead_code)]
    fn theirs_again(&self) {
        let clone = self.dir.path().join("theirs");
        write(&clone, "more.txt", "more\n");
        commit(&clone, "more");
        git(&clone, &["push", "--quiet", "origin", "main"]);
    }

    #[cfg_attr(not(unix), allow(dead_code))]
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

/// A pre-push hook that prints a line and then waits for a long time.
#[cfg(unix)]
fn slow_push_hook(place: &Place) {
    push_hook(place, "echo hook started\nsleep 4\n");
}

/// A pre-push hook with `body`; made before the workspace is trusted, which would see it change.
#[cfg(unix)]
fn push_hook(place: &Place, body: &str) {
    use std::os::unix::fs::PermissionsExt;
    let hook = place.root.join(".git").join("test-hooks").join("pre-push");
    std::fs::create_dir_all(hook.parent().expect("hooks")).expect("hooks folder");
    std::fs::write(&hook, format!("#!/bin/sh\n{body}")).expect("hook");
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).expect("mode");
    exec_ready(&hook);
    git(
        &place.root,
        &["config", "core.hooksPath", ".git/test-hooks"],
    );
}

#[test]
fn nothing_shows_before_the_first_job() {
    let place = place();
    let window = start(&place);
    assert!(!present(&window, strings::JOB_STRIP()));
}

#[test]
fn the_folded_line_names_the_job_and_open_shows_its_output_without_cancel_once_done() {
    let place = place();
    place.trust();
    place.theirs();
    let mut window = start(&place);

    window.press(strings::FETCH());
    window.wait("Fetch done");
    // Folded: the line, the way to open it, and no output.
    assert!(present(&window, strings::JOB_STRIP()));
    assert!(!present(&window, strings::JOB_OUTPUT()));
    assert_eq!(window.holding("->"), None);

    window.press(strings::SHOW_OUTPUT());
    assert!(present(&window, strings::JOB_OUTPUT()));
    window.wait("->");
    // A job that is over has nothing to cancel.
    assert!(!present(&window, strings::CANCEL_JOB()));
    window.press(strings::HIDE_OUTPUT());
    assert!(!present(&window, strings::JOB_OUTPUT()));
}

#[cfg(unix)]
#[test]
fn cancel_kills_the_running_job_and_its_result_says_cancelled() {
    let place = place();
    commit(&place.root, "mine");
    slow_push_hook(&place);
    place.trust();
    let mut window = start(&place);

    window.press(strings::PUSH());
    window.wait("Push running");
    // Cancel is in the open strip only.
    assert!(!present(&window, strings::CANCEL_JOB()));
    window.press(strings::SHOW_OUTPUT());
    window.wait("hook started");
    let t = Instant::now();
    window.press(strings::CANCEL_JOB());
    let result = window.wait("Push failed");
    // It ended with the press, not when the hook did.
    assert!(t.elapsed() < Duration::from_secs(3), "{:?}", t.elapsed());
    assert!(result.contains(strings::JOB_CANCELLED()), "{result}");
    assert!(!present(&window, strings::CANCEL_JOB()));
    // A cancelled push merged nothing: there is nothing to undo.
    assert!(!present(&window, strings::UNDO_MERGE()));
    // The result and the output it left stay.
    assert!(window.holding("hook started").is_some());
}

#[test]
fn the_result_stays_until_the_next_job_starts() {
    let place = place();
    place.trust();
    place.theirs();
    let mut window = start(&place);

    window.press(strings::FETCH());
    window.wait("Fetch done");
    window.press(strings::SHOW_OUTPUT());
    window.wait("->");
    window.settle();
    window.settle();
    assert!(window.holding("Fetch done").is_some());

    // The next job: nothing new to fetch, so it writes no line, and the last job's are gone.
    window.press(strings::FETCH());
    window.wait(strings::NO_OUTPUT());
    assert_eq!(window.holding("->"), None);
    window.wait("Fetch done");
}

#[cfg(unix)]
#[test]
fn the_model_keeps_only_the_last_lines_of_a_long_output() {
    let place = place();
    commit(&place.root, "mine");
    let hook = place.root.join(".git").join("test-hooks").join("pre-push");
    std::fs::create_dir_all(hook.parent().expect("hooks")).expect("hooks folder");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::write(&hook, "#!/bin/sh\nseq 1 2500\n").expect("hook");
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).expect("mode");
        exec_ready(&hook);
        git(
            &place.root,
            &["config", "core.hooksPath", ".git/test-hooks"],
        );
    }
    place.trust();
    let mut model = Model::load(git_cli(), Some(place.state_file.clone()));
    model.set_trust(TrustGate::Store(place.store.clone()));
    settle(&mut model);
    model.run_git(gvade::model::GitAction::Push);
    settle(&mut model);
    let lines = model.active().expect("open").actions.output.lines();
    assert_eq!(lines.len(), gvade::model::MAX_OUTPUT_LINES);
    assert!(lines.contains(&"2500".to_owned()));
    assert!(
        !lines.contains(&"1".to_owned()),
        "the oldest lines are dropped"
    );
}

/// The area of the label that reads exactly `text`.
#[cfg_attr(not(unix), allow(dead_code))]
fn label_area(window: &Window, text: &str) -> Option<(f32, f32)> {
    window.runner.find(|node, element| {
        Label::try_downcast(element)
            .filter(|label| label.text == text)
            .map(|_| (node.layout().area.min_y(), node.layout().area.max_y()))
    })
}

#[cfg(unix)]
#[test]
fn an_open_strip_keeps_following_the_end_after_the_kept_lines_reach_their_cap() {
    let place = place();
    commit(&place.root, "mine");
    // Over the cap of kept lines, a pause, then more: the view must follow the second batch too.
    push_hook(&place, "seq 1 2100\nsleep 3\nseq 2101 2600\n");
    place.trust();
    let mut window = start(&place);
    window.press(strings::PUSH());
    window.press(strings::SHOW_OUTPUT());
    window.wait("2100");
    window.wait("2600");
    window.settle();
    window.wait("Push done");
    window.settle();
    let view = bounds(&window, 1., strings::JOB_OUTPUT()).expect("the output");
    let last = label_area(&window, "2600").expect("the last line");
    assert!(
        last.1 <= view.3 + 1. && last.0 >= view.1 - 1.,
        "the last line {last:?} is in sight of {view:?}"
    );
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

/// A workflow repo on `topic` whose `merge-main.py` merges `origin/main` and then reports a failed check, with a
/// commit on `origin/main` to bring in.
#[cfg(unix)]
fn failing_check(place: &Place) {
    git(&place.root, &["switch", "--quiet", "-c", "topic"]);
    write(
        &place.root,
        ".claude/gw.json",
        "{\"protectedBranch\": \"main\"}\n",
    );
    write(
        &place.root,
        ".claude/gw/scripts/merge-main.py",
        "import subprocess, sys\n\
         subprocess.run(['git', 'fetch', '--quiet', 'origin'], check=True)\n\
         subprocess.run(['git', 'merge', '--quiet', '--no-edit', 'origin/main'], check=True)\n\
         print('CHECK FAILED: tests')\n\
         sys.exit(1)\n",
    );
    commit(&place.root, "workflow");
    place.theirs();
}

#[cfg(unix)]
#[test]
fn a_failed_undo_merge_keeps_offering_undo_merge() {
    let place = place();
    failing_check(&place);
    place.trust();
    let mut window = start_with(&place, "topic");
    window.press(strings::BRANCH_MENU());
    window.press(strings::BRING_IN_PROTECTED());
    window.wait("failed");
    // A local edit of a file the undo would change: `git reset --keep` refuses.
    write(&place.root, "theirs.txt", "edited here\n");
    window.press(strings::UNDO_MERGE());
    window.wait("Undo merge failed");
    assert!(
        present(&window, strings::UNDO_MERGE()),
        "the merge is still there to undo"
    );
}

#[cfg(unix)]
#[test]
fn undo_merge_is_offered_after_a_merge_whose_check_failed_and_takes_the_merge_back() {
    let place = place();
    failing_check(&place);
    place.trust();
    let before = place.sha(&place.root, "HEAD");
    let mut window = start_with(&place, "topic");

    // Nothing to undo before a merge job.
    assert!(!present(&window, strings::UNDO_MERGE()));
    window.press(strings::BRANCH_MENU());
    window.press(strings::BRING_IN_PROTECTED());
    let result = window.wait("failed");
    assert!(result.contains("CHECK FAILED"), "{result}");
    assert_ne!(place.sha(&place.root, "HEAD"), before, "the merge was made");

    window.press(strings::UNDO_MERGE());
    window.wait("Undo merge done");
    assert_eq!(place.sha(&place.root, "HEAD"), before);
    // Once undone there is nothing more to undo.
    assert!(!present(&window, strings::UNDO_MERGE()));
}

#[cfg(unix)]
#[test]
fn a_failed_job_that_merged_nothing_does_not_offer_undo_merge() {
    let place = place();
    commit(&place.root, "mine");
    push_hook(&place, "echo no\nexit 1\n");
    place.trust();
    let mut window = start(&place);
    window.press(strings::PUSH());
    window.wait("Push failed");
    assert!(!present(&window, strings::UNDO_MERGE()));
}

#[test]
fn the_strip_fits_the_smallest_window_at_every_scale_open_or_folded() {
    for scale in [1., 2.] {
        let place = place();
        place.trust();
        place.theirs();
        let mut window = start_scaled(&place, "0 changes", (960., 600.), scale);
        window.press(strings::GIT_MENU());
        window.press(strings::FETCH());
        window.wait("Fetch done");
        window.press(strings::SHOW_OUTPUT());
        window.wait("->");
        for name in [
            strings::JOB_STRIP(),
            strings::JOB_OUTPUT(),
            strings::HIDE_OUTPUT(),
        ] {
            let (left, top, right, bottom) =
                bounds(&window, scale, name).unwrap_or_else(|| panic!("{name} missing"));
            assert!(left >= 0. && top >= 0., "{name} at {scale}: {left} {top}");
            assert!(
                right <= 960.5 && bottom <= 600.5,
                "{name} at {scale}: {right} {bottom}"
            );
        }
        let strip = bounds(&window, scale, strings::JOB_STRIP()).expect("strip");
        let view = bounds(&window, scale, strings::FILE_VIEW()).expect("view");
        assert!(view.3 <= strip.1 + 0.5, "the view ends above the strip");
        assert!(view.3 - view.1 >= 150., "the view keeps room: {view:?}");
    }
}
