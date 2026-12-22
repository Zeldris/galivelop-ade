//! The terminal panel (T10), headless: it toggles, its height clamps and is kept in the state file, and each place
//! has its own terminal in the brand colours.

// The same repositories as the core's tests.
#[path = "../../gvade-core/tests/common/mod.rs"]
mod common;

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use common::*;
use freya::engine::prelude::{Image, SkColor, raster_n32_premul};
use freya::prelude::*;
use freya::terminal::{TerminalBackend, TerminalError, TerminalHandle, TerminalOutput};
use freya_testing::prelude::*;
use gvade::model::{Model, SharedGit};
use gvade::strings;
use gvade::views::terminal_panel::{
    MAX_SHARE, MIN_HEIGHT, SCROLLBACK, START_HEIGHT, TerminalFocus, open, restarts, styled,
};
use gvade::views::workspace::Workspace as WorkspaceView;
use gvade_core::git::GitCli;
use gvade_core::session::SessionRecord;
use gvade_core::state::{AppState, StateFile};
use gvade_core::terminal::Place;
use gvade_core::tokens::{CLARO, ESPACIO_56, OSCURO, Rgba};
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
    while bounds(&runner, strings::TERMINAL()).is_none() {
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
    let panel = bounds(runner, strings::TERMINAL_PANEL()).expect("panel");
    panel.3 - panel.1
}

fn press_button(runner: &mut TestingRunner) {
    let button = bounds(runner, strings::TERMINAL()).expect("button");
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
    let handle = bounds(runner, strings::RESIZE_TERMINAL()).expect("handle");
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
    assert_eq!(bounds(&runner, strings::TERMINAL_PANEL()), None);
    for toggle in [press_shortcut, press_button] {
        toggle(&mut runner);
        let panel = bounds(&runner, strings::TERMINAL_PANEL()).expect("opens");
        let button = bounds(&runner, strings::TERMINAL()).expect("button");
        let view = bounds(&runner, strings::FILE_VIEW()).expect("view");
        assert!((height(&runner) - START_HEIGHT).abs() < 0.5);
        assert!(
            view.3 <= panel.1 + 0.5,
            "below the view: {view:?} {panel:?}"
        );
        assert!(panel.3 <= button.1 + 0.5, "above the strip: {button:?}");
        assert!(button.3 <= SIZE.1 && button.2 > SIZE.0 - 60., "{button:?}");
        toggle(&mut runner);
        assert_eq!(bounds(&runner, strings::TERMINAL_PANEL()), None);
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
    let view = bounds(&runner, strings::FILE_VIEW()).expect("view");
    assert!(view.1 >= ESPACIO_56 - 0.5);
    let button = bounds(&runner, strings::TERMINAL()).expect("button");
    assert!(button.3 <= SIZE.1, "the strip stays: {button:?}");

    drag(&mut runner, 100.);
    let kept = height(&runner);
    assert!((kept - (most - 100.)).abs() < 0.5, "{kept}");

    let mut again = start(&state_file);
    // Open or closed is not kept.
    assert_eq!(bounds(&again, strings::TERMINAL_PANEL()), None);
    press_button(&mut again);
    assert!((height(&again) - kept).abs() < 0.5, "{}", height(&again));
}

/// The labels inside the panel that read `text`.
fn titled(runner: &TestingRunner, text: &str) -> bool {
    let panel = bounds(runner, strings::TERMINAL_PANEL()).expect("panel");
    runner
        .find(|node, element| {
            let area = node.layout().area;
            Label::try_downcast(element)
                .filter(|label| label.text == text && area.min_y() >= panel.1 - 0.5)
                .filter(|_| area.max_y() <= panel.3 + 0.5)
        })
        .is_some()
}

/// The workspace screen over the model it hands back, which the test drives.
fn driven(state_file: &StateFile) -> (TestingRunner, State<Model>) {
    let shared = Rc::new(Cell::new(None));
    let (handed, state_file) = (shared.clone(), state_file.clone());
    let app = move || {
        let model = gvade::use_model(&git_cli(), Some(&state_file));
        handed.set(Some(model));
        let tree_width = use_state(|| 240.);
        let tree_hidden = use_state(|| false);
        WorkspaceView {
            tree_width,
            tree_hidden,
        }
        .into_element()
    };
    let (mut runner, ()) = TestingRunner::new(app, SIZE.into(), |_| {}, 1.);
    settle(&mut runner);
    (runner, shared.get().expect("model"))
}

#[cfg(unix)]
fn shown_terminal(model: State<Model>) -> (Place, TerminalHandle) {
    let model = model.peek();
    let (place, _) = model.terminal_place().expect("a place");
    let started = model.terminal(&place).expect("started").clone();
    (place, started.expect("runs"))
}

/// A workspace `alpha` with a session `work`, and a workspace `beta`, with `alpha` active.
fn two_places() -> (TempDir, StateFile, PathBuf, PathBuf) {
    let dir = scratch();
    let root = |name| {
        Workspace::open(&GitCli::default(), &repo(dir.path(), name))
            .expect("opens")
            .root
    };
    let (alpha, beta) = (root("alpha"), root("beta"));
    let worktree = dir.path().join("work");
    std::fs::create_dir(&worktree).expect("made");
    let mut state = AppState::default();
    state.open_workspace(beta.clone());
    state.open_workspace(alpha.clone());
    state.add_session(SessionRecord {
        id: "one".to_owned(),
        name: "work".to_owned(),
        agent: "fake".to_owned(),
        workspace_root: alpha.clone(),
        worktree,
        branch: "claude/work".to_owned(),
        base_commit: "0".repeat(40),
        base_branch: None,
        created: std::time::UNIX_EPOCH,
        ended: None,
        state: None,
        agent_session_id: None,
    });
    let state_file = StateFile::at(dir.path().join("config").join("recent.json"));
    state_file.save(&state).expect("saved");
    (dir, state_file, alpha, beta)
}

// A real shell, with the Unix `printf` and `sleep`.
#[cfg(unix)]
#[test]
fn each_place_keeps_its_own_running_terminal_and_the_title_names_it() {
    let (_dir, state_file, alpha, beta) = two_places();
    let (mut runner, mut model) = driven(&state_file);
    model.write().toggle_terminal();
    settle(&mut runner);
    let (place, first) = shown_terminal(model);
    assert_eq!(place, Place::Workspace(alpha.clone()));
    assert!(titled(&runner, "alpha"));

    model.write().open_session("one");
    settle(&mut runner);
    let (place, session) = shown_terminal(model);
    assert!(matches!(place, Place::Session(_)), "{place:?}");
    assert!(titled(&runner, "work"));
    assert!(session != first);

    model.write().switch(&beta);
    settle(&mut runner);
    assert!(titled(&runner, "beta"));
    let (_, other) = shown_terminal(model);
    assert!(other != first && other != session);

    model.write().toggle_terminal();
    settle(&mut runner);
    model.write().switch(&alpha);
    settle(&mut runner);
    // Closed and switched back: the shell and its reader are still running. The command sets the window title,
    // which the echo of what is typed cannot do, and sleeps so that no prompt sets another.
    first
        .write(b"printf '\\033]0;alive-%s\\007' yes; sleep 30\r")
        .expect("written");
    let started = Instant::now();
    while first.title().as_deref() != Some("alive-yes") {
        assert!(
            started.elapsed() < Duration::from_secs(60),
            "no answer: {:?}",
            first.title()
        );
        runner.poll_n(Duration::from_millis(5), 1);
    }
    model.write().toggle_terminal();
    settle(&mut runner);
    assert!(shown_terminal(model).1 == first);
}

#[test]
fn a_folder_that_is_gone_says_why_and_no_place_is_handled() {
    let (_dir, state_file, alpha, beta) = two_places();
    std::fs::remove_dir_all(&alpha).expect("removed");
    let (mut runner, mut model) = driven(&state_file);
    model.write().toggle_terminal();
    settle(&mut runner);
    let why = model
        .peek()
        .terminal(&Place::Workspace(alpha.clone()))
        .and_then(|started| started.as_ref().err().cloned())
        .expect("failed");
    assert!(why.contains("does not exist"), "{why}");
    assert!(titled(
        &runner,
        &format!("{} {why}", strings::TERMINAL_FAILED())
    ));

    model.write().close(&alpha);
    model.write().close(&beta);
    settle(&mut runner);
    assert!(model.peek().terminal_place().is_none());
    assert!(titled(&runner, strings::NO_TERMINAL_PLACE()));
}

/// A program that writes `output` once and then stays.
struct Script {
    output: Vec<u8>,
    kept: Option<TerminalOutput>,
}

impl TerminalBackend for Script {
    fn start(&mut self, output: TerminalOutput) -> Result<(), TerminalError> {
        output.write(self.output.clone())?;
        self.kept = Some(output);
        Ok(())
    }

    fn write(&mut self, _data: &[u8]) -> Result<(), TerminalError> {
        Ok(())
    }

    fn resize(&mut self, _rows: u16, _cols: u16) {}
}

/// Mounts the styled terminal of a [`Script`] writing `output`; hands back the terminal and its cell size.
fn scripted(
    output: Vec<u8>,
    brand: gvade_core::tokens::Terminal,
) -> (TestingRunner, TerminalHandle, (f32, f32)) {
    let handle = Rc::new(RefCell::new(None));
    let cell = Rc::new(Cell::new((0., 0.)));
    let (handed, measured) = (handle.clone(), cell.clone());
    let app = move || {
        let terminal = use_hook(|| {
            let script = Script {
                output: output.clone(),
                kept: None,
            };
            let terminal = open(script).expect("starts");
            *handed.borrow_mut() = Some(terminal.clone());
            terminal
        });
        let measured = measured.clone();
        styled(terminal, brand)
            .on_measured(move |size| measured.set(size))
            .into_element()
    };
    let (mut runner, ()) = TestingRunner::new(app, SIZE.into(), |_| {}, 1.);
    settle(&mut runner);
    let terminal = handle.borrow().clone().expect("mounted");
    (runner, terminal, cell.get())
}

fn pixel(runner: &mut TestingRunner, at: (f32, f32)) -> SkColor {
    let image = Image::from_encoded(runner.render()).expect("decodes");
    let mut surface = raster_n32_premul((SIZE.0 as i32, SIZE.1 as i32)).expect("surface");
    surface.canvas().draw_image(&image, (0, 0), None);
    let pixels = surface.peek_pixels().expect("pixels");
    pixels.get_color((at.0 as i32, at.1 as i32))
}

fn sk(c: Rgba) -> SkColor {
    SkColor::from_argb(c.a, c.r, c.g, c.b)
}

#[test]
fn cells_and_cursor_are_painted_with_the_brand_of_each_theme() {
    for theme in [OSCURO, CLARO] {
        let brand = theme.terminal;
        // A green cell, then the cursor on the next one.
        let (mut runner, _terminal, (wide, tall)) = scripted(b"\x1b[42m \x1b[0m".to_vec(), brand);
        let middle = |column: f32| ((column + 0.5) * wide, tall / 2.);
        assert_eq!(pixel(&mut runner, middle(0.)), sk(brand.ansi[2]));
        assert_eq!(pixel(&mut runner, middle(1.)), sk(brand.cursor));
        assert_eq!(pixel(&mut runner, middle(3.)), sk(brand.background));
    }
}

#[test]
fn the_scrollback_keeps_five_thousand_lines() {
    let lines = "x\r\n".repeat(SCROLLBACK + 100).into_bytes();
    let (_runner, terminal, _) = scripted(lines, OSCURO.terminal);
    assert_eq!(SCROLLBACK, 5_000);
    assert_eq!(terminal.term().history_size(), SCROLLBACK);
}

fn ctrl() -> Modifiers {
    Modifiers::CONTROL
}

fn shift_ctrl() -> Modifiers {
    Modifiers::CONTROL | Modifiers::SHIFT
}

#[test]
fn every_key_goes_to_the_shell_but_the_four_of_the_ade() {
    use gvade::views::terminal_panel::{TerminalKey, terminal_key};
    let letter = |text: &str| Key::Character(text.into());
    for text in ["c", "w", "b", "n", "o", "i"] {
        assert_eq!(
            terminal_key(&letter(text), Code::Unidentified, ctrl()),
            TerminalKey::Shell,
            "Ctrl+{text}"
        );
    }
    for key in [NamedKey::Escape, NamedKey::F5] {
        assert_eq!(
            terminal_key(&Key::Named(key), Code::Unidentified, Modifiers::empty()),
            TerminalKey::Shell
        );
    }
    let copy = terminal_key(&letter("C"), Code::KeyC, shift_ctrl());
    assert_eq!(copy, TerminalKey::Copy);
    let paste = terminal_key(&letter("V"), Code::KeyV, shift_ctrl());
    assert_eq!(paste, TerminalKey::Paste);
    // By character, and by the physical key when a dead key types nothing (Q-303).
    assert_eq!(
        terminal_key(&letter("`"), Code::Unidentified, ctrl()),
        TerminalKey::Window
    );
    assert_eq!(
        terminal_key(&Key::Named(NamedKey::Unidentified), Code::Backquote, ctrl()),
        TerminalKey::Window
    );
    let tab = Key::Named(NamedKey::Tab);
    assert_eq!(terminal_key(&tab, Code::Tab, ctrl()), TerminalKey::Window);
    assert_eq!(
        terminal_key(&tab, Code::Tab, shift_ctrl()),
        TerminalKey::Window
    );
}

#[test]
fn only_web_links_open() {
    use gvade::views::terminal_panel::openable;
    assert!(openable("https://example.org/a"));
    assert!(openable("http://example.org"));
    assert!(!openable("file:///etc/passwd"));
    assert!(!openable("javascript:alert(1)"));
}

#[test]
fn with_the_terminal_focused_the_window_keeps_only_its_four_keys() {
    use gvade::views::keyboard::{Shortcut, window_key};
    let letter = |text: &str| Key::Character(text.into());
    let (w, esc) = (letter("w"), Key::Named(NamedKey::Escape));
    assert_eq!(
        window_key(&w, Code::KeyW, ctrl(), false),
        Some(Shortcut::CloseWorkspace)
    );
    assert_eq!(window_key(&w, Code::KeyW, ctrl(), true), None);
    assert_eq!(
        window_key(&esc, Code::Escape, Modifiers::empty(), true),
        None
    );
    assert_eq!(
        window_key(
            &Key::Named(NamedKey::Unidentified),
            Code::Backquote,
            ctrl(),
            true
        ),
        Some(Shortcut::ToggleTerminal)
    );
}

/// Sends a key to the window.
fn send_key(runner: &mut TestingRunner, key: Key, code: Code, modifiers: Modifiers) {
    for name in [KeyboardEventName::KeyDown, KeyboardEventName::KeyUp] {
        runner.send_event(PlatformEvent::Keyboard {
            name,
            key: key.clone(),
            code,
            modifiers,
        });
        settle(runner);
    }
}

#[test]
fn with_the_focus_in_the_terminal_ctrl_w_and_escape_stay_in_it_and_the_backquote_does_not() {
    let (_dir, state_file) = place();
    let mut runner = start(&state_file);
    press_shortcut(&mut runner);
    assert!(bounds(&runner, strings::TERMINAL_PANEL()).is_some(), "open");
    let panel = bounds(&runner, strings::TERMINAL_PANEL()).expect("panel");
    let inside = (
        f64::from((panel.0 + panel.2) / 2.),
        f64::from(panel.3 - 20.),
    );
    runner.move_cursor(inside);
    runner.click_cursor(inside);
    settle(&mut runner);
    // Ctrl+W would ask to close the workspace: it must not.
    send_key(&mut runner, Key::Character("w".into()), Code::KeyW, ctrl());
    send_key(
        &mut runner,
        Key::Named(NamedKey::Escape),
        Code::Escape,
        Modifiers::empty(),
    );
    assert!(
        bounds(&runner, strings::TERMINAL_PANEL()).is_some(),
        "still there"
    );
    // The backquote is the ADE's even there, by the physical key too.
    send_key(
        &mut runner,
        Key::Named(NamedKey::Unidentified),
        Code::Backquote,
        ctrl(),
    );
    assert!(
        bounds(&runner, strings::TERMINAL_PANEL()).is_none(),
        "closed"
    );
}

#[test]
fn opening_the_panel_focuses_the_terminal_without_a_click() {
    let (_dir, state_file) = place();
    let mut runner = start(&state_file);
    press_shortcut(&mut runner);
    assert!(bounds(&runner, strings::TERMINAL_PANEL()).is_some(), "open");
    // No click: Ctrl+W is the shell's only if the terminal already has the focus, else it asks to close the workspace.
    send_key(&mut runner, Key::Character("w".into()), Code::KeyW, ctrl());
    assert!(
        bounds(&runner, strings::TERMINAL_PANEL()).is_some(),
        "the window took Ctrl+W: the terminal had no focus"
    );
}

/// The workspace screen under a focusable strip, where the person has the focus once they press it, with the model and
/// whether the terminal has the focus.
fn driven_under_a_strip(
    state_file: &StateFile,
) -> (TestingRunner, State<Model>, Memo<Focus>, Memo<Focus>) {
    let shared = Rc::new(Cell::new(None));
    let (handed, state_file) = (shared.clone(), state_file.clone());
    let app = move || {
        let model = gvade::use_model(&git_cli(), Some(&state_file));
        let (strip, terminal) = (use_a11y(), use_a11y());
        use_provide_context(|| TerminalFocus(terminal));
        handed.set(Some((model, use_focus(strip), use_focus(terminal))));
        let tree_width = use_state(|| 240.);
        let tree_hidden = use_state(|| false);
        rect()
            .child(
                rect()
                    .a11y_id(strip)
                    .a11y_focusable(true)
                    .width(Size::fill())
                    .height(Size::px(40.))
                    .on_press(move |_| strip.request_focus()),
            )
            .child(WorkspaceView {
                tree_width,
                tree_hidden,
            })
            .into_element()
    };
    let (mut runner, ()) = TestingRunner::new(app, SIZE.into(), |_| {}, 1.);
    settle(&mut runner);
    let (model, strip, terminal) = shared.get().expect("handed");
    (runner, model, strip, terminal)
}

/// Waits until `focus` is of its node: the other tests of the binary may slow a fixed wait.
fn wait_for_focus(runner: &mut TestingRunner, focus: Memo<Focus>, why: &str) {
    let started = Instant::now();
    while !focus.peek().is_focused() {
        assert!(
            started.elapsed() < Duration::from_secs(60),
            "no focus: {why}"
        );
        settle(runner);
    }
}

#[test]
fn another_place_with_the_panel_open_does_not_take_the_focus_for_its_terminal() {
    let (_dir, state_file, _alpha, _beta) = two_places();
    let (mut runner, mut model, strip, terminal) = driven_under_a_strip(&state_file);
    model.write().toggle_terminal();
    wait_for_focus(&mut runner, terminal, "open: the terminal's");
    runner.click_cursor((20., 20.));
    wait_for_focus(&mut runner, strip, "pressed: the strip's");

    // A place whose terminal starts now, and one whose terminal was already running.
    model.write().open_session("one");
    settle(&mut runner);
    assert!(titled(&runner, "work"));
    assert!(
        strip.peek().is_focused(),
        "the session's terminal stole the focus"
    );
    model.write().close_session_pane();
    settle(&mut runner);
    assert!(titled(&runner, "alpha"));
    assert!(
        strip.peek().is_focused(),
        "the workspace's terminal stole the focus"
    );

    // Opening the panel again is asking for its terminal.
    model.write().toggle_terminal();
    settle(&mut runner);
    model.write().toggle_terminal();
    wait_for_focus(&mut runner, terminal, "open again: the terminal's");
}

#[test]
fn enter_restarts_only_once_the_shell_ended() {
    let enter = Key::Named(NamedKey::Enter);
    assert!(restarts(&enter, Modifiers::empty(), true));
    assert!(!restarts(&enter, Modifiers::empty(), false), "running");
    assert!(!restarts(&enter, ctrl(), true), "a chord");
    assert!(!restarts(
        &Key::Character("a".into()),
        Modifiers::empty(),
        true
    ));
}

fn press_named(runner: &mut TestingRunner, name: &str) {
    let button = bounds(runner, name).expect("button");
    let middle = (
        f64::from((button.0 + button.2) / 2.),
        f64::from((button.1 + button.3) / 2.),
    );
    runner.move_cursor(middle);
    runner.click_cursor(middle);
    settle(runner);
}

#[test]
fn a_failed_start_says_why_and_restart_tries_again_without_touching_the_other_place() {
    let (_dir, state_file, alpha, beta) = two_places();
    let gone = alpha.with_extension("away");
    std::fs::rename(&alpha, &gone).expect("moved");
    let (mut runner, mut model) = driven(&state_file);
    model.write().toggle_terminal();
    settle(&mut runner);
    let why = model
        .peek()
        .terminal(&Place::Workspace(alpha.clone()))
        .and_then(|started| started.as_ref().err().cloned())
        .expect("failed");
    assert!(why.contains("does not exist"), "{why}");
    assert!(
        bounds(&runner, strings::RESTART()).is_some(),
        "Restart shown"
    );
    assert!(model.peek().terminal(&Place::Workspace(beta)).is_none());
    // Still gone: Restart fails again, with the same reason, and nothing restarts by itself.
    press_named(&mut runner, strings::RESTART());
    let again = model
        .peek()
        .terminal(&Place::Workspace(alpha.clone()))
        .and_then(|started| started.as_ref().err().cloned())
        .expect("failed again");
    assert!(again.contains("does not exist"), "{again}");
    #[cfg(unix)]
    {
        std::fs::rename(&gone, &alpha).expect("back");
        settle(&mut runner);
        assert!(
            model
                .peek()
                .terminal(&Place::Workspace(alpha.clone()))
                .is_some_and(Result::is_err)
        );
        press_named(&mut runner, strings::RESTART());
        assert!(
            model
                .peek()
                .terminal(&Place::Workspace(alpha))
                .is_some_and(Result::is_ok)
        );
        assert!(bounds(&runner, strings::RESTART()).is_none(), "running");
    }
}

/// Clicks into the terminal, so that it has the focus.
#[cfg(unix)]
fn click_into_terminal(runner: &mut TestingRunner) {
    let panel = bounds(runner, strings::TERMINAL_PANEL()).expect("panel");
    let at = (
        f64::from((panel.0 + panel.2) / 2.),
        f64::from(panel.1 + (panel.3 - panel.1) / 3.),
    );
    runner.move_cursor(at);
    runner.click_cursor(at);
    settle(runner);
}

#[cfg(unix)]
fn wait_for_the_end(runner: &mut TestingRunner) {
    // Generous: on a loaded machine the shell takes over 10 s to start and read its `exit`.
    let waited = Instant::now();
    while !titled(runner, strings::SHELL_ENDED()) && waited.elapsed() < Duration::from_secs(60) {
        settle(runner);
    }
    assert!(titled(runner, strings::SHELL_ENDED()), "ended line");
}

#[cfg(unix)]
#[test]
fn a_shell_that_ended_keeps_its_screen_and_restart_and_enter_start_a_new_one() {
    let (_dir, state_file, alpha, _beta) = two_places();
    let (mut runner, mut model) = driven(&state_file);
    model.write().toggle_terminal();
    settle(&mut runner);
    let place = Place::Workspace(alpha);
    let first = shown_terminal(model).1;
    assert!(!titled(&runner, strings::SHELL_ENDED()));
    click_into_terminal(&mut runner);
    let enter = |runner: &mut TestingRunner| {
        send_key(
            runner,
            Key::Named(NamedKey::Enter),
            Code::Enter,
            Modifiers::empty(),
        )
    };
    // Enter while it runs goes to the shell, not to a restart.
    enter(&mut runner);
    assert!(shown_terminal(model).1 == first);
    first.write(b"exit\n").expect("written");
    wait_for_the_end(&mut runner);
    assert!(bounds(&runner, strings::RESTART()).is_some(), "Restart");
    assert!(
        shown_terminal(model).1 == first,
        "nothing restarted by itself"
    );
    // Enter after the end starts a new one.
    enter(&mut runner);
    let second = shown_terminal(model).1;
    assert!(second != first, "Enter restarted it");
    assert!(model.peek().terminal(&place).is_some_and(Result::is_ok));
    assert!(!titled(&runner, strings::SHELL_ENDED()));
    // And the Restart action does the same.
    click_into_terminal(&mut runner);
    second.write(b"exit\n").expect("written");
    wait_for_the_end(&mut runner);
    press_named(&mut runner, strings::RESTART());
    assert!(shown_terminal(model).1 != second, "a fresh terminal");
    assert!(!titled(&runner, strings::SHELL_ENDED()));
}

#[cfg(unix)]
#[test]
fn the_ended_state_survives_closing_the_panel_and_switching_place() {
    let (_dir, state_file, _alpha, _beta) = two_places();
    let (mut runner, mut model) = driven(&state_file);
    model.write().toggle_terminal();
    settle(&mut runner);
    let first = shown_terminal(model).1;
    first.write(b"exit\n").expect("written");
    wait_for_the_end(&mut runner);
    // Closed and opened again: the panel mounts anew, the notice is still there.
    model.write().toggle_terminal();
    settle(&mut runner);
    model.write().toggle_terminal();
    settle(&mut runner);
    assert!(titled(&runner, strings::SHELL_ENDED()), "after reopening");
    assert!(bounds(&runner, strings::RESTART()).is_some());
    // Away to the other workspace and back.
    model.write().activate_next();
    settle(&mut runner);
    model.write().activate_previous();
    settle(&mut runner);
    assert!(shown_terminal(model).1 == first);
    assert!(titled(&runner, strings::SHELL_ENDED()), "after switching");
    assert!(bounds(&runner, strings::RESTART()).is_some());
}

#[test]
fn altgr_on_a_character_types_it_and_is_not_a_control_byte() {
    use gvade::views::terminal_panel::{TerminalKey, terminal_key};
    let altgr = Modifiers::CONTROL | Modifiers::ALT;
    let at = Key::Character("@".into());
    assert_eq!(
        terminal_key(&at, Code::Digit2, altgr),
        TerminalKey::Text,
        "AltGr+2 is @, not NUL"
    );
    // Plain Ctrl keeps being the shell's control byte.
    assert_eq!(
        terminal_key(&Key::Character("c".into()), Code::KeyC, ctrl()),
        TerminalKey::Shell
    );
}

#[cfg(unix)]
#[test]
fn the_wheel_scrolls_the_scrollback() {
    let (_dir, state_file, _alpha, _beta) = two_places();
    let (mut runner, mut model) = driven(&state_file);
    model.write().toggle_terminal();
    settle(&mut runner);
    let handle = shown_terminal(model).1;
    handle.write(b"seq 1 300\n").expect("written");
    let waited = Instant::now();
    while handle.term().history_size() < 100 && waited.elapsed() < Duration::from_secs(60) {
        settle(&mut runner);
    }
    let panel = bounds(&runner, strings::TERMINAL_PANEL()).expect("panel");
    let at = (
        f64::from((panel.0 + panel.2) / 2.),
        f64::from(panel.1 + (panel.3 - panel.1) / 2.),
    );
    runner.scroll(at, (0., 3.));
    assert!(handle.term().display_offset() > 0, "scrolled back");
}
