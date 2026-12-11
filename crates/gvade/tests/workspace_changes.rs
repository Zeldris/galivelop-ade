//! The workspace's Changes view (T11 done-when 11, 13 and 18), headless, over real `git` in temporary folders: the
//! header's count opens it where the file view is, it commits and rejects on the workspace checkout, and an untrusted
//! workspace reads but acts on nothing.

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
    window.wait("1 change");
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
                "timed out waiting for {part:?}"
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
    window.centre(strings::WORKSPACE_CHANGES);
    // Its own button goes back to the file view.
    window.press(strings::CLOSE_CHANGES);
    window.wait_gone("+more");
}

#[test]
fn a_change_is_accepted_and_committed_from_the_view() {
    let place = place();
    place.trust();
    let mut window = start(&place);
    window.press("1 change");
    window.wait("+more");

    window.press(&strings::file_action_name(strings::ACCEPT, "readme.txt"));
    window.wait(&strings::accepted_files(1));
    let (x, y) = window.centre(strings::COMMIT_MESSAGE);
    window.runner.move_cursor((x, y));
    window.runner.click_cursor((x, y));
    window.settle();
    window.runner.write_text("Say more");
    window.settle();
    window.settle();
    window.press(strings::COMMIT_NAME);
    window.wait("0 changes");
    assert_eq!(git(&place.root, &["log", "-1", "--format=%s"]), "Say more");
    assert_eq!(git(&place.root, &["status", "--porcelain"]), "");
}

#[test]
fn a_reject_saves_its_patch_under_workspace_rejected_and_can_be_undone() {
    let place = place();
    place.trust();
    let mut window = start(&place);
    window.press("1 change");
    window.wait("+more");

    window.press(&strings::file_action_name(strings::REJECT, "readme.txt"));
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

    window.press(strings::UNDO_REJECT);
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
    assert_eq!(window.count(strings::TRUST_FIRST), 2);
    assert_eq!(window.count(strings::TRUST_REPO), 2);

    for verb in [strings::ACCEPT, strings::REJECT] {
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
    assert_eq!(window.count(strings::COMMIT_MESSAGE), 0);
}

#[test]
fn the_view_fits_960_by_600_at_both_scales() {
    for scale in [1., 2.] {
        let place = place();
        place.trust();
        let mut window = start_sized(&place, (960., 600.), scale);
        window.press("1 change");
        window.wait("+more");
        window.wait(strings::COMMIT_NOTHING);
        let (left, top, right, bottom) = window.bounds(strings::WORKSPACE_CHANGES);
        assert!(left >= 0. && top >= 0. && right <= 960. && bottom <= 600.);
        for name in [strings::COMMIT_NAME, strings::CLOSE_CHANGES] {
            let (l, t, r, b) = window.bounds(name);
            assert!(
                l >= left && t >= top && r <= right && b <= bottom,
                "{name:?} at scale {scale}: {:?}",
                (l, t, r, b)
            );
        }
    }
}
