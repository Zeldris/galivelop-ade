//! The workspace's Changes view (T11 done-when 11, 13 and 18), headless, over real `git` in temporary folders: the
//! header's count opens it where the file view is, it commits and rejects on the workspace checkout, and an untrusted
//! workspace reads but acts on nothing.
#![cfg_attr(not(unix), allow(dead_code, unused_imports))]

#[path = "../../gvade-core/tests/common/mod.rs"]
mod common;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use common::*;
use freya::prelude::*;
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

/// A repository with `readme.txt` changed, open in the state file of one test.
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
    write(&root, "readme.txt", "hello\nmore\n");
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
    scale: f32,
}

fn start(place: &Place) -> Window {
    start_sized(place, (1280., 800.), 1.)
}

fn start_sized(place: &Place, size: (f32, f32), scale: f32) -> Window {
    open_window(place, size, scale, "1 change")
}

fn start_showing(place: &Place, count: &str) -> Window {
    open_window(place, (1280., 800.), 1., count)
}

fn open_window(place: &Place, size: (f32, f32), scale: f32, count: &str) -> Window {
    let app = gvade::app_trusting(
        git_cli(),
        Some(place.state_file.clone()),
        FolderPicker::new(|_| Box::pin(async { None })),
        TrustGate::Store(place.store.clone()),
    );
    let physical = (size.0 * scale, size.1 * scale);
    let (mut runner, ()) = TestingRunner::new(app, physical.into(), |_| {}, f64::from(scale));
    runner.sync_and_update();
    runner.sync_and_update();
    let mut window = Window { runner, scale };
    window.wait(count);
    window
}

impl Window {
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

    fn count(&self, part: &str) -> usize {
        self.runner
            .find_many(|_, element| {
                Label::try_downcast(element).filter(|label| label.text.contains(part))
            })
            .len()
    }

    fn wait(&mut self, part: &str) -> String {
        let started = Instant::now();
        loop {
            if let Some(found) = self.holding(part) {
                self.runner.sync_and_update();
                return found;
            }
            assert!(
                started.elapsed() < Duration::from_secs(10),
                "timed out waiting for {part:?}: {:?}",
                self.runner
                    .find_many(|_, element| Label::try_downcast(element)
                        .map(|label| label.text.to_string()))
            );
            self.runner.poll_n(Duration::from_millis(5), 1);
        }
    }

    fn wait_gone(&mut self, part: &str) {
        let started = Instant::now();
        while self.holding(part).is_some() {
            assert!(
                started.elapsed() < Duration::from_secs(10),
                "{part:?} stayed"
            );
            self.runner.poll_n(Duration::from_millis(5), 1);
        }
    }

    fn settle(&mut self) {
        self.runner
            .poll(Duration::from_millis(5), Duration::from_millis(100));
        self.runner.sync_and_update();
    }

    fn centre(&self, name: &str) -> (f64, f64) {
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
        found[0]
    }

    fn press(&mut self, name: &str) {
        let at = self.centre(name);
        self.runner.move_cursor(at);
        self.runner.click_cursor(at);
        self.settle();
    }

    /// The bounds of the element named `name`, in logical pixels: left, top, right, bottom.
    fn bounds(&self, name: &str) -> (f32, f32, f32, f32) {
        let scale = self.scale;
        self.runner
            .find(|node, element| {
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
            .unwrap_or_else(|| panic!("{name:?} missing"))
    }
}

fn rejected_patches(root: &Path) -> Vec<PathBuf> {
    let folder = root.join(".git").join("gvade").join("workspace-rejected");
    std::fs::read_dir(folder)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .filter(|path| path.extension().is_some_and(|ext| ext == "patch"))
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn the_header_count_opens_the_changes_where_the_file_view_is() {
    let place = place();
    place.trust();
    let mut window = start(&place);
    assert_eq!(window.holding("+more"), None);

    window.press("1 change");
    window.wait("+more");
    window.centre(strings::WORKSPACE_CHANGES());
    // Its own button goes back to the file view.
    window.press(strings::CLOSE_CHANGES());
    window.wait_gone("+more");
}

#[test]
fn a_change_is_accepted_and_committed_from_the_view() {
    let place = place();
    place.trust();
    let mut window = start(&place);
    window.press("1 change");
    window.wait("+more");

    window.press(&strings::file_action_name(strings::ACCEPT(), "readme.txt"));
    window.wait(&strings::accepted_files(1));
    let (x, y) = window.centre(strings::COMMIT_MESSAGE());
    window.runner.move_cursor((x, y));
    window.runner.click_cursor((x, y));
    window.settle();
    window.runner.write_text("Say more");
    window.settle();
    window.settle();
    window.press(strings::COMMIT_NAME());
    window.wait("0 changes");
    assert_eq!(git(&place.root, &["log", "-1", "--format=%s"]), "Say more");
    assert_eq!(git(&place.root, &["status", "--porcelain"]), "");
}

#[test]
fn a_merge_resolved_to_head_is_concluded_from_the_view() {
    let place = place();
    let root = &place.root;
    // Both sides change the readme and the merge keeps ours: nothing differs from HEAD.
    git(root, &["checkout", "--quiet", "--", "readme.txt"]);
    git(root, &["switch", "--quiet", "-c", "side"]);
    write(root, "readme.txt", "theirs\n");
    commit(root, "theirs");
    git(root, &["switch", "--quiet", "-"]);
    write(root, "readme.txt", "ours\n");
    commit(root, "ours");
    git(
        root,
        &["merge", "--quiet", "--no-commit", "-s", "ours", "side"],
    );
    let theirs = git(root, &["rev-parse", "side"]);
    place.trust();
    let mut window = start_showing(&place, "0 changes");
    window.press("0 changes");
    window.wait(&strings::accepted_files(0));
    let (x, y) = window.centre(strings::COMMIT_MESSAGE());
    window.runner.move_cursor((x, y));
    window.runner.click_cursor((x, y));
    window.settle();
    window.runner.write_text("Merge side");
    window.settle();
    window.settle();
    assert_eq!(window.count(strings::COMMIT_NOTHING()), 0);
    window.press(strings::COMMIT_NAME());
    let started = Instant::now();
    while root.join(".git/MERGE_HEAD").exists() {
        assert!(started.elapsed() < Duration::from_secs(10), "still merging");
        window.runner.poll_n(Duration::from_millis(5), 1);
    }
    assert_eq!(git(root, &["rev-parse", "HEAD^2"]), theirs);
}

#[test]
fn a_reject_saves_its_patch_under_workspace_rejected_and_can_be_undone() {
    let place = place();
    place.trust();
    let mut window = start(&place);
    window.press("1 change");
    window.wait("+more");

    window.press(&strings::file_action_name(strings::REJECT(), "readme.txt"));
    window.wait("0 changes");
    let patches = rejected_patches(&place.root);
    assert_eq!(patches.len(), 1, "{patches:?}");
    assert!(
        std::fs::read_to_string(&patches[0])
            .expect("the patch")
            .contains("+more")
    );
    assert!(!place.root.join(".git/gvade/rejected").exists());
    assert_eq!(
        std::fs::read_to_string(place.root.join("readme.txt")).expect("the file"),
        "hello\n"
    );

    window.press(strings::UNDO_REJECT());
    window.wait("1 change");
    assert_eq!(
        std::fs::read_to_string(place.root.join("readme.txt")).expect("the file"),
        "hello\nmore\n"
    );
}

#[test]
fn an_untrusted_workspace_shows_its_diffs_and_disables_every_action() {
    let place = place();
    let mut window = start(&place);
    window.press("1 change");
    window.wait("+more");
    // The header says it and so does the view, with the trust button in both.
    assert_eq!(window.count(strings::TRUST_FIRST()), 2);
    assert_eq!(window.count(strings::TRUST_REPO()), 2);

    for verb in [strings::ACCEPT(), strings::REJECT()] {
        window.press(&strings::file_action_name(verb, "readme.txt"));
    }
    // Disabled, not tried and refused: the gate's own refusal would have said "Not done".
    assert_eq!(window.holding(&strings::change_failed("")), None);
    assert!(rejected_patches(&place.root).is_empty());
    assert_eq!(git(&place.root, &["diff", "--cached", "--name-only"]), "");
    assert_eq!(
        std::fs::read_to_string(place.root.join("readme.txt")).expect("the file"),
        "hello\nmore\n"
    );
    // There is no commit box to write in.
    assert_eq!(window.count(strings::COMMIT_MESSAGE()), 0);
}

#[test]
fn the_view_fits_960_by_600_at_both_scales() {
    for scale in [1., 2.] {
        let place = place();
        place.trust();
        let mut window = start_sized(&place, (960., 600.), scale);
        window.press("1 change");
        window.wait("+more");
        window.wait(strings::COMMIT_NOTHING());
        let (left, top, right, bottom) = window.bounds(strings::WORKSPACE_CHANGES());
        assert!(left >= 0. && top >= 0. && right <= 960. && bottom <= 600.);
        for name in [strings::COMMIT_NAME(), strings::CLOSE_CHANGES()] {
            let (l, t, r, b) = window.bounds(name);
            assert!(
                l >= left && t >= top && r <= right && b <= bottom,
                "{name:?} at scale {scale}: {:?}",
                (l, t, r, b)
            );
        }
    }
}

/// Presses the one element whose name starts with `prefix` (a file row, whose name ends with its counts).
fn press_starting(window: &mut Window, prefix: &str) {
    // The rows draw a moment after the view opens; under load the first look can be early.
    let started = Instant::now();
    let found = loop {
        let found = window.runner.find_many(|node, element| {
            element
                .accessibility()
                .builder
                .label()
                .filter(|label| label.starts_with(prefix))
                .map(|_| {
                    let area = node.layout().area;
                    (
                        f64::from((area.min_x() + area.max_x()) / 2.),
                        f64::from((area.min_y() + area.max_y()) / 2.),
                    )
                })
        });
        if found.len() == 1 || started.elapsed() > Duration::from_secs(10) {
            break found;
        }
        window.runner.poll_n(Duration::from_millis(5), 1);
        window.runner.sync_and_update();
    };
    assert_eq!(found.len(), 1, "{prefix:?}: {found:?}");
    window.runner.move_cursor(found[0]);
    window.runner.click_cursor(found[0]);
    window.settle();
}

#[test]
fn show_anyway_in_an_untrusted_workspace_runs_none_of_its_filters() {
    let place = place();
    let marker = place._dir.path().join("filter-ran");
    write(&place.root, "readme.txt", "hello\n");
    write(&place.root, ".gitattributes", "big.txt filter=x\n");
    write(&place.root, "big.txt", "small\n");
    commit(&place.root, "attributes");
    let big: String = (0..6000).map(|n| format!("line {n}\n")).collect();
    write(&place.root, "big.txt", &big);
    // The repository's own clean filter, set last: no git call of the setup runs it.
    git(
        &place.root,
        &[
            "config",
            "filter.x.clean",
            &format!("touch '{}'; cat", marker.display()),
        ],
    );
    let mut window = start(&place);
    window.press("1 change");
    window.wait(strings::TRUST_FIRST());
    press_starting(&mut window, "modified big.txt");
    assert!(!marker.exists(), "listed without the filter");

    window.press(&format!("{} big.txt", strings::SHOW_ANYWAY()));
    window.wait("+line 5999");
    assert!(!marker.exists(), "the filter ran past the trust gate");
}

#[test]
fn switching_workspaces_shows_the_changes_of_the_one_switched_to() {
    let place = place();
    let beta = repo(place._dir.path(), "beta");
    let beta = Workspace::open(&GitCli::default(), &beta)
        .expect("opens")
        .root;
    write(&beta, "readme.txt", "hello\nother\n");
    let mut model = Model::load(git_cli(), Some(place.state_file.clone()));
    model.open(&beta).expect("opens");
    let mut window = start(&place);
    // beta, opened last, is the active one.
    window.press("1 change");
    window.wait("+other");
    let ctrl_tab = |window: &mut Window| {
        window.runner.send_event(PlatformEvent::Keyboard {
            name: KeyboardEventName::KeyDown,
            key: Key::Named(NamedKey::Tab),
            code: Code::Unidentified,
            modifiers: Modifiers::CONTROL,
        });
        window.runner.sync_and_update();
        window.settle();
    };
    ctrl_tab(&mut window);
    window.wait_gone("+other");
    window.press("1 change");
    window.wait("+more");

    // Both views are open: each workspace shows its own.
    ctrl_tab(&mut window);
    window.wait("+other");
    window.wait_gone("+more");
    ctrl_tab(&mut window);
    window.wait("+more");
    window.wait_gone("+other");
}

#[cfg(unix)]
mod jobs {
    use super::*;

    /// A hook named `name` that notes it ran in `ran` and waits for `go` to exist (for at most 30 s); `git` is a test
    /// that holds only when git runs it, not when `exec_ready` does.
    fn hook(place: &Place, name: &str, git: &str, ran: &Path, go: &Path) {
        use std::os::unix::fs::PermissionsExt;
        let hook = place._dir.path().join("hooks").join(name);
        std::fs::create_dir_all(hook.parent().expect("hooks")).expect("hooks folder");
        let body = format!(
            "#!/bin/sh\n[ {git} ] || exit 0\necho x >> '{}'\ni=0\nwhile [ ! -e '{}' ] && [ $i -lt 600 ]; do sleep 0.05; i=$((i+1)); done\n",
            ran.display(),
            go.display()
        );
        std::fs::write(&hook, body).expect("hook");
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).expect("mode");
        exec_ready(&hook);
    }

    struct Slow {
        place: Place,
        pushed: PathBuf,
        committed: PathBuf,
        go: PathBuf,
    }

    /// The place with an `origin` one commit behind, and a pre-push and a pre-commit hook that wait for `go`; made
    /// before the workspace is trusted, which would see them change.
    fn slow() -> Slow {
        let place = place();
        let dir = place._dir.path().to_owned();
        let origin = bare(&dir, "origin.git");
        git(
            &place.root,
            &["remote", "add", "origin", origin.to_str().expect("UTF-8")],
        );
        git(&place.root, &["push", "--quiet", "-u", "origin", "main"]);
        git(
            &place.root,
            &["commit", "--quiet", "--allow-empty", "-m", "mine"],
        );
        let (pushed, committed, go) = (dir.join("pushed"), dir.join("committed"), dir.join("go"));
        hook(&place, "pre-push", "-n \"$1\"", &pushed, &go);
        hook(
            &place,
            "pre-commit",
            "-n \"$GIT_INDEX_FILE\"",
            &committed,
            &go,
        );
        let hooks = dir.join("hooks");
        git(
            &place.root,
            &["config", "core.hooksPath", hooks.to_str().expect("UTF-8")],
        );
        place.trust();
        Slow {
            place,
            pushed,
            committed,
            go,
        }
    }

    fn accept_and_write(window: &mut Window, message: &str) {
        window.press("1 change");
        window.wait("+more");
        window.press(&strings::file_action_name(strings::ACCEPT(), "readme.txt"));
        window.wait(&strings::accepted_files(1));
        let (x, y) = window.centre(strings::COMMIT_MESSAGE());
        window.runner.move_cursor((x, y));
        window.runner.click_cursor((x, y));
        window.settle();
        window.runner.write_text(message);
        window.settle();
        window.settle();
    }

    #[test]
    fn a_running_git_job_holds_back_commit_and_reject_in_the_changes_view() {
        let slow = slow();
        let place = &slow.place;
        let mut window = start(place);
        accept_and_write(&mut window, "Say more");

        window.press(strings::PUSH());
        window.wait("Push running");
        window.press(strings::COMMIT_NAME());
        window.press(&strings::file_action_name(strings::REJECT(), "readme.txt"));
        window.settle();
        assert!(!slow.committed.exists(), "a commit started during the job");
        assert_eq!(git(&place.root, &["log", "-1", "--format=%s"]), "mine");
        assert!(rejected_patches(&place.root).is_empty());
        assert_eq!(
            std::fs::read_to_string(place.root.join("readme.txt")).expect("the file"),
            "hello\nmore\n"
        );
        window.wait(strings::CHANGES_BLOCKED_BY_JOB());

        std::fs::write(&slow.go, "").expect("let it go");
        window.wait("Push done");
        window.wait_gone(strings::CHANGES_BLOCKED_BY_JOB());
    }

    #[test]
    fn a_running_commit_holds_back_the_workspace_git_jobs() {
        let slow = slow();
        let place = &slow.place;
        let mut window = start(place);
        accept_and_write(&mut window, "Say more");

        window.press(strings::COMMIT_NAME());
        window.wait(strings::COMMITTING());
        window.press(strings::PUSH());
        window.wait(&format!("Push failed: {}", strings::GIT_WAITS_CHANGES()));
        assert!(!slow.pushed.exists(), "a push started during the commit");

        std::fs::write(&slow.go, "").expect("let it go");
        window.wait("0 changes");
        assert_eq!(git(&place.root, &["log", "-1", "--format=%s"]), "Say more");
    }
}
