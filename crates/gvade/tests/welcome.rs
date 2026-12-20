//! The welcome screen, headless, over real `git` in temporary folders, with the folder dialog answered by the test
//! (T4 done-when 8).

// The same repositories as the core's tests.
#[path = "../../gvade-core/tests/common/mod.rs"]
mod common;

use std::cell::RefCell;
use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use common::*;
use freya::elements::paragraph::Paragraph;
use freya::elements::rect::Rect;
use freya::engine::prelude::{AlphaType, ColorType, ImageInfo, SkImage, raster_n32_premul};
use freya::prelude::*;
use freya_testing::prelude::*;
use gvade::model::{Model, Screen, SharedGit};
use gvade::strings;
use gvade::views::dialog::{FolderPicker, Picking};
use gvade::views::welcome::Welcome;
use gvade_core::git::GitCli;
use gvade_core::state::{AppState, StateFile};
use gvade_core::tokens;
use gvade_core::workspace::Workspace;
use tempfile::TempDir;

const SIZE: (f32, f32) = (1280., 800.);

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

impl Place {
    fn path(&self) -> &Path {
        self.dir.path()
    }

    /// A repository under `folder` of this place; its root.
    fn repo(&self, folder: &str, name: &str) -> PathBuf {
        let parent = self.path().join(folder);
        fs::create_dir_all(&parent).expect("the folder");
        let root = repo(&parent, name);
        Workspace::open(&GitCli::default(), &root)
            .expect("opens")
            .root
    }

    /// Changes the remembered state through the model.
    fn remember(&self, change: impl FnOnce(&mut Model)) {
        let mut model = Model::load(git_cli(), Some(self.state_file.clone()));
        change(&mut model);
    }

    /// Leaves `root` in the recent list and not open.
    fn recent(&self, root: &Path) {
        self.remember(|model| {
            model.open(root).expect("opens");
            model.close(root);
        });
    }

    fn folder(&self, name: &str) -> PathBuf {
        let folder = self.path().join(name);
        fs::create_dir_all(&folder).expect("the folder");
        self.remember(|model| model.add_repos_folder(folder.clone()));
        folder
    }

    fn saved(&self) -> AppState {
        self.state_file.load().expect("loads").state
    }
}

/// The answers the folder dialog will give, oldest first; with none left it is never answered.
#[derive(Clone, Default)]
struct Dialog(Rc<RefCell<VecDeque<Option<PathBuf>>>>);

impl Dialog {
    fn answer(&self, folder: Option<&Path>) {
        let folder = folder.map(Path::to_path_buf);
        self.0.borrow_mut().push_back(folder);
    }

    fn picker(&self) -> FolderPicker {
        let answers = self.0.clone();
        FolderPicker::new(move |_| -> Picking {
            match answers.borrow_mut().pop_front() {
                Some(answer) => Box::pin(std::future::ready(answer)),
                None => Box::pin(std::future::pending()),
            }
        })
    }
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

fn start(place: &Place, dialog: &Dialog) -> TestingRunner {
    let app = gvade::app_with(git_cli(), Some(place.state_file.clone()), dialog.picker());
    window(app, SIZE, 1.)
}

/// A rectangle in physical pixels.
#[derive(Debug, Clone, Copy)]
struct Bounds {
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
}

impl Bounds {
    fn centre(self) -> (f64, f64) {
        (
            f64::from((self.left + self.right) / 2.),
            f64::from((self.top + self.bottom) / 2.),
        )
    }
}

/// The labels reading `text` and their own colour, top to bottom.
fn labels(runner: &TestingRunner, text: &str) -> Vec<(Bounds, Option<Fill>)> {
    let mut found = runner.find_many(|node, element| {
        Label::try_downcast(element)
            .filter(|label| label.text == text)
            .map(|label| {
                let area = node.layout().area;
                let bounds = Bounds {
                    left: area.min_x(),
                    top: area.min_y(),
                    right: area.max_x(),
                    bottom: area.max_y(),
                };
                (bounds, label.text_style_data.color)
            })
    });
    found.sort_by(|a, b| a.0.top.total_cmp(&b.0.top));
    found
}

fn count(runner: &TestingRunner, text: &str) -> usize {
    labels(runner, text).len()
}

fn shows(runner: &TestingRunner, text: &str) -> bool {
    count(runner, text) > 0
}

/// The elements named `name` for assistive technology.
fn named(runner: &TestingRunner, name: &str) -> Vec<Bounds> {
    runner.find_many(|node, element| {
        (element.accessibility().builder.label() == Some(name)).then(|| {
            let area = node.layout().area;
            Bounds {
                left: area.min_x(),
                top: area.min_y(),
                right: area.max_x(),
                bottom: area.max_y(),
            }
        })
    })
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
    runner.sync_and_update();
}

fn settle(runner: &mut TestingRunner) {
    runner.poll(Duration::from_millis(5), Duration::from_millis(100));
    runner.sync_and_update();
}

/// Presses the topmost label reading `text`, once it is shown.
fn click_text(runner: &mut TestingRunner, text: &str) {
    wait(runner, text, |runner| shows(runner, text));
    let at = labels(runner, text)[0].0.centre();
    runner.click_cursor(at);
    settle(runner);
}

/// Focuses the field named `name`, types `text` and, with `submit`, presses Enter.
fn type_in(runner: &mut TestingRunner, name: &str, text: &str, submit: bool) {
    let fields = named(runner, name);
    let field = fields.first().unwrap_or_else(|| panic!("no field {name}"));
    runner.click_cursor(field.centre());
    settle(runner);
    runner.write_text(text);
    settle(runner);
    if submit {
        press_enter(runner);
    }
}

fn press_enter(runner: &mut TestingRunner) {
    runner.press_key(Key::Named(NamedKey::Enter));
    settle(runner);
}

fn in_workspace(runner: &TestingRunner) -> bool {
    !named(runner, strings::FILE_VIEW()).is_empty()
}

fn colour(token: tokens::Rgba) -> Color {
    Color::from_argb(token.a, token.r, token.g, token.b)
}

/// The colour of the pixel at `(x, y)`.
fn pixel(runner: &mut TestingRunner, (x, y): (i32, i32)) -> [u8; 3] {
    let image = SkImage::from_encoded(runner.render()).expect("an image");
    let mut surface = raster_n32_premul((1, 1)).expect("a surface");
    surface.canvas().draw_image(&image, (-x, -y), None);
    let info = ImageInfo::new((1, 1), ColorType::RGBA8888, AlphaType::Unpremul, None);
    let mut found = [0u8; 4];
    assert!(surface.canvas().read_pixels(&info, &mut found, 4, (0, 0)));
    [found[0], found[1], found[2]]
}

#[test]
fn the_grid_of_24_px_is_drawn_on_the_welcome_screen_only() {
    let line = tokens::OSCURO.filete;
    let ground = tokens::OSCURO.fondo;
    let step = tokens::RETICULA as i32;
    // The bottom left corner holds no content with nothing remembered.
    let (on, off) = ((0, 788), (step / 2, 788));
    let nothing = place();
    let mut runner = start(&nothing, &Dialog::default());
    assert_eq!(pixel(&mut runner, on), [line.r, line.g, line.b]);
    assert_eq!(pixel(&mut runner, off), [ground.r, ground.g, ground.b]);

    let open = place();
    let root = open.repo("work", "project");
    open.remember(|model| model.open(&root).expect("opens"));
    let mut runner = start(&open, &Dialog::default());
    assert!(in_workspace(&runner));
    // A crossing of the grid inside the empty file view.
    let found = pixel(&mut runner, (step * 40, 788));
    assert_ne!(found, [line.r, line.g, line.b]);
}

#[test]
fn the_welcome_screen_shows_at_start_with_nothing_open() {
    let place = place();
    place.recent(&place.repo("work", "project"));
    let runner = start(&place, &Dialog::default());
    assert!(shows(&runner, strings::RECENT()));
    assert!(shows(&runner, strings::OPEN_FOLDER()));
    assert!(shows(&runner, "project"));
    assert!(!in_workspace(&runner));
}

#[test]
fn closing_the_last_workspace_shows_the_welcome_screen() {
    let place = place();
    let root = place.repo("work", "project");
    place.remember(|model| model.open(&root).expect("opens"));
    let state_file = place.state_file.clone();
    let probe = move || {
        use_provide_context(|| Dialog::default().picker());
        let mut model = gvade::use_model(&git_cli(), Some(&state_file));
        let screen = model.read().screen();
        let root = root.clone();
        match screen {
            Screen::Welcome => Welcome.into_element(),
            Screen::Workspace => rect()
                .expanded()
                .on_press(move |_| model.write().close(&root))
                .child(label().text("close it"))
                .into_element(),
        }
    };
    let mut runner = window(probe, SIZE, 1.);
    assert!(!shows(&runner, strings::RECENT()));
    click_text(&mut runner, "close it");
    assert!(shows(&runner, strings::RECENT()));
    assert!(shows(&runner, "project"));
}

#[test]
fn recent_comes_first_then_one_section_per_folder_without_repeating_a_repo() {
    let place = place();
    let alpha = place.repo("one", "alpha");
    place.repo("one", "beta");
    place.repo("two", "gamma");
    let one = place.folder("one");
    let two = place.folder("two");
    place.recent(&alpha);
    let mut runner = start(&place, &Dialog::default());
    wait(&mut runner, "both listings", |runner| {
        shows(runner, "beta") && shows(runner, "gamma")
    });
    let top = |text: &str| labels(&runner, text)[0].0.top;
    assert!(top(strings::RECENT()) < top("alpha"));
    assert!(top("alpha") < top(&strings::repos_in(&one)));
    assert!(top(&strings::repos_in(&one)) < top("beta"));
    assert!(top("beta") < top(&strings::repos_in(&two)));
    assert!(top(&strings::repos_in(&two)) < top("gamma"));
    assert_eq!(count(&runner, "alpha"), 1);
}

#[test]
fn a_listed_repo_shows_its_branch_and_age_and_the_workflow_mark_shows_when_used() {
    let place = place();
    let plain = place.repo("one", "plain");
    git(&plain, &["checkout", "--quiet", "-b", "topic"]);
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .expect("after the epoch")
        .as_secs();
    write(&plain, "old.txt", "old\n");
    commit_at(&plain, "older", now - 3 * 24 * 60 * 60);
    place.folder("one");
    let flow = place.repo("work", "flow");
    write(&flow, ".claude/gw.json", "{}\n");
    place.recent(&flow);
    let mut runner = start(&place, &Dialog::default());
    wait(&mut runner, "the listing", |runner| shows(runner, "plain"));
    assert!(shows(&runner, "topic"));
    assert!(shows(&runner, "3 days ago"));
    assert_eq!(count(&runner, strings::WORKFLOW()), 1);
    // The mark belongs to the recent entry, above the section of the folder.
    let mark = labels(&runner, strings::WORKFLOW())[0].0;
    assert!(mark.top < labels(&runner, "plain")[0].0.top);
}

#[test]
fn the_first_run_button_adds_a_repos_folder_and_each_section_adds_and_removes() {
    let place = place();
    place.repo("one", "alpha");
    place.repo("two", "beta");
    let one = place.path().join("one");
    let two = place.path().join("two");
    let dialog = Dialog::default();
    let mut runner = start(&place, &dialog);
    assert_eq!(count(&runner, strings::ADD_REPOS_FOLDER()), 1);

    dialog.answer(Some(&one));
    click_text(&mut runner, strings::ADD_REPOS_FOLDER());
    wait(&mut runner, "the listing", |runner| shows(runner, "alpha"));
    assert_eq!(place.saved().repos_folders(), std::slice::from_ref(&one));

    // The only add button left is the one in the section header.
    assert_eq!(count(&runner, strings::ADD_REPOS_FOLDER()), 1);
    let add = labels(&runner, strings::ADD_REPOS_FOLDER())[0].0;
    assert!(add.top > labels(&runner, strings::RECENT())[0].0.bottom);
    assert!(add.bottom < labels(&runner, "alpha")[0].0.top);
    dialog.answer(Some(&two));
    click_text(&mut runner, strings::ADD_REPOS_FOLDER());
    wait(&mut runner, "the second listing", |runner| {
        shows(runner, "beta")
    });
    assert_eq!(count(&runner, strings::ADD_REPOS_FOLDER()), 2);

    click_text(&mut runner, strings::REMOVE_REPOS_FOLDER());
    assert!(!shows(&runner, &strings::repos_in(&one)));
    assert!(!shows(&runner, "alpha"));
    assert!(shows(&runner, "beta"));
    assert_eq!(place.saved().repos_folders(), [two]);
}

#[test]
fn open_folder_opens_what_the_dialog_answers() {
    let place = place();
    let root = place.repo("work", "project");
    let dialog = Dialog::default();
    let mut runner = start(&place, &dialog);
    dialog.answer(None);
    click_text(&mut runner, strings::OPEN_FOLDER());
    assert!(!in_workspace(&runner));
    dialog.answer(Some(&root));
    click_text(&mut runner, strings::OPEN_FOLDER());
    wait(&mut runner, "the workspace", in_workspace);
    assert_eq!(place.saved().open_workspaces(), [root]);
}

#[test]
fn an_unanswered_dialog_leaves_the_screen_working() {
    let place = place();
    place.recent(&place.repo("work", "alpha"));
    place.recent(&place.repo("work", "beta"));
    let mut runner = start(&place, &Dialog::default());
    click_text(&mut runner, strings::OPEN_FOLDER());
    type_in(&mut runner, strings::FILTER_FIELD(), "alp", false);
    assert!(shows(&runner, "alpha"));
    assert!(!shows(&runner, "beta"));
}

#[test]
fn the_path_field_opens_and_its_failure_is_a_notice_that_can_be_dismissed() {
    let place = place();
    let root = place.repo("work", "project");
    let nowhere = place.path().join("nowhere");
    let mut runner = start(&place, &Dialog::default());
    type_in(
        &mut runner,
        strings::PATH_FIELD(),
        &nowhere.to_string_lossy(),
        true,
    );
    let notice = strings::path_not_found(&nowhere);
    assert!(shows(&runner, &notice));
    click_text(&mut runner, strings::DISMISS());
    assert!(!shows(&runner, &notice));

    let mut runner = start(&place, &Dialog::default());
    type_in(
        &mut runner,
        strings::PATH_FIELD(),
        &root.to_string_lossy(),
        false,
    );
    click_text(&mut runner, strings::OPEN());
    wait(&mut runner, "the workspace", in_workspace);
}

#[test]
fn a_notice_of_the_load_is_shown_and_dismissed() {
    let place = place();
    fs::create_dir_all(place.state_file.path().parent().expect("a folder")).expect("the folder");
    fs::write(place.state_file.path(), "not json").expect("the file");
    let mut runner = start(&place, &Dialog::default());
    let set_aside = |runner: &TestingRunner| {
        runner
            .find(|_, element| {
                Label::try_downcast(element)
                    .filter(|label| label.text.starts_with(strings::STATE_SET_ASIDE()))
                    .map(|_| ())
            })
            .is_some()
    };
    assert!(set_aside(&runner));
    click_text(&mut runner, strings::DISMISS());
    assert!(!set_aside(&runner));
}

#[test]
fn the_filter_narrows_the_lists_and_enter_opens_a_single_match() {
    let place = place();
    place.recent(&place.repo("work", "apple"));
    let apricot = place.repo("one", "apricot");
    place.repo("one", "banana");
    place.folder("one");
    let mut runner = start(&place, &Dialog::default());
    wait(&mut runner, "the listing", |runner| shows(runner, "banana"));
    // Two match: Enter opens nothing.
    type_in(&mut runner, strings::FILTER_FIELD(), "ap", true);
    assert!(!shows(&runner, "banana"));
    assert!(shows(&runner, "apple") && shows(&runner, "apricot"));
    assert!(!in_workspace(&runner));
    type_in(&mut runner, strings::FILTER_FIELD(), "r", false);
    assert!(!shows(&runner, "apple"));
    press_enter(&mut runner);
    wait(&mut runner, "the workspace", in_workspace);
    assert_eq!(place.saved().open_workspaces(), [apricot]);
}

#[test]
fn pressing_an_entry_opens_it() {
    let place = place();
    let root = place.repo("work", "project");
    place.recent(&root);
    let mut runner = start(&place, &Dialog::default());
    click_text(&mut runner, "project");
    wait(&mut runner, "the workspace", in_workspace);
    assert_eq!(place.saved().open_workspaces(), [root]);
}

#[test]
fn a_missing_recent_entry_is_dimmed_and_can_be_removed() {
    let place = place();
    let gone = place.repo("work", "gone");
    place.recent(&gone);
    place.recent(&place.repo("work", "here"));
    fs::remove_dir_all(&gone).expect("removed");
    let mut runner = start(&place, &Dialog::default());
    wait(&mut runner, "the mark", |runner| {
        shows(runner, strings::MISSING())
    });
    let dimmed = Some(Fill::Color(colour(tokens::OSCURO.texto_3)));
    assert_eq!(labels(&runner, "gone")[0].1, dimmed);
    assert_ne!(labels(&runner, "here")[0].1, dimmed);
    assert_eq!(count(&runner, strings::REMOVE()), 1);
    click_text(&mut runner, "gone");
    assert!(!in_workspace(&runner));
    click_text(&mut runner, strings::REMOVE());
    assert!(!shows(&runner, "gone"));
    assert_eq!(place.saved().recent().len(), 1);
}

#[test]
fn at_the_minimum_window_and_scale_2_nothing_is_cut_and_the_screen_scrolls() {
    let place = place();
    let long = "a-name-long-enough-to-need-more-room-than-the-window-gives-".repeat(3);
    let root = place.repo("one", &long);
    git(
        &root,
        &["checkout", "--quiet", "-b", &"long-branch-".repeat(8)],
    );
    for index in 0..12 {
        place.repo("one", &format!("repo-{index:02}"));
    }
    place.folder("one");
    let size = (tokens::VENTANA_MINIMA_ANCHO, tokens::VENTANA_MINIMA_ALTO);
    let scale = 2.;
    let app = gvade::app_with(
        git_cli(),
        Some(place.state_file.clone()),
        Dialog::default().picker(),
    );
    let mut runner = window(app, size, scale);
    wait(&mut runner, "the listing", |runner| {
        shows(runner, "repo-11")
    });
    let (width, height) = (size.0 * scale, size.1 * scale);
    let every_label = runner.find_many(|node, element| {
        Label::try_downcast(element).map(|label| (label.text.to_string(), node.layout().area))
    });
    for (text, area) in &every_label {
        assert!(
            area.min_x() >= 0. && area.max_x() <= width + 0.5,
            "{text}: {area:?}"
        );
    }
    let controls = [
        strings::OPEN_FOLDER(),
        strings::OPEN(),
        strings::ADD_REPOS_FOLDER(),
        strings::REMOVE_REPOS_FOLDER(),
        strings::PATH_FIELD(),
        strings::FILTER_FIELD(),
        &long,
        "repo-11",
    ];
    for name in controls {
        let found = named(&runner, name);
        assert!(!found.is_empty(), "{name} missing");
        for one in found {
            assert!(
                one.left >= 0. && one.right <= width + 0.5,
                "{name}: {one:?}"
            );
            assert!(
                one.bottom - one.top >= tokens::OBJETIVO_TACTIL * scale - 0.5,
                "{name}: {one:?}"
            );
        }
    }
    // Entries do not overlap one another.
    let upper = named(&runner, "repo-00")[0];
    let lower = named(&runner, "repo-01")[0];
    assert!(upper.bottom <= lower.top + 0.5, "{upper:?} {lower:?}");
    // The last entry starts below the window and scrolling brings it in.
    let before = named(&runner, "repo-11")[0].bottom;
    assert!(before > height, "nothing to scroll: {before}");
    runner.scroll(
        (f64::from(width / 2.), f64::from(height / 2.)),
        (0., -100000.),
    );
    runner.poll(Duration::from_millis(50), Duration::from_secs(1));
    runner.sync_and_update();
    let after = named(&runner, "repo-11")[0].bottom;
    assert!(after <= height + 0.5, "still out of reach: {after}");
}

/// What the paragraph of a field shows.
struct Typed {
    cursor: Option<usize>,
    cursor_colour: Color,
    selected: Vec<(usize, usize)>,
    selection_colour: Color,
    area: Bounds,
}

/// The paragraph reading `text`.
fn typed(runner: &TestingRunner, text: &str) -> Typed {
    let found = runner.find_many(|node, element| {
        let paragraph = Paragraph::try_downcast(element)?;
        let read: String = paragraph
            .spans
            .iter()
            .map(|span| span.text.to_string())
            .collect();
        let area = node.layout().area;
        (read == text).then(|| Typed {
            cursor: paragraph.cursor_index,
            cursor_colour: paragraph.cursor_style_data.color,
            selected: paragraph.highlights.clone(),
            selection_colour: paragraph.cursor_style_data.highlight_color,
            area: Bounds {
                left: area.min_x(),
                top: area.min_y(),
                right: area.max_x(),
                bottom: area.max_y(),
            },
        })
    });
    found
        .into_iter()
        .next()
        .unwrap_or_else(|| panic!("no field reads {text}"))
}

fn press_with_control(runner: &mut TestingRunner, key: &str) {
    runner.send_event(PlatformEvent::Keyboard {
        name: KeyboardEventName::KeyDown,
        key: Key::Character(key.into()),
        code: Code::Unidentified,
        modifiers: Modifiers::CONTROL,
    });
    settle(runner);
}

/// The width and colour of the outline of the field named `name`.
fn outline(runner: &TestingRunner, name: &str) -> (f32, Color) {
    let found = runner.find_many(|_, element| {
        if element.accessibility().builder.label() != Some(name) {
            return None;
        }
        let rect = Rect::try_downcast(element)?;
        let border = rect.style.borders.first()?;
        Some((border.width.top, border.fill))
    });
    found
        .into_iter()
        .next()
        .unwrap_or_else(|| panic!("no outline on {name}"))
}

#[test]
fn the_cursor_of_a_field_stays_visible_across_time() {
    let place = place();
    let mut runner = start(&place, &Dialog::default());
    type_in(&mut runner, strings::FILTER_FIELD(), "abc", false);
    // Long enough for a blink to start, and to go and come back.
    for step in 0..60 {
        runner.poll(Duration::from_millis(10), Duration::from_millis(50));
        runner.sync_and_update();
        let field = typed(&runner, "abc");
        assert_eq!(field.cursor, Some(3), "step {step}");
        assert_eq!(
            field.cursor_colour,
            colour(tokens::OSCURO.tinta),
            "step {step}"
        );
    }
}

#[test]
fn a_selection_in_a_field_is_painted_from_a_token_and_typing_replaces_it() {
    let place = place();
    let mut runner = start(&place, &Dialog::default());
    type_in(&mut runner, strings::FILTER_FIELD(), "abc", false);
    press_with_control(&mut runner, "a");
    let field = typed(&runner, "abc");
    assert_eq!(field.selected, vec![(0, 3)]);
    assert_eq!(
        field.selection_colour,
        colour(tokens::OSCURO.terminal.selection_background)
    );
    runner.write_text("z");
    settle(&mut runner);
    assert_eq!(typed(&runner, "z").cursor, Some(1));
}

#[test]
fn a_field_is_a_touch_target_with_a_focus_outline_and_the_pointer_selects_in_it() {
    let place = place();
    let mut runner = start(&place, &Dialog::default());
    let name = strings::FILTER_FIELD();
    let bounds = named(&runner, name)[0];
    assert_eq!(bounds.bottom - bounds.top, tokens::OBJETIVO_TACTIL);
    let idle = (1., colour(tokens::OSCURO.borde_campo));
    assert_eq!(outline(&runner, name), idle);
    type_in(&mut runner, name, "abcdef", false);
    assert_eq!(
        outline(&runner, name),
        (2., colour(tokens::OSCURO.acento_texto))
    );
    let area = typed(&runner, "abcdef").area;
    let y = f64::from((area.top + area.bottom) / 2.);
    let (from, to) = (f64::from(area.left) + 13., f64::from(area.left) + 300.);
    runner.press_cursor((from, y));
    runner.move_cursor((to, y));
    runner.release_cursor((to, y));
    settle(&mut runner);
    assert_eq!(typed(&runner, "abcdef").selected, vec![(0, 6)]);
    // A press outside leaves the field.
    runner.click_cursor((2., 2.));
    settle(&mut runner);
    assert_eq!(typed(&runner, "abcdef").cursor, None);
    assert_eq!(outline(&runner, name), idle);
}

#[test]
fn a_field_keeps_the_end_of_a_long_text_in_sight() {
    let place = place();
    let mut runner = start(&place, &Dialog::default());
    type_in(&mut runner, strings::PATH_FIELD(), "abc", false);
    settle(&mut runner);
    let long = "m".repeat(200);
    runner.write_text(&long);
    settle(&mut runner);
    let shown = named(&runner, strings::PATH_FIELD())[0];
    let text = typed(&runner, &format!("abc{long}")).area;
    assert!(text.left < shown.left, "{text:?} {shown:?}");
    assert!(text.right <= shown.right + 1., "{text:?} {shown:?}");
}

#[test]
fn a_repo_entry_draws_the_accent_outline_only_when_the_keyboard_focuses_it() {
    let place = place();
    place.repo("one", "plain");
    place.folder("one");
    let used = place.repo("two", "used");
    let mut model = Model::load(git_cli(), Some(place.state_file.clone()));
    model.open(&used).expect("opens");
    let root = model
        .state()
        .active_workspace()
        .expect("active")
        .to_path_buf();
    model.close(&root);
    drop(model);
    let state_file = place.state_file.clone();
    let picker = Dialog::default().picker();
    // The headless runner does not say that Tab shows the focus, as a window does.
    let wrapped = move || {
        let mut mode = use_hook(|| Platform::get().current_window()).navigation_mode;
        rect()
            .expanded()
            .on_global_key_down(move |event: Event<KeyboardEventData>| {
                if event.key == Key::Named(NamedKey::Tab) {
                    mode.set(NavigationMode::Keyboard);
                }
            })
            .child(gvade::app_with(
                git_cli(),
                Some(state_file.clone()),
                picker.clone(),
            )())
            .into_element()
    };
    let mut runner = window(wrapped, SIZE, 1.);
    wait(&mut runner, "both entries", |r| {
        !named(r, "plain").is_empty() && !named(r, "used").is_empty()
    });
    let ring = |runner: &TestingRunner, name: &str| {
        runner
            .find_many(|_, element| {
                if element.accessibility().builder.label() != Some(name) {
                    return None;
                }
                let border = Rect::try_downcast(element)?
                    .style
                    .borders
                    .first()
                    .cloned()?;
                Some((border.width.top, border.fill))
            })
            .first()
            .cloned()
    };
    let accent = Some((tokens::ESPACIO_2, colour(tokens::OSCURO.acento_texto)));
    let mut seen = [false; 2];
    assert_eq!(
        (ring(&runner, "used"), ring(&runner, "plain")),
        (None, None)
    );
    for _ in 0..20 {
        runner.press_key(Key::Named(NamedKey::Tab));
        settle(&mut runner);
        let rings = [ring(&runner, "used"), ring(&runner, "plain")];
        assert!(rings.iter().flatten().count() <= 1, "{rings:?}");
        for (seen, found) in seen.iter_mut().zip(&rings) {
            *seen |= *found == accent;
        }
    }
    assert_eq!(seen, [true, true], "a recent entry and one of a folder");
}
