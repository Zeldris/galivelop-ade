//! The empty terminal panel (T10), headless: it toggles, its height clamps and is kept in the state file.

// The same repositories as the core's tests.
#[path = "../../gvade-core/tests/common/mod.rs"]
mod common;

use std::sync::Arc;
use std::time::{Duration, Instant};

use common::*;
use freya::prelude::*;
use freya_testing::prelude::*;
use gvade::model::{Model, SharedGit};
use gvade::strings;
use gvade::views::terminal_panel::{MAX_SHARE, MIN_HEIGHT, START_HEIGHT};
use gvade_core::git::GitCli;
use gvade_core::state::StateFile;
use gvade_core::tokens::ESPACIO_56;
use gvade_core::workspace::Workspace;
use tempfile::TempDir;

/// The window of the tests, the smallest one.
const SIZE: (f32, f32) = (960., 600.);

fn git_cli() -> SharedGit {
    Arc::new(GitCli::default())
}

/// A repository open in the state file of one test.
fn place() -> (TempDir, StateFile) {
    let dir = scratch();
    let root = repo(dir.path(), "alpha");
    let root = Workspace::open(&GitCli::default(), &root)
        .expect("opens")
        .root;
    let state_file = StateFile::at(dir.path().join("config").join("recent.json"));
    let mut model = Model::load(git_cli(), Some(state_file.clone()));
    model.open(&root).expect("opens");
    (dir, state_file)
}

fn start(state_file: &StateFile) -> TestingRunner {
    let app = gvade::app(git_cli(), Some(state_file.clone()));
    let (mut runner, ()) = TestingRunner::new(app, SIZE.into(), |_| {}, 1.);
    runner.sync_and_update();
    let started = Instant::now();
    while bounds(&runner, strings::TERMINAL).is_none() {
        assert!(started.elapsed() < Duration::from_secs(10), "no button");
        runner.poll_n(Duration::from_millis(5), 1);
    }
    settle(&mut runner);
    runner
}

fn settle(runner: &mut TestingRunner) {
    runner.poll(Duration::from_millis(5), Duration::from_millis(100));
    runner.sync_and_update();
}

/// Left, top, right and bottom of the element named `name`.
fn bounds(runner: &TestingRunner, name: &str) -> Option<(f32, f32, f32, f32)> {
    runner.find(|node, element| {
        (element.accessibility().builder.label() == Some(name)).then(|| {
            let area = node.layout().area;
            (area.min_x(), area.min_y(), area.max_x(), area.max_y())
        })
    })
}

fn height(runner: &TestingRunner) -> f32 {
    let panel = bounds(runner, strings::TERMINAL_PANEL).expect("panel");
    panel.3 - panel.1
}

fn press_button(runner: &mut TestingRunner) {
    let button = bounds(runner, strings::TERMINAL).expect("button");
    let middle = (
        f64::from((button.0 + button.2) / 2.),
        f64::from((button.1 + button.3) / 2.),
    );
    runner.move_cursor(middle);
    runner.click_cursor(middle);
    settle(runner);
}

fn press_shortcut(runner: &mut TestingRunner) {
    for name in [KeyboardEventName::KeyDown, KeyboardEventName::KeyUp] {
        runner.send_event(PlatformEvent::Keyboard {
            name,
            key: Key::Character("`".into()),
            code: Code::Unidentified,
            modifiers: Modifiers::ctrl_or_meta(),
        });
        settle(runner);
    }
}

/// Drags the handle by `by` pixels, down when positive.
fn drag(runner: &mut TestingRunner, by: f32) {
    let handle = bounds(runner, strings::RESIZE_TERMINAL).expect("handle");
    let from = (f64::from(handle.0 + 100.), f64::from(handle.1 + 2.));
    let to = (from.0, from.1 + f64::from(by));
    runner.move_cursor(from);
    runner.press_cursor(from);
    runner.move_cursor(to);
    runner.release_cursor(to);
    settle(runner);
}

#[test]
fn closed_at_start_and_toggled_by_the_shortcut_and_the_button() {
    let (_dir, state_file) = place();
    let mut runner = start(&state_file);
    assert_eq!(bounds(&runner, strings::TERMINAL_PANEL), None);
    for toggle in [press_shortcut, press_button] {
        toggle(&mut runner);
        let panel = bounds(&runner, strings::TERMINAL_PANEL).expect("opens");
        let button = bounds(&runner, strings::TERMINAL).expect("button");
        let view = bounds(&runner, strings::FILE_VIEW).expect("view");
        assert!((height(&runner) - START_HEIGHT).abs() < 0.5);
        assert!(
            view.3 <= panel.1 + 0.5,
            "below the view: {view:?} {panel:?}"
        );
        assert!(panel.3 <= button.1 + 0.5, "above the strip: {button:?}");
        assert!(button.3 <= SIZE.1 && button.2 > SIZE.0 - 60., "{button:?}");
        toggle(&mut runner);
        assert_eq!(bounds(&runner, strings::TERMINAL_PANEL), None);
    }
}

#[test]
fn the_height_clamps_at_both_ends_and_survives_a_restart() {
    let (_dir, state_file) = place();
    let mut runner = start(&state_file);
    press_button(&mut runner);

    drag(&mut runner, 500.);
    assert!((height(&runner) - MIN_HEIGHT).abs() < 0.5);

    drag(&mut runner, -1000.);
    // The column is the whole window: the header is part of it.
    let most = (SIZE.1 * MAX_SHARE).round();
    assert!((height(&runner) - most).abs() < 0.5, "{}", height(&runner));
    let view = bounds(&runner, strings::FILE_VIEW).expect("view");
    assert!(view.1 >= ESPACIO_56 - 0.5);
    let button = bounds(&runner, strings::TERMINAL).expect("button");
    assert!(button.3 <= SIZE.1, "the strip stays: {button:?}");

    drag(&mut runner, 100.);
    let kept = height(&runner);
    assert!((kept - (most - 100.)).abs() < 0.5, "{kept}");

    let mut again = start(&state_file);
    // Open or closed is not kept.
    assert_eq!(bounds(&again, strings::TERMINAL_PANEL), None);
    press_button(&mut again);
    assert!((height(&again) - kept).abs() < 0.5, "{}", height(&again));
}
