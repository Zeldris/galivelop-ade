//! The layout shell of the workspace screen, headless, over real `git` in temporary folders (Q-93, Q-100).

// The same repositories as the core's tests.
#[path = "../../gvade-core/tests/common/mod.rs"]
mod common;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread::{self, ThreadId};
use std::time::{Duration, Instant, SystemTime};

use common::*;
use freya::prelude::*;
use freya_testing::prelude::*;
use gvade::model::{Model, SharedGit, Status};
use gvade::strings;
use gvade_core::git::{Git, GitCli, GitError, Head};
use gvade_core::state::StateFile;
use gvade_core::tokens;
use tempfile::TempDir;

const SIZES: [(f32, f32); 6] = [
    (960., 600.),
    (1280., 800.),
    (1366., 768.),
    (1920., 1080.),
    (2560., 1440.),
    (3840., 2160.),
];
const SCALES: [f32; 2] = [1., 2.];

/// A temporary folder with one repository and a state file that has it open.
struct Fixture {
    _dir: TempDir,
    root: PathBuf,
    state_file: StateFile,
}

fn git_cli() -> SharedGit {
    Arc::new(GitCli::default())
}

fn empty_state(dir: &Path) -> StateFile {
    StateFile::at(dir.join("config").join("recent.json"))
}

fn fixture() -> Fixture {
    let dir = scratch();
    let root = repo(dir.path(), "project");
    write(&root, "readme.txt", "hello\n");
    let state_file = empty_state(dir.path());
    let mut model = Model::load(git_cli(), Some(state_file.clone()));
    model.open(&root).expect("opens");
    Fixture {
        _dir: dir,
        root,
        state_file,
    }
}

/// A rectangle in logical pixels.
#[derive(Debug, Clone, Copy)]
struct Bounds {
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
}

impl Bounds {
    fn width(self) -> f32 {
        self.right - self.left
    }

    fn overlaps(self, other: Self) -> bool {
        self.left < other.right - 0.5
            && other.left < self.right - 0.5
            && self.top < other.bottom - 0.5
            && other.top < self.bottom - 0.5
    }
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.5
}

fn window(
    app: impl Fn() -> Element + 'static,
    (width, height): (f32, f32),
    scale: f32,
) -> TestingRunner {
    let physical = (width * scale, height * scale);
    let (mut runner, ()) = TestingRunner::new(app, physical.into(), |_| {}, f64::from(scale));
    runner.sync_and_update();
    runner.sync_and_update();
    runner
}

fn workspace_window(fixture: &Fixture, size: (f32, f32), scale: f32) -> TestingRunner {
    window(
        gvade::app(git_cli(), Some(fixture.state_file.clone())),
        size,
        scale,
    )
}

/// The bounds of the element whose accessibility label is `name`.
fn bounds(runner: &TestingRunner, scale: f32, name: &str) -> Option<Bounds> {
    runner.find(|node, element| {
        (element.accessibility().builder.label() == Some(name)).then(|| {
            let area = node.layout().area;
            Bounds {
                left: area.min_x() / scale,
                top: area.min_y() / scale,
                right: area.max_x() / scale,
                bottom: area.max_y() / scale,
            }
        })
    })
}

fn region(runner: &TestingRunner, scale: f32, name: &str) -> Bounds {
    bounds(runner, scale, name).unwrap_or_else(|| panic!("region {name:?} missing"))
}

fn shows(runner: &TestingRunner, text: &str) -> bool {
    runner
        .find(|_, element| Label::try_downcast(element).filter(|label| label.text == text))
        .is_some()
}

#[test]
fn the_regions_fit_every_window_size_and_scale() {
    let fixture = fixture();
    for size in SIZES {
        for scale in SCALES {
            let at = format!("{size:?} at scale {scale}");
            let runner = workspace_window(&fixture, size, scale);
            let sidebar = region(&runner, scale, strings::SIDEBAR);
            let header = region(&runner, scale, strings::HEADER);
            let tree = region(&runner, scale, strings::TREE);
            let view = region(&runner, scale, strings::FILE_VIEW);
            let all = [sidebar, header, tree, view];
            for (index, one) in all.iter().enumerate() {
                assert!(
                    one.left > -0.5
                        && one.top > -0.5
                        && one.right < size.0 + 0.5
                        && one.bottom < size.1 + 0.5
                        && one.width() > 0.
                        && one.bottom > one.top,
                    "region {index} is not inside the window, {at}: {one:?}"
                );
                for other in &all[index + 1..] {
                    assert!(!one.overlaps(*other), "{one:?} overlaps {other:?}, {at}");
                }
            }

            let sidebar_width = if size.0 < tokens::BARRA_LATERAL_CORTE_ANCHO {
                tokens::ESPACIO_56
            } else {
                tokens::BARRA_LATERAL_ANCHO
            };
            assert!(near(sidebar.width(), sidebar_width), "{at}: {sidebar:?}");
            assert!(near(sidebar.left, 0.) && near(sidebar.top, 0.), "{at}");
            assert!(near(sidebar.bottom, size.1), "{at}: {sidebar:?}");
            assert!(near(header.left, sidebar.right), "{at}: {header:?}");
            assert!(near(header.top, 0.) && near(header.right, size.0), "{at}");
            assert!(
                header.bottom - header.top >= tokens::OBJETIVO_TACTIL,
                "the header is lower than a touch target, {at}: {header:?}"
            );
            assert!(near(tree.left, sidebar.right), "{at}: {tree:?}");
            assert!(near(tree.width(), tokens::ARBOL_ANCHO), "{at}: {tree:?}");
            assert!(near(tree.top, header.bottom), "{at}: {tree:?}");
            assert!(near(tree.bottom, size.1), "{at}: {tree:?}");
            assert!(near(view.left, tree.right), "{at}: {view:?}");
            assert!(near(view.right, size.0), "{at}: {view:?}");
            assert!(near(view.top, header.bottom), "{at}: {view:?}");
            assert!(near(view.bottom, size.1), "{at}: {view:?}");

            let handle = region(&runner, scale, strings::RESIZE_TREE);
            assert!(near(handle.width(), tokens::OBJETIVO_TACTIL), "{at}");
            assert!(near(handle.left, tree.right), "{at}: {handle:?}");
            assert!(near(handle.top, tree.top), "{at}: {handle:?}");
            assert!(near(handle.bottom, size.1), "{at}: {handle:?}");
        }
    }
}

#[test]
fn the_sidebar_folds_below_the_breakpoint_only() {
    let fixture = fixture();
    let cut = tokens::BARRA_LATERAL_CORTE_ANCHO;
    for (width, expected) in [
        (cut - 1., tokens::ESPACIO_56),
        (cut, tokens::BARRA_LATERAL_ANCHO),
    ] {
        let runner = workspace_window(&fixture, (width, 800.), 1.);
        let sidebar = region(&runner, 1., strings::SIDEBAR);
        assert!(near(sidebar.width(), expected), "{width}: {sidebar:?}");
        // The folded strip has no room for the placeholder name.
        assert_eq!(shows(&runner, strings::SIDEBAR), width >= cut, "{width}");
    }
}

/// The tree's width after what `drag` does, starting from the middle of the handle.
fn tree_after(scale: f32, drag: impl FnOnce(&mut TestingRunner, f64, f64)) -> f32 {
    let fixture = fixture();
    let mut runner = workspace_window(&fixture, (1280., 800.), scale);
    let handle = region(&runner, scale, strings::RESIZE_TREE);
    // Events take physical coordinates.
    let x = f64::from((handle.left + handle.right) / 2. * scale);
    let y = f64::from((handle.top + handle.bottom) / 2. * scale);
    drag(&mut runner, x, y);
    runner.sync_and_update();
    let tree = region(&runner, scale, strings::TREE);
    let view = region(&runner, scale, strings::FILE_VIEW);
    assert!(near(view.left, tree.right), "{tree:?} {view:?}");
    assert!(near(view.right, 1280.), "{view:?}");
    tree.width()
}

fn mouse_drag(scale: f32, logical: f64) -> f32 {
    tree_after(scale, |runner, x, y| {
        let to = (x + logical * f64::from(scale), y);
        runner.press_cursor((x, y));
        runner.move_cursor(to);
        runner.release_cursor(to);
    })
}

#[test]
fn dragging_the_handle_resizes_the_tree_within_its_limits() {
    for scale in SCALES {
        for (moved, expected) in [
            (100., tokens::ARBOL_ANCHO + 100.),
            (-50., tokens::ARBOL_ANCHO - 50.),
            (900., tokens::ARBOL_MAXIMO_ANCHO),
            (-250., tokens::ARBOL_MINIMO_ANCHO),
        ] {
            let width = mouse_drag(scale, moved);
            assert!(
                near(width, expected),
                "{moved} at scale {scale}: {width}, expected {expected}"
            );
        }
    }
}

#[test]
fn the_whole_touch_target_of_the_handle_drags() {
    for offset in [-21., 21.] {
        let width = tree_after(1., |runner, x, y| {
            runner.press_cursor((x + offset, y));
            runner.move_cursor((x + offset + 60., y));
            runner.release_cursor((x + offset + 60., y));
        });
        assert!(near(width, tokens::ARBOL_ANCHO + 60.), "{offset}: {width}");
    }
}

#[test]
fn the_handle_lies_over_the_file_view_only_not_among_the_overlays() {
    let fixture = fixture();
    let runner = workspace_window(&fixture, (1280., 800.), 1.);
    let layer = runner.find(|_, element| {
        (element.accessibility().builder.label() == Some(strings::RESIZE_TREE))
            .then(|| element.layer())
    });
    assert!(
        matches!(layer, Some(Layer::Relative(climb)) if climb > 100),
        "{layer:?}"
    );
}

#[test]
fn a_touch_drags_the_handle() {
    let width = tree_after(2., |runner, x, y| {
        runner.press_touch((x, y));
        runner.move_touch((x + 120., y));
        runner.release_touch((x + 120., y));
    });
    assert!(near(width, tokens::ARBOL_ANCHO + 60.), "{width}");
}

#[test]
fn a_drag_past_a_limit_comes_back_with_the_pointer() {
    let width = tree_after(1., |runner, x, y| {
        runner.press_cursor((x, y));
        runner.move_cursor((x + 600., y));
        runner.move_cursor((x + 30., y));
        runner.release_cursor((x + 30., y));
    });
    assert!(near(width, tokens::ARBOL_ANCHO + 30.), "{width}");
}

#[test]
fn the_tree_moves_only_while_the_handle_is_held() {
    // A released handle stays where it was left.
    let width = tree_after(1., |runner, x, y| {
        runner.press_cursor((x, y));
        runner.move_cursor((x + 40., y));
        runner.release_cursor((x + 40., y));
        runner.move_cursor((x + 150., y));
    });
    assert!(near(width, tokens::ARBOL_ANCHO + 40.), "{width}");
    // A drag that starts elsewhere does nothing, also across the handle.
    let width = tree_after(1., |runner, x, y| {
        runner.press_cursor((x + 200., y));
        runner.move_cursor((x, y));
        runner.move_cursor((x + 60., y));
        runner.release_cursor((x + 60., y));
    });
    assert!(near(width, tokens::ARBOL_ANCHO), "{width}");
}

#[test]
fn the_welcome_screen_has_no_workspace_regions() {
    let dir = scratch();
    let runner = window(
        gvade::app(git_cli(), Some(empty_state(dir.path()))),
        (1280., 800.),
        1.,
    );
    assert!(shows(&runner, &gvade_core::banner()), "no placeholder");
    for name in [strings::SIDEBAR, strings::TREE, strings::FILE_VIEW] {
        assert!(bounds(&runner, 1., name).is_none(), "{name} is shown");
    }
}

/// Real git that notes the thread of each listing.
#[derive(Default)]
struct Recording {
    git: GitCli,
    listings: Mutex<Vec<ThreadId>>,
}

impl Git for Recording {
    fn top_level(&self, path: &Path) -> Result<PathBuf, GitError> {
        self.git.top_level(path)
    }

    fn is_bare(&self, path: &Path) -> Result<bool, GitError> {
        self.git.is_bare(path)
    }

    fn is_linked_worktree(&self, root: &Path) -> bool {
        self.git.is_linked_worktree(root)
    }

    fn head(&self, root: &Path) -> Result<Head, GitError> {
        self.git.head(root)
    }

    fn last_commit_time(&self, root: &Path) -> Result<Option<SystemTime>, GitError> {
        self.git.last_commit_time(root)
    }

    fn files(&self, root: &Path) -> Result<Vec<PathBuf>, GitError> {
        self.listings
            .lock()
            .expect("the list")
            .push(thread::current().id());
        self.git.files(root)
    }
}

/// Runs the interface until `done`, for at most ten seconds.
fn wait(runner: &mut TestingRunner, what: &str, done: impl Fn(&TestingRunner) -> bool) {
    let started = Instant::now();
    while !done(runner) {
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "timed out waiting for {what}"
        );
        runner.poll_n(Duration::from_millis(5), 1);
    }
}

#[test]
fn the_app_runs_the_jobs_off_the_ui_thread() {
    let fixture = fixture();
    let recording = Arc::new(Recording::default());
    let mut runner = window(
        gvade::app(recording.clone(), Some(fixture.state_file.clone())),
        (1280., 800.),
        1.,
    );
    wait(&mut runner, "the listing", |_| {
        !recording.listings.lock().expect("the list").is_empty()
    });
    let threads = recording.listings.lock().expect("the list").clone();
    assert!(!threads.contains(&thread::current().id()), "{threads:?}");
}

#[test]
fn the_answers_of_the_jobs_reach_the_model_also_for_later_actions() {
    let fixture = fixture();
    let state_file = fixture.state_file.clone();
    // Shows how many rows the tree of the active workspace has; a press refreshes it.
    let probe = move || {
        let mut model = gvade::use_model(&git_cli(), Some(&state_file));
        let text = match model.read().active() {
            Some(open) if matches!(open.status, Status::Ready(_)) => {
                format!("rows {}", open.tree.rows().len())
            }
            _ => "waiting".to_owned(),
        };
        rect()
            .expanded()
            .on_press(move |_| model.write().refresh())
            .child(label().text(text))
            .into_element()
    };
    let mut runner = window(probe, (500., 500.), 1.);
    wait(&mut runner, "the first scan", |runner| {
        shows(runner, "rows 1")
    });
    write(&fixture.root, "second.txt", "more\n");
    runner.click_cursor((250., 250.));
    wait(&mut runner, "the refresh", |runner| shows(runner, "rows 2"));
}

#[test]
fn with_the_tree_hidden_the_view_takes_its_room_at_every_size_and_scale() {
    let fixture = fixture();
    for size in SIZES {
        for scale in SCALES {
            let at = format!("{size:?} at scale {scale}");
            let mut runner = workspace_window(&fixture, size, scale);
            runner.send_event(PlatformEvent::Keyboard {
                name: KeyboardEventName::KeyDown,
                key: Key::Character("b".into()),
                code: Code::Unidentified,
                modifiers: Modifiers::ctrl_or_meta(),
            });
            runner.sync_and_update();
            runner.sync_and_update();
            for name in [strings::TREE, strings::RESIZE_TREE] {
                assert!(bounds(&runner, scale, name).is_none(), "{name}, {at}");
            }
            let sidebar = region(&runner, scale, strings::SIDEBAR);
            let header = region(&runner, scale, strings::HEADER);
            let view = region(&runner, scale, strings::FILE_VIEW);
            assert!(near(sidebar.left, 0.) && near(sidebar.top, 0.), "{at}");
            assert!(near(sidebar.bottom, size.1), "{at}: {sidebar:?}");
            assert!(
                near(header.left, sidebar.right) && near(header.top, 0.),
                "{at}"
            );
            assert!(near(header.right, size.0), "{at}: {header:?}");
            assert!(near(view.left, sidebar.right), "{at}: {view:?}");
            assert!(near(view.top, header.bottom), "{at}: {view:?}");
            assert!(
                near(view.right, size.0) && near(view.bottom, size.1),
                "{at}"
            );
        }
    }
}

#[test]
fn the_welcome_screen_fits_every_window_size_and_scale() {
    let fixture = fixture();
    let mut model = Model::load(git_cli(), Some(fixture.state_file.clone()));
    let root = model
        .state()
        .active_workspace()
        .expect("active")
        .to_path_buf();
    model.close(&root);
    drop(model);
    let names = [
        strings::OPEN_FOLDER,
        strings::PATH_FIELD,
        strings::OPEN,
        strings::FILTER_FIELD,
        "project",
    ];
    for size in SIZES {
        for scale in SCALES {
            let at = format!("{size:?} at scale {scale}");
            let runner = workspace_window(&fixture, size, scale);
            let all: Vec<Bounds> = names.map(|name| region(&runner, scale, name)).into();
            for (index, one) in all.iter().enumerate() {
                assert!(
                    one.left > -0.5
                        && one.top > -0.5
                        && one.right < size.0 + 0.5
                        && one.bottom < size.1 + 0.5
                        && one.width() >= tokens::OBJETIVO_TACTIL - 0.5
                        && one.bottom - one.top >= tokens::OBJETIVO_TACTIL - 0.5,
                    "{} is cut, {at}: {one:?}",
                    names[index]
                );
                for other in &all[index + 1..] {
                    assert!(!one.overlaps(*other), "{one:?} overlaps {other:?}, {at}");
                }
            }
        }
    }
}

#[test]
fn the_widest_tree_in_the_smallest_window_leaves_room_for_the_view() {
    let fixture = fixture();
    let size = SIZES[0];
    for scale in SCALES {
        let mut runner = workspace_window(&fixture, size, scale);
        let handle = region(&runner, scale, strings::RESIZE_TREE);
        let y = f64::from((handle.top + handle.bottom) / 2. * scale);
        let from = f64::from((handle.left + 2.) * scale);
        let to = f64::from(size.0 * scale);
        runner.press_cursor((from, y));
        runner.move_cursor((to, y));
        runner.release_cursor((to, y));
        runner.sync_and_update();
        runner.sync_and_update();
        let tree = region(&runner, scale, strings::TREE);
        let view = region(&runner, scale, strings::FILE_VIEW);
        assert!(near(tree.width(), tokens::ARBOL_MAXIMO_ANCHO), "{tree:?}");
        assert!(
            near(view.left, tree.right) && near(view.right, size.0),
            "{view:?}"
        );
        assert!(view.width() >= tokens::OBJETIVO_TACTIL, "{view:?}");
    }
}
