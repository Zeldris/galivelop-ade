//! Merging an ended session from the cleanup view and from its pane (T11 done-when 17, 18), headless, over real
//! `git` and, in a workflow repo, the real `merge-branch.sh`.
#![cfg_attr(not(unix), allow(dead_code, unused_imports))]

// The same repositories as the core's tests.
#[path = "../../gvade-core/tests/common/mod.rs"]
mod common;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use common::*;
use freya_testing::prelude::*;
use gvade::model::{Model, SharedGit};
use gvade::sessions::{Shown, TrustGate};
use gvade::strings;
use gvade::views::dialog::FolderPicker;
use gvade::views::session_pane::SessionPane;
use gvade_core::git::GitCli;
use gvade_core::git::session_merge::SessionMergeError;
use gvade_core::session::{SessionRecord, SessionState, create_session};
use gvade_core::state::{AppState, StateFile};
use gvade_core::trust::{GitGate, TrustStore};
use gvade_core::workspace::Workspace;
use tempfile::TempDir;

fn git_cli() -> SharedGit {
    Arc::new(GitCli::default())
}

/// A repository with an ended session of one commit, open in the state file of one test.
struct Place {
    _dir: TempDir,
    root: PathBuf,
    record: SessionRecord,
    state_file: StateFile,
    store: Arc<TrustStore>,
}

/// An ended session of `root` with one commit of its own, which writes `session.txt`.
fn ended_session(root: &Path) -> SessionRecord {
    let made = create_session(&GitCli::default(), root, "s1").expect("a session");
    write(&made.worktree, "session.txt", "session\n");
    commit(&made.worktree, "session work");
    SessionRecord {
        id: "id-1".to_owned(),
        name: made.name,
        agent: "claude".to_owned(),
        workspace_root: root.to_owned(),
        worktree: made.worktree,
        branch: made.branch,
        base_commit: made.base_commit,
        base_branch: made.base_branch,
        created: SystemTime::UNIX_EPOCH,
        ended: Some(SystemTime::UNIX_EPOCH),
        state: Some(SessionState::Ended),
        agent_session_id: None,
    }
}

fn place() -> Place {
    let dir = scratch();
    let root = repo(dir.path(), "alpha");
    place_over(dir, root)
}

/// The repository at `root` (made by `prepare`), its session and the state file.
fn place_over(dir: TempDir, root: PathBuf) -> Place {
    let root = Workspace::open(&GitCli::default(), &root)
        .expect("opens")
        .root;
    let record = ended_session(&root);
    let mut state = AppState::default();
    state.add_session(record.clone());
    let state_file = StateFile::at(dir.path().join("config").join("recent.json"));
    state_file.save(&state).expect("saved");
    let mut model = Model::load(git_cli(), Some(state_file.clone()));
    model.open(&root).expect("opens");
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).expect("home");
    let store =
        Arc::new(TrustStore::at(dir.path().join("config").join("trust.json")).with_home(home));
    Place {
        _dir: dir,
        root,
        record,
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

/// The longest wait for the interface. At a load average of 71 a merge took over a minute (2026-12-22).
const PATIENCE: Duration = Duration::from_secs(300);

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

    /// Runs the interface until a label holds `part`, for at most five minutes (a merge runs the project check, and the tests share the machine with other sessions).
    fn wait(&mut self, part: &str) -> String {
        let started = Instant::now();
        loop {
            if let Some(found) = self.holding(part) {
                self.runner.sync_and_update();
                return found;
            }
            assert!(
                started.elapsed() < PATIENCE,
                "timed out waiting for {part:?}: {:?}",
                self.runner
                    .find_many(|_, element| Label::try_downcast(element)
                        .map(|label| label.text.to_string()))
            );
            self.runner.poll_n(Duration::from_millis(5), 1);
        }
    }

    /// Clicks the first label whose text is `text`, for a button that has no name of its own.
    fn press_text(&mut self, text: &str) {
        let found = self.runner.find_many(|node, element| {
            Label::try_downcast(element)
                .filter(|label| label.text.as_ref() == text)
                .map(|_| {
                    let area = node.layout().area;
                    (
                        f64::from((area.min_x() + area.max_x()) / 2.),
                        f64::from((area.min_y() + area.max_y()) / 2.),
                    )
                })
        });
        assert!(!found.is_empty(), "{text:?}");
        self.runner.move_cursor(found[0]);
        self.runner.click_cursor(found[0]);
        self.settle();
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

/// How many labels hold `part`.
fn count(window: &Window, part: &str) -> usize {
    window
        .runner
        .find_many(|_, element| {
            Label::try_downcast(element).filter(|label| label.text.contains(part))
        })
        .len()
}

fn open_cleanup(window: &mut Window) {
    window.press(&strings::cleanup_in("alpha"));
    window.wait("s1: ");
}

fn open_pane(window: &mut Window, place: &Place) {
    let line = format!(
        "{}, {}",
        place.record.name,
        strings::session_state(Shown::of(&place.record))
    );
    window.press(&line);
}

fn merge_commit_of(place: &Place) -> String {
    git(&place.root, &["log", "-1", "--format=%P|%B"])
}

#[test]
fn the_cleanup_view_merges_an_ended_session_with_the_message_of_the_box() {
    let place = place();
    place.trust();
    let mut window = start(&place);
    open_cleanup(&mut window);
    window.press(&strings::merge_row_named("s1"));
    assert!(present(&window, &strings::merge_box_named("s1")));
    window.press(&strings::merge_now_named("s1"));
    window.wait("Merge done");
    let last = merge_commit_of(&place);
    assert_eq!(
        last.split('|').next().expect("parents").split(' ').count(),
        2
    );
    assert!(
        last.contains(&format!("Merge {}", place.record.branch)),
        "{last}"
    );
    assert!(place.root.join("session.txt").exists());
    // The box closes once the merge is in.
    assert!(!present(&window, &strings::merge_box_named("s1")));
}

#[test]
fn an_ended_session_is_merged_from_its_pane() {
    let place = place();
    place.trust();
    let mut window = start(&place);
    open_pane(&mut window, &place);
    window.press(&strings::merge_now_named("s1"));
    window.wait("Merge done");
    assert!(place.root.join("session.txt").exists());
}

#[test]
fn switching_between_ended_sessions_gives_the_box_the_message_of_the_one_shown() {
    let place = place();
    let made = create_session(&GitCli::default(), &place.root, "s2").expect("a session");
    write(&made.worktree, "second.txt", "second\n");
    commit(&made.worktree, "second work");
    let second = SessionRecord {
        id: "id-2".to_owned(),
        name: made.name,
        worktree: made.worktree,
        branch: made.branch,
        base_commit: made.base_commit,
        base_branch: made.base_branch,
        ..place.record.clone()
    };
    let mut state = place.state_file.load().expect("loads").state;
    state.add_session(second.clone());
    place.state_file.save(&state).expect("saved");
    place.trust();
    let mut window = start(&place);
    open_pane(&mut window, &place);
    assert!(present(&window, &strings::merge_box_named("s1")));
    let line = format!(
        "{}, {}",
        second.name,
        strings::session_state(Shown::of(&second))
    );
    window.press(&line);
    window.press(&strings::merge_now_named(&second.name));
    window.wait("Merge done");
    let last = merge_commit_of(&place);
    assert!(last.contains(&format!("Merge {}", second.branch)), "{last}");
    assert!(!last.contains(&place.record.branch), "{last}");
    assert!(place.root.join("second.txt").exists());
}

#[test]
fn a_refused_merge_shows_the_reason_in_the_box_and_changes_nothing() {
    let place = place();
    place.trust();
    write(&place.root, "dirty.txt", "not committed\n");
    let mut window = start_with(&place, "1 change");
    open_pane(&mut window, &place);
    window.press(&strings::merge_now_named("s1"));
    let reason = SessionMergeError::Dirty { files: 1 }.to_string();
    window.wait(&format!("Merge failed: {reason}"));
    // Once in the job strip, once in the box.
    assert_eq!(count(&window, &reason), 2, "{reason}");
    assert!(!place.root.join("session.txt").exists());
    assert!(!present(&window, strings::UNDO_MERGE()));
}

#[test]
fn a_conflict_is_told_leaves_the_merge_in_progress_and_offers_no_undo() {
    let place = place();
    place.trust();
    write(&place.record.worktree, "clash.txt", "session\n");
    commit(&place.record.worktree, "session clash");
    write(&place.root, "clash.txt", "base\n");
    commit(&place.root, "base clash");
    let mut window = start(&place);
    open_pane(&mut window, &place);
    window.press(&strings::merge_now_named("s1"));
    window.wait("Merge failed");
    assert!(
        try_git(&place.root, &["rev-parse", "-q", "--verify", "MERGE_HEAD"])
            .status
            .success()
    );
    // Nothing was merged, so there is nothing to undo.
    assert!(!present(&window, strings::UNDO_MERGE()));
}

#[test]
fn an_untrusted_workspace_has_merge_disabled_and_says_why() {
    let place = place();
    let mut window = start(&place);
    open_pane(&mut window, &place);
    assert!(count(&window, strings::TRUST_FIRST()) >= 1);
    assert!(present(&window, strings::TRUST_REPO()));
    window.press(&strings::merge_now_named("s1"));
    assert_eq!(window.holding("Merge running"), None);
    assert_eq!(window.holding("Merge failed"), None);
    assert!(!present(&window, strings::JOB_STRIP()));
    assert!(!place.root.join("session.txt").exists());
}

/// The pane of the ended session alone, in a window of `size`: the sidebar that lists it is folded below 1280 px.
fn pane_alone(place: &Place, size: (f32, f32), scale: f32) -> Window {
    let (state_file, store) = (place.state_file.clone(), place.store.clone());
    let root = place.root.clone();
    let (mut runner, ()) = TestingRunner::new(
        move || {
            let mut model = gvade::use_model(&git_cli(), Some(&state_file));
            let gate = TrustGate::Store(store.clone());
            let root = root.clone();
            use_hook(move || {
                model.write().set_trust(gate);
                // Opened first, so that the workspace's git state is read for the box.
                model.write().open(&root).expect("opens");
                model.write().open_session("id-1");
            });
            rect().expanded().child(SessionPane)
        },
        (size.0 * scale, size.1 * scale).into(),
        |_| {},
        f64::from(scale),
    );
    runner.sync_and_update();
    runner.sync_and_update();
    let mut window = Window { runner };
    window.wait(strings::SESSION_NOT_RUNNING());
    window
}

#[test]
fn the_merge_box_fits_the_smallest_window_at_every_scale() {
    for scale in [1., 2.] {
        let place = place();
        place.trust();
        let mut window = pane_alone(&place, (960., 600.), scale);
        window.wait(strings::MERGE_SESSION());
        for name in [
            strings::merge_now_named("s1"),
            strings::merge_box_named("s1"),
        ] {
            let (left, top, right, bottom) = bounds(&window, scale, &name).expect(&name);
            assert!(
                left >= 0. && top >= 0. && right <= 960. && bottom <= 600.,
                "{name} at {scale}: {left} {top} {right} {bottom}"
            );
        }
    }
}

#[cfg(unix)]
mod script {
    use super::*;

    fn ours() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    fn copy(from: &Path, to: &Path) {
        std::fs::create_dir_all(to).expect("a folder");
        for entry in std::fs::read_dir(from).expect("the workflow's folder") {
            let entry = entry.expect("an entry");
            if entry.file_type().expect("a type").is_file() {
                std::fs::copy(entry.path(), to.join(entry.file_name())).expect("a copy");
            }
        }
    }

    const LEDGER: &str = "docs/metrics/ledger.jsonl";

    /// A workflow repo whose check is `check`, with an ended session.
    fn project(check: &str) -> Place {
        project_with(check, false)
    }

    /// The same repo with a committed ledger that has since changed: the only dirty path.
    fn project_ledger() -> Place {
        project_with("echo checked", true)
    }

    fn project_with(check: &str, ledger: bool) -> Place {
        let dir = scratch();
        let root = repo(dir.path(), "alpha");
        for folder in [".claude/gw/scripts", ".claude/gw/schema"] {
            copy(&ours().join(folder), &root.join(folder));
        }
        write(
            &root,
            ".claude/gw.json",
            &format!(
                "{{\"version\": \"0.10.2\", \"schemaVersion\": 2, \"languages\": {{\"code\": \"en\", \"docs\": {{\"primary\": \"en\", \"others\": []}}}}, \"protectedBranch\": \"main\", \"pushToProtected\": \"pr\", \"content\": [], \"check\": [{check:?}], \"checkWrapper\": \"\", \"relatedTests\": {{}}}}\n"
            ),
        );
        write(&root, ".gitignore", "__pycache__/\n");
        write(
            &root,
            "docs/handoff.md",
            "# Log\n\n## Current state\n\n| Item | Value |\n|---|---|\n| **Phase / task** | T1 |\n| **Next step** | Go |\n",
        );
        commit(&root, "workflow");
        if ledger {
            write(&root, LEDGER, "one\n");
            commit(&root, "ledger\n\nRefs: T1");
        }
        let place = place_over(dir, root);
        if ledger {
            write(&place.root, LEDGER, "one\ntwo\n");
        }
        place
    }

    #[test]
    fn a_merge_whose_check_fails_offers_undo_merge_and_undoing_restores_the_checkout() {
        let place = project("false");
        place.trust();
        let before = git(&place.root, &["rev-parse", "HEAD"]);
        let mut window = start(&place);
        open_cleanup(&mut window);
        window.press(&strings::merge_row_named("s1"));
        window.press(&strings::merge_now_named("s1"));
        window.wait("Merge failed");
        assert!(present(&window, strings::UNDO_MERGE()));
        assert_ne!(git(&place.root, &["rev-parse", "HEAD"]), before);
        window.press(strings::UNDO_MERGE());
        window.wait("Undo merge done");
        assert_eq!(git(&place.root, &["rev-parse", "HEAD"]), before);
    }

    #[test]
    fn a_merge_whose_check_passes_removes_the_session_from_the_list() {
        let place = project("echo checked");
        place.trust();
        let mut window = start(&place);
        open_cleanup(&mut window);
        window.press(&strings::merge_row_named("s1"));
        window.press(&strings::merge_now_named("s1"));
        window.wait("Merge done");
        // The list is read again once the job is over.
        let started = Instant::now();
        while present(&window, &strings::merge_row_named("s1")) {
            assert!(started.elapsed() < PATIENCE, "still listed");
            window.settle();
        }
        assert!(place.root.join("session.txt").exists());
    }

    #[test]
    fn a_ledger_only_refusal_offers_to_commit_it_and_the_next_merge_succeeds() {
        let place = project_ledger();
        place.trust();
        let before = git(&place.root, &["rev-parse", "HEAD"]);
        let mut window = start_with(&place, "1 change");
        open_pane(&mut window, &place);
        assert!(!present(&window, &strings::commit_ledger_named("s1")));
        window.press(&strings::merge_now_named("s1"));
        window.wait("Merge failed");
        assert!(present(&window, &strings::commit_ledger_named("s1")));
        // Offering is not doing: the checkout is as it was.
        assert_eq!(git(&place.root, &["rev-parse", "HEAD"]), before);
        window.press(&strings::commit_ledger_named("s1"));
        window.wait("Commit the ledger done");
        let stat = git(&place.root, &["show", "--name-only", "--format=", "HEAD"]);
        assert_eq!(stat, LEDGER);
        assert_eq!(git(&place.root, &["rev-parse", "HEAD^"]), before);
        // It does not merge by itself.
        assert!(!place.root.join("session.txt").exists());
        assert!(!present(&window, &strings::commit_ledger_named("s1")));
        window.press(&strings::merge_now_named("s1"));
        window.wait("Merge done");
        assert!(place.root.join("session.txt").exists());
    }

    #[test]
    fn another_dirty_path_does_not_offer_the_ledger_commit() {
        let place = project_ledger();
        place.trust();
        write(&place.root, "dirty.txt", "not committed\n");
        let mut window = start_with(&place, "2 changes");
        open_pane(&mut window, &place);
        window.press(&strings::merge_now_named("s1"));
        window.wait("Merge failed");
        assert!(!present(&window, &strings::commit_ledger_named("s1")));
    }

    #[test]
    fn the_ledger_commit_is_disabled_once_the_workspace_is_untrusted() {
        let place = project_ledger();
        place.trust();
        let mut window = start_with(&place, "1 change");
        // The cleanup view keeps the header, whose Refresh reads the trust again.
        open_cleanup(&mut window);
        window.press(&strings::merge_row_named("s1"));
        window.press(&strings::merge_now_named("s1"));
        window.wait("Merge failed");
        assert!(present(&window, &strings::commit_ledger_named("s1")));
        // The person takes the trust back; the next refresh finds the workspace untrusted.
        std::fs::remove_file(
            place
                .root
                .parent()
                .expect("parent")
                .join("config")
                .join("trust.json"),
        )
        .expect("trust file");
        window.press_text(strings::REFRESH());
        window.wait(strings::TRUST_FIRST());
        let before = git(&place.root, &["rev-parse", "HEAD"]);
        window.press(&strings::commit_ledger_named("s1"));
        assert_eq!(window.holding("Commit the ledger done"), None);
        assert_eq!(window.holding("Commit the ledger failed"), None);
        assert_eq!(window.holding("Commit the ledger running"), None);
        assert_eq!(git(&place.root, &["rev-parse", "HEAD"]), before);
    }

    #[test]
    fn the_ledger_action_fits_the_smallest_window_at_every_scale() {
        for scale in [1., 2.] {
            let place = project_ledger();
            place.trust();
            let mut window = pane_alone(&place, (960., 600.), scale);
            // The workspace's git state is read in the background; until then Merge is disabled and a click is lost.
            let started = Instant::now();
            while !present(&window, &strings::merge_now_named("s1"))
                || count(&window, strings::TRUST_FIRST()) > 0
            {
                assert!(started.elapsed() < PATIENCE, "Merge is still disabled");
                window.settle();
            }
            window.press(&strings::merge_now_named("s1"));
            window.wait("Merge failed");
            let name = strings::commit_ledger_named("s1");
            let (left, top, right, bottom) = bounds(&window, scale, &name).expect(&name);
            assert!(
                left >= 0. && top >= 0. && right <= 960. && bottom <= 600.,
                "{name} at {scale}: {left} {top} {right} {bottom}"
            );
        }
    }
}
