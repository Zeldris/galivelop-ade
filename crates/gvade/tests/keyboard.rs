//! The keyboard and the focus of the window, headless, over real `git` in temporary folders (T4 done-when 12). The
//! window's own focus event and the native dialog are not reachable here: the first is played by writing the state
//! the window writes, the second by a picker the test answers.

// The same repositories as the core's tests.
#[path = "../../gvade-core/tests/common/mod.rs"]
mod common;

use std::cell::RefCell;
use std::future::poll_fn;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::task::{Poll, Waker};
use std::time::{Duration, Instant};

use common::*;
use freya::prelude::*;
use freya_testing::prelude::*;
use gvade::model::{Model, SharedGit};
use gvade::strings;
use gvade::views::dialog::{FolderPicker, Picking};
use gvade_core::git::GitCli;
use gvade_core::state::{AppState, StateFile};
use gvade_core::workspace::Workspace;
use tempfile::TempDir;

const WIDE: (f32, f32) = (1280., 800.);
const NARROW: (f32, f32) = (960., 600.);

fn git_cli() -> SharedGit {
    Arc::new(GitCli::default())
}

/// A temporary folder holding the repositories and the state file of one test.
struct Place {
    dir: TempDir,
    state_file: StateFile,
}

fn place() -> Place {
    let dir = scratch();
    let state_file = StateFile::at(dir.path().join("config").join("recent.json"));
    Place { dir, state_file }
}

/// Writes a file and commits it, so that its row carries no mark and keeps its plain name (T11 done-when 15).
fn write(root: &Path, file: &str, content: &str) {
    common::write(root, file, content);
    commit(root, "write");
}

impl Place {
    fn repo(&self, name: &str) -> PathBuf {
        let root = repo(self.dir.path(), name);
        Workspace::open(&GitCli::default(), &root)
            .expect("opens")
            .root
    }

    /// Repositories left open, the last one active.
    fn open(&self, names: &[&str]) -> Vec<PathBuf> {
        let roots: Vec<PathBuf> = names.iter().map(|name| self.repo(name)).collect();
        let mut model = Model::load(git_cli(), Some(self.state_file.clone()));
        for root in &roots {
            model.open(root).expect("opens");
        }
        roots
    }

    fn saved(&self) -> AppState {
        self.state_file.load().expect("loads").state
    }

    fn active(&self) -> Option<PathBuf> {
        self.saved().active_workspace().map(Path::to_path_buf)
    }
}

/// The folder dialog: how many were asked for, and the answer to the one open.
#[derive(Clone, Default)]
struct Dialog(Rc<RefCell<DialogState>>);

#[derive(Default)]
struct DialogState {
    asked: usize,
    answer: Option<Option<PathBuf>>,
    waker: Option<Waker>,
}

impl Dialog {
    fn asked(&self) -> usize {
        self.0.borrow().asked
    }

    fn answer(&self, folder: Option<&Path>) {
        let waker = {
            let mut state = self.0.borrow_mut();
            state.answer = Some(folder.map(Path::to_path_buf));
            state.waker.take()
        };
        waker.expect("a dialog is open").wake();
    }

    fn picker(&self) -> FolderPicker {
        let state = self.0.clone();
        FolderPicker::new(move |_| -> Picking {
            state.borrow_mut().asked += 1;
            let state = state.clone();
            Box::pin(poll_fn(move |context| {
                let mut state = state.borrow_mut();
                match state.answer.take() {
                    Some(answer) => Poll::Ready(answer),
                    None => {
                        state.waker = Some(context.waker().clone());
                        Poll::Pending
                    }
                }
            }))
        })
    }
}

struct Window {
    runner: TestingRunner,
    platform: PlatformWindow,
}

fn start(place: &Place, dialog: &Dialog, (width, height): (f32, f32)) -> Window {
    let picker = dialog.picker();
    let state_file = place.state_file.clone();
    let seen = Rc::new(RefCell::new(None));
    let sink = seen.clone();
    let wrapped = move || {
        let sink = sink.clone();
        use_hook(move || *sink.borrow_mut() = Some(Platform::get().current_window()));
        gvade::app_with(git_cli(), Some(state_file.clone()), picker.clone())()
    };
    let (mut runner, ()) = TestingRunner::new(wrapped, (width, height).into(), |_| {}, 1.);
    runner.sync_and_update();
    runner.sync_and_update();
    let platform = seen.borrow_mut().take().expect("the window");
    Window { runner, platform }
}

#[derive(Debug, Clone, Copy)]
struct Bounds(Area);

impl Bounds {
    fn centre(self) -> (f64, f64) {
        (
            f64::from((self.0.min_x() + self.0.max_x()) / 2.),
            f64::from((self.0.min_y() + self.0.max_y()) / 2.),
        )
    }
}

impl Window {
    fn named(&self, name: &str) -> Vec<Bounds> {
        self.runner.find_many(|node, element| {
            (element.accessibility().builder.label() == Some(name))
                .then(|| Bounds(node.layout().area))
        })
    }

    fn has(&self, name: &str) -> bool {
        !self.named(name).is_empty()
    }

    fn shows(&self, text: &str) -> bool {
        let found = self
            .runner
            .find(|_, element| Label::try_downcast(element).filter(|label| label.text == text));
        found.is_some()
    }

    /// Whether a field draws `text`: its value, or its name while it is empty.
    fn shows_in_a_field(&self, text: &str) -> bool {
        let found = self.runner.find(|_, element| {
            Paragraph::try_downcast(element)
                .filter(|paragraph| paragraph.spans.iter().any(|span| span.text == text))
        });
        found.is_some()
    }

    fn in_workspace(&self) -> bool {
        self.has(strings::FILE_VIEW())
    }

    /// The name of the element with the focus.
    fn focused(&self) -> String {
        let node = self.platform.focused_accessibility_node.peek();
        node.label().unwrap_or_default().to_string()
    }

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

    /// Ctrl (Cmd on macOS) with `letter`.
    fn command(&mut self, letter: &str) {
        self.press(Key::Character(letter.into()), Modifiers::ctrl_or_meta());
    }

    fn ctrl_tab(&mut self, back: bool) {
        let mut modifiers = Modifiers::CONTROL;
        if back {
            modifiers |= Modifiers::SHIFT;
        }
        self.press(Key::Named(NamedKey::Tab), modifiers);
    }

    fn click(&mut self, name: &str) {
        self.wait(name, |window| window.has(name));
        let at = self.named(name)[0].centre();
        self.runner.move_cursor(at);
        self.runner.click_cursor(at);
        self.settle();
    }

    fn right_click(&mut self, name: &str) {
        let at = self.named(name)[0].centre();
        self.runner.move_cursor(at);
        for kind in [MouseEventName::MouseDown, MouseEventName::MouseUp] {
            self.runner.send_event(PlatformEvent::Mouse {
                name: kind,
                cursor: at.into(),
                button: Some(MouseButton::Right),
            });
            self.runner.sync_and_update();
        }
        self.settle();
    }

    /// The window loses or gets the focus of the system, as the window event writes it.
    fn system_focus(&mut self, focused: bool) {
        let mut state = self.platform.is_app_focused;
        state.set_if_modified(focused);
        self.settle();
    }
}

#[test]
fn ctrl_o_asks_for_a_folder_on_both_screens_and_opens_the_answer() {
    let place = place();
    let alpha = place.repo("alpha");
    let beta = place.repo("beta");
    let dialog = Dialog::default();
    let mut window = start(&place, &dialog, WIDE);
    assert!(!window.in_workspace());

    window.command("o");
    assert_eq!(dialog.asked(), 1);
    dialog.answer(Some(&alpha));
    window.wait("alpha", Window::in_workspace);

    window.command("O");
    assert_eq!(dialog.asked(), 2);
    dialog.answer(Some(&beta));
    window.wait("beta", |window| window.has("beta"));
    assert_eq!(place.active(), Some(beta));
}

#[test]
fn only_one_folder_dialog_is_open_at_a_time() {
    let place = place();
    let dialog = Dialog::default();
    let mut window = start(&place, &dialog, WIDE);

    window.click(strings::OPEN_FOLDER());
    window.click(strings::OPEN_FOLDER());
    window.command("o");
    window.click(strings::ADD_REPOS_FOLDER());
    assert_eq!(dialog.asked(), 1);

    dialog.answer(None);
    window.settle();
    window.command("o");
    window.command("o");
    assert_eq!(dialog.asked(), 2);
}

#[test]
fn the_window_shortcuts_work_while_a_field_has_the_focus() {
    let place = place();
    let dialog = Dialog::default();
    let mut window = start(&place, &dialog, WIDE);
    window.click(strings::FILTER_FIELD());
    assert_eq!(window.focused(), strings::FILTER_FIELD());

    window.command("o");
    assert_eq!(dialog.asked(), 1);
    assert!(
        window.shows_in_a_field(strings::FILTER_FIELD()),
        "nothing was typed"
    );
}

#[test]
fn a_letter_with_alt_gr_or_without_ctrl_is_no_shortcut() {
    let place = place();
    let dialog = Dialog::default();
    let mut window = start(&place, &dialog, WIDE);
    window.press(Key::Character("o".into()), Modifiers::default());
    window.press(
        Key::Character("o".into()),
        Modifiers::ctrl_or_meta() | Modifiers::ALT,
    );
    assert_eq!(dialog.asked(), 0);
}

#[test]
fn ctrl_tab_and_ctrl_shift_tab_cycle_the_open_workspaces() {
    let place = place();
    let roots = place.open(&["alpha", "beta", "gamma"]);
    let mut window = start(&place, &Dialog::default(), WIDE);
    assert_eq!(place.active().as_ref(), Some(&roots[2]));

    window.ctrl_tab(false);
    assert_eq!(place.active().as_ref(), Some(&roots[0]));
    window.ctrl_tab(false);
    assert_eq!(place.active().as_ref(), Some(&roots[1]));
    window.ctrl_tab(true);
    assert_eq!(place.active().as_ref(), Some(&roots[0]));
    window.ctrl_tab(true);
    assert_eq!(place.active().as_ref(), Some(&roots[2]));
}

#[test]
fn ctrl_tab_leaves_the_welcome_screen_and_does_nothing_with_nothing_open() {
    let empty = place();
    let mut window = start(&empty, &Dialog::default(), WIDE);
    window.ctrl_tab(false);
    window.ctrl_tab(true);
    assert!(!window.in_workspace());

    let one = place();
    one.open(&["alpha"]);
    let mut window = start(&one, &Dialog::default(), WIDE);
    window.click(strings::OPEN_ENTRY());
    assert!(!window.in_workspace());
    window.ctrl_tab(false);
    assert!(window.in_workspace());
}

#[test]
fn ctrl_w_closes_the_active_workspace_with_the_sidebar_wide_or_folded() {
    for size in [WIDE, NARROW] {
        let place = place();
        let roots = place.open(&["alpha", "beta"]);
        let mut window = start(&place, &Dialog::default(), size);
        window.command("w");
        assert_eq!(place.saved().open_workspaces(), [roots[0].clone()]);
        window.command("w");
        assert!(place.saved().open_workspaces().is_empty());
        assert!(!window.in_workspace(), "{size:?}");
        window.command("w");
        assert!(!window.in_workspace());
    }
}

#[test]
fn ctrl_w_on_the_welcome_screen_closes_nothing() {
    let place = place();
    place.open(&["alpha"]);
    let mut window = start(&place, &Dialog::default(), WIDE);
    window.click(strings::OPEN_ENTRY());
    window.command("w");
    assert_eq!(place.saved().open_workspaces().len(), 1);
}

#[test]
fn ctrl_w_with_a_context_menu_open_closes_the_active_workspace() {
    let place = place();
    let roots = place.open(&["alpha", "beta"]);
    let mut window = start(&place, &Dialog::default(), NARROW);
    window.right_click("alpha");
    assert!(window.has(strings::CLOSE_WORKSPACE()), "the menu");
    window.command("w");
    assert_eq!(place.saved().open_workspaces(), [roots[0].clone()]);
}

#[test]
fn ctrl_w_closes_a_missing_workspace() {
    let place = place();
    let roots = place.open(&["alpha"]);
    std::fs::remove_dir_all(&roots[0]).expect("removes");
    let mut window = start(&place, &Dialog::default(), WIDE);
    let notice = strings::repository_missing(&roots[0]);
    window.wait("the notice", |window| window.shows(&notice));
    window.command("w");
    assert!(place.saved().open_workspaces().is_empty());
}

#[test]
fn f5_refreshes_the_active_workspace() {
    let place = place();
    let roots = place.open(&["alpha"]);
    let mut window = start(&place, &Dialog::default(), WIDE);
    window.wait("the tree", |window| window.has("readme.txt"));
    write(&roots[0], "new.txt", "new\n");
    window.settle();
    assert!(!window.has("new.txt"), "no watcher");
    window.key(NamedKey::F5);
    window.wait("the new file", |window| window.has("new.txt"));
}

#[test]
fn getting_the_focus_of_the_system_refreshes_the_active_workspace() {
    let place = place();
    let roots = place.open(&["alpha"]);
    let mut window = start(&place, &Dialog::default(), WIDE);
    window.wait("the tree", |window| window.has("readme.txt"));
    window.settle();
    write(&roots[0], "new.txt", "new\n");

    window.system_focus(false);
    assert!(!window.has("new.txt"), "losing it reads nothing");
    window.system_focus(true);
    window.wait("the new file", |window| window.has("new.txt"));
}

#[test]
fn ctrl_b_hides_and_shows_the_tree() {
    let place = place();
    place.open(&["alpha"]);
    let mut window = start(&place, &Dialog::default(), WIDE);
    window.wait("the tree", |window| window.has("readme.txt"));
    let narrow = window.named(strings::FILE_VIEW())[0].0.width();

    window.command("b");
    assert!(!window.has(strings::TREE()) && !window.has("readme.txt"));
    assert!(!window.has(strings::RESIZE_TREE()));
    assert!(window.named(strings::FILE_VIEW())[0].0.width() > narrow);

    // Hidden stays hidden through a visit to the welcome screen, where Ctrl+B does nothing.
    window.click(strings::OPEN_ENTRY());
    window.command("b");
    window.ctrl_tab(false);
    assert!(window.in_workspace() && !window.has(strings::TREE()));

    window.command("b");
    assert!(window.has(strings::TREE()) && window.has("readme.txt"));
    assert_eq!(window.named(strings::FILE_VIEW())[0].0.width(), narrow);
}

#[test]
fn a_hidden_tree_still_says_that_a_workspace_is_missing() {
    let place = place();
    let roots = place.open(&["alpha"]);
    std::fs::remove_dir_all(&roots[0]).expect("removes");
    let mut window = start(&place, &Dialog::default(), WIDE);
    let notice = strings::repository_missing(&roots[0]);
    window.wait("the notice", |window| window.shows(&notice));
    window.command("b");
    assert!(window.shows(&notice) && window.has(strings::CLOSE()));
}

/// A workspace with the folder `aaa` holding `one.txt` and `two.txt`.
fn with_a_folder(place: &Place) -> Window {
    let roots = place.open(&["alpha"]);
    write(&roots[0], "aaa/one.txt", "first file\n");
    write(&roots[0], "aaa/two.txt", "second file\n");
    let mut window = start(place, &Dialog::default(), WIDE);
    window.wait("the tree", |window| window.has("aaa"));
    window
}

#[test]
fn the_arrows_move_in_the_tree_and_open_and_close_folders() {
    let place = place();
    let mut window = with_a_folder(&place);
    window.click("aaa");
    window.click("aaa");
    assert!(!window.has("one.txt"), "closed");

    window.key(NamedKey::ArrowRight);
    assert!(window.has("one.txt"), "expanded");
    assert_eq!(window.focused(), "aaa");
    window.key(NamedKey::ArrowDown);
    assert_eq!(window.focused(), "one.txt");
    window.key(NamedKey::ArrowDown);
    assert_eq!(window.focused(), "two.txt");
    window.key(NamedKey::ArrowUp);
    assert_eq!(window.focused(), "one.txt");
    window.key(NamedKey::ArrowLeft);
    assert_eq!(window.focused(), "aaa", "to the parent");
    window.key(NamedKey::ArrowLeft);
    assert!(!window.has("one.txt"), "collapsed");
    assert_eq!(window.focused(), "aaa");
}

#[test]
fn enter_opens_the_file_the_arrows_reached() {
    let place = place();
    let mut window = with_a_folder(&place);
    window.click("aaa");
    window.key(NamedKey::ArrowDown);
    window.key(NamedKey::ArrowDown);
    assert!(
        window.shows(strings::NOTHING_OPEN()),
        "moving opens nothing"
    );
    window.key(NamedKey::Enter);
    assert!(!window.shows(strings::NOTHING_OPEN()));
    assert_eq!(window.focused(), "two.txt");
}

#[test]
fn the_arrows_start_from_the_row_that_has_the_focus() {
    let place = place();
    let mut window = with_a_folder(&place);
    window.click("aaa");
    // Tab moves the focus and not the selection.
    window.key(NamedKey::Tab);
    assert_eq!(window.focused(), "one.txt");
    window.key(NamedKey::ArrowDown);
    assert_eq!(window.focused(), "two.txt");
}

#[test]
fn the_tree_scrolls_to_follow_the_arrows() {
    let place = place();
    let roots = place.open(&["alpha"]);
    for index in 10..60 {
        write(&roots[0], &format!("file{index}.txt"), "x\n");
    }
    let mut window = start(&place, &Dialog::default(), NARROW);
    window.click("file10.txt");
    for _ in 0..30 {
        window.key(NamedKey::ArrowDown);
    }
    assert_eq!(window.focused(), "file40.txt");
    let tree = window.named(strings::TREE())[0].0;
    let row = window.named("file40.txt")[0].0;
    assert!(row.min_y() >= tree.min_y() - 0.5 && row.max_y() <= tree.max_y() + 0.5);
    for _ in 0..30 {
        window.key(NamedKey::ArrowUp);
    }
    assert_eq!(window.focused(), "file10.txt");
    let row = window.named("file10.txt")[0].0;
    assert!(row.min_y() >= tree.min_y() - 0.5 && row.max_y() <= tree.max_y() + 0.5);
}

#[test]
fn a_refresh_leaves_the_focus_on_the_same_file_when_rows_appear_above_it() {
    let place = place();
    let roots = place.open(&["alpha"]);
    write(&roots[0], "bbb.txt", "b\n");
    write(&roots[0], "ccc.txt", "c\n");
    let mut window = start(&place, &Dialog::default(), WIDE);
    window.wait("the tree", |window| window.has("ccc.txt"));
    window.click("ccc.txt");
    assert_eq!(window.focused(), "ccc.txt");
    write(&roots[0], "aaa.txt", "a\n");
    window.key(NamedKey::F5);
    window.wait("the new file", |window| window.has("aaa.txt"));
    window.settle();
    assert_eq!(window.focused(), "ccc.txt");
    window.key(NamedKey::ArrowUp);
    assert_eq!(window.focused(), "bbb.txt");
}

#[test]
fn another_workspace_does_not_take_the_scroll_of_the_tree() {
    let place = place();
    let roots = place.open(&["alpha", "beta"]);
    for root in &roots {
        for index in 10..60 {
            write(root, &format!("file{index}.txt"), "x\n");
        }
    }
    let mut window = start(&place, &Dialog::default(), NARROW);
    window.wait("the tree", |window| window.has("file10.txt"));
    let at = window.named(strings::TREE())[0].0.center().to_f64();
    window.runner.scroll((at.x, at.y), (0., -1_000_000.));
    window.settle();
    assert!(!window.has("file10.txt"), "scrolled to the end");
    window.ctrl_tab(false);
    assert_eq!(place.active(), Some(roots[0].clone()));
    window.wait("the top of the other tree", |window| {
        window.has("file10.txt")
    });
}

/// A workspace that uses the workflow, with a task in its log.
fn with_a_band(place: &Place) -> Window {
    let roots = place.open(&["alpha"]);
    write(&roots[0], ".claude/gw.json", "{}\n");
    write(
        &roots[0],
        "docs/handoff.md",
        "## Current state\n\n| Item | Value |\n|---|---|\n| **Phase / task** | T5 band |\n| **Next step** | Review it |\n",
    );
    let mut window = start(place, &Dialog::default(), WIDE);
    window.wait("the band", |window| window.has(strings::BAND_OPEN()));
    window
}

#[test]
fn ctrl_i_opens_and_folds_the_workflow_band() {
    let place = place();
    let mut window = with_a_band(&place);
    assert!(!window.has(strings::BAND_FOLD()));
    window.command("i");
    assert!(window.has(strings::BAND_FOLD()) && !window.has(strings::BAND_OPEN()));
    window.command("i");
    assert!(window.has(strings::BAND_OPEN()) && !window.has(strings::BAND_FOLD()));
}

#[test]
fn ctrl_i_with_alt_or_shift_or_without_ctrl_leaves_the_band_as_it_is() {
    let place = place();
    let mut window = with_a_band(&place);
    window.press(Key::Character("i".into()), Modifiers::default());
    window.press(
        Key::Character("i".into()),
        Modifiers::ctrl_or_meta() | Modifiers::ALT,
    );
    window.press(
        Key::Character("I".into()),
        Modifiers::ctrl_or_meta() | Modifiers::SHIFT,
    );
    assert!(window.has(strings::BAND_OPEN()) && !window.has(strings::BAND_FOLD()));
}

#[test]
fn ctrl_i_does_nothing_where_there_is_no_band() {
    let place = place();
    place.open(&["alpha"]);
    let mut window = start(&place, &Dialog::default(), WIDE);
    window.wait("the tree", |window| window.has("readme.txt"));
    window.command("i");
    assert!(!window.has(strings::BAND_FOLD()) && !window.has(strings::BAND_OPEN()));
    // Nor on the welcome screen, where it must not open the band of the workspace behind.
    let place = self::place();
    let mut window = with_a_band(&place);
    window.click(strings::OPEN_ENTRY());
    window.command("i");
    window.ctrl_tab(false);
    assert!(window.has(strings::BAND_OPEN()), "still folded");
}

// Answering a question from the band (T37).

const QUESTIONS: &str =
    "## Q-1\n\n- Status: open\n- Question: Which?\n\n## Q-2\n\n- Status: open\n- Question: Why?\n";

fn ask(root: &Path) {
    write(root, ".claude/gw.json", "{}\n");
    write(root, "docs/questions.md", QUESTIONS);
}

fn questions_of(root: &Path) -> String {
    let text = std::fs::read_to_string(root.join("docs/questions.md")).expect("the file");
    text.replace("\r\n", "\n")
}

/// The window on a workspace with two open questions and the band open.
fn with_questions(place: &Place) -> (Window, PathBuf) {
    let root = place.open(&["alpha"]).remove(0);
    ask(&root);
    let mut window = start(place, &Dialog::default(), WIDE);
    window.click(strings::BAND_OPEN());
    (window, root)
}

impl Window {
    fn is_disabled(&self, name: &str) -> bool {
        self.runner
            .find(|_, element| {
                let node = &element.accessibility().builder;
                (node.label() == Some(name)).then(|| node.is_disabled())
            })
            .unwrap_or_else(|| panic!("no {name}"))
    }

    fn type_text(&mut self, text: &str) {
        for letter in text.chars() {
            self.press(Key::Character(letter.to_string()), Modifiers::default());
        }
    }

    fn gone(&mut self, name: &str) {
        self.wait(name, |window| !window.has(name));
    }
}

fn controls(id: &str) -> [String; 3] {
    [
        strings::answer_ok(id),
        strings::answer_field(id),
        strings::answer_button(id),
    ]
}

#[test]
fn the_ok_button_answers_its_question_alone() {
    let place = place();
    let (mut window, root) = with_questions(&place);
    window.click(&strings::answer_ok("Q-2"));
    window.gone(&strings::answer_ok("Q-2"));
    assert!(window.has(&strings::answer_ok("Q-1")));
    assert!(window.has(strings::BAND_FOLD()), "the band stays open");
    let text = questions_of(&root);
    assert!(text.contains("- Question: Why?\n- Answer: ok\n"), "{text}");
    assert!(text.contains("## Q-1\n\n- Status: open\n"), "{text}");
}

#[test]
fn enter_and_the_answer_button_write_what_the_field_holds() {
    let place = place();
    let (mut window, root) = with_questions(&place);
    window.click(&strings::answer_field("Q-1"));
    window.type_text("blue");
    window.key(NamedKey::Enter);
    window.gone(&strings::answer_field("Q-1"));
    window.click(&strings::answer_field("Q-2"));
    window.type_text("red");
    window.click(&strings::answer_button("Q-2"));
    window.gone(&strings::answer_field("Q-2"));
    let text = questions_of(&root);
    assert!(text.contains("- Answer: blue\n"), "{text}");
    assert!(text.contains("- Answer: red\n"), "{text}");
}

#[test]
fn while_an_answer_is_written_its_controls_are_disabled_and_the_window_goes_on() {
    let place = place();
    let (mut window, root) = with_questions(&place);
    // The lock of `questions.py`, held as the script holds it while it writes.
    std::fs::create_dir_all(root.join(".git/gw")).expect("the folder");
    let lock = std::fs::File::create(root.join(".git/gw/questions.lock")).expect("the lock");
    lock.lock().expect("locked");

    window.click(&strings::answer_ok("Q-1"));
    for name in controls("Q-1") {
        assert!(window.is_disabled(&name), "{name}");
    }
    for name in controls("Q-2") {
        assert!(!window.is_disabled(&name), "{name}");
    }
    window.click(&strings::answer_field("Q-1"));
    window.type_text("late");
    assert!(!window.shows_in_a_field("late"), "takes no input");
    window.command("i");
    assert!(window.has(strings::BAND_OPEN()), "the window goes on");
    assert_eq!(questions_of(&root), QUESTIONS);

    drop(lock);
    window.command("i");
    window.gone(&strings::answer_ok("Q-1"));
    assert!(questions_of(&root).contains("- Answer: ok\n"));
}

#[test]
fn a_refused_answer_shows_its_notice_and_the_card_is_read_again() {
    let place = place();
    let (mut window, root) = with_questions(&place);
    let changed = QUESTIONS.replacen("Status: open", "Status: answered", 1);
    write(&root, "docs/questions.md", &changed);
    window.click(&strings::answer_ok("Q-1"));
    window.gone(&strings::answer_ok("Q-1"));
    assert!(window.shows("Q-1 of alpha was not answered: Q-1 is already answered."));
    assert_eq!(questions_of(&root), changed);
}

#[test]
fn tab_reaches_the_controls_of_each_question_in_order() {
    let place = place();
    let (mut window, _root) = with_questions(&place);
    window.click(&strings::answer_field("Q-1"));
    assert_eq!(window.focused(), strings::answer_field("Q-1"));
    window.press(Key::Named(NamedKey::Tab), Modifiers::SHIFT);
    assert_eq!(window.focused(), strings::answer_ok("Q-1"));
    let order: Vec<String> = controls("Q-1").into_iter().chain(controls("Q-2")).collect();
    for name in &order[1..] {
        window.key(NamedKey::Tab);
        assert_eq!(&window.focused(), name);
    }
}

#[test]
fn enter_on_a_focused_button_answers() {
    let place = place();
    let (mut window, root) = with_questions(&place);
    window.click(&strings::answer_field("Q-1"));
    window.press(Key::Named(NamedKey::Tab), Modifiers::SHIFT);
    window.key(NamedKey::Enter);
    window.gone(&strings::answer_ok("Q-1"));
    assert!(questions_of(&root).contains("- Answer: ok\n"));
}

#[test]
fn in_an_answer_field_alt_gr_is_no_shortcut_and_ctrl_i_folds_the_band() {
    let place = place();
    let (mut window, _root) = with_questions(&place);
    window.click(&strings::answer_field("Q-1"));
    window.press(
        Key::Character("i".into()),
        Modifiers::CONTROL | Modifiers::ALT,
    );
    assert!(window.has(strings::BAND_FOLD()), "AltGr folds nothing");
    window.command("i");
    assert!(window.has(strings::BAND_OPEN()) && !window.has(strings::BAND_FOLD()));
}

#[test]
fn what_is_typed_stays_with_its_question_and_its_workspace() {
    let place = place();
    let roots = place.open(&["alpha", "beta"]);
    roots.iter().for_each(|root| ask(root));
    let mut window = start(&place, &Dialog::default(), WIDE);
    window.click(strings::BAND_OPEN());
    window.click(&strings::answer_field("Q-2"));
    window.type_text("kept");
    window.click(&strings::answer_ok("Q-1"));
    window.gone(&strings::answer_ok("Q-1"));
    assert!(window.shows_in_a_field("kept"));
    window.ctrl_tab(false);
    window.wait("alpha's band", |window| window.has(strings::BAND_OPEN()));
    window.click(strings::BAND_OPEN());
    window.wait("alpha's question", |window| {
        window.has(&strings::answer_field("Q-2"))
    });
    assert!(!window.shows_in_a_field("kept"));
}
