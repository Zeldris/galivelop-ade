//! The workspaces sidebar, folded strip included, and the workspace header, headless, over real `git` in temporary
//! folders (T4 done-when 9 and 10).

// The same repositories as the core's tests.
#[path = "../../gvade-core/tests/common/mod.rs"]
mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use common::*;
use freya::engine::prelude::{AlphaType, ColorType, ImageInfo, SkImage, raster_n32_premul};
use freya::prelude::*;
use freya_testing::prelude::*;
use gvade::model::{Model, SharedGit};
use gvade::strings;
use gvade::views::sidebar::Sidebar;
use gvade_core::git::{GitCli, Head};
use gvade_core::state::{AppState, StateFile};
use gvade_core::tokens;
use gvade_core::tree::Move;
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

impl Place {
    /// A repository of this place; its root.
    fn repo(&self, name: &str) -> PathBuf {
        let root = repo(self.dir.path(), name);
        Workspace::open(&GitCli::default(), &root)
            .expect("opens")
            .root
    }

    /// Leaves `roots` open, the last one active.
    fn open(&self, roots: &[&Path]) {
        let mut model = Model::load(git_cli(), Some(self.state_file.clone()));
        for root in roots {
            model.open(root).expect("opens");
        }
    }

    fn saved(&self) -> AppState {
        self.state_file.load().expect("loads").state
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

fn start(place: &Place, size: (f32, f32), scale: f32) -> TestingRunner {
    window(
        gvade::app(git_cli(), Some(place.state_file.clone())),
        size,
        scale,
    )
}

/// The app as in a window, where moving the focus with Tab is what shows it: the headless runner does not say so.
fn start_keyboard(place: &Place, size: (f32, f32)) -> TestingRunner {
    let app = gvade::app(git_cli(), Some(place.state_file.clone()));
    let wrapped = move || {
        let mut mode = use_hook(|| Platform::get().current_window()).navigation_mode;
        rect()
            .expanded()
            .on_global_key_down(move |event: Event<KeyboardEventData>| {
                if event.key == Key::Named(NamedKey::Tab) {
                    mode.set(NavigationMode::Keyboard);
                }
            })
            .child(app())
            .into_element()
    };
    window(wrapped, size, 1.)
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

    fn width(self) -> f32 {
        self.right - self.left
    }

    fn height(self) -> f32 {
        self.bottom - self.top
    }

    fn inside(self, outer: Self) -> bool {
        self.left > outer.left - 0.5
            && self.top > outer.top - 0.5
            && self.right < outer.right + 0.5
            && self.bottom < outer.bottom + 0.5
    }

    fn overlaps(self, other: Self) -> bool {
        self.left < other.right - 0.5
            && other.left < self.right - 0.5
            && self.top < other.bottom - 0.5
            && other.top < self.bottom - 0.5
    }
}

/// The labels reading `text` and their own colour.
fn labels(runner: &TestingRunner, text: &str) -> Vec<(Bounds, Option<Fill>)> {
    runner.find_many(|node, element| {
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
    })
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

fn one(runner: &TestingRunner, name: &str) -> Bounds {
    let found = named(runner, name);
    assert_eq!(found.len(), 1, "{name:?}: {found:?}");
    found[0]
}

/// The labels reading `text` inside the region named `region`.
fn labels_in(runner: &TestingRunner, region: &str, text: &str) -> Vec<(Bounds, Option<Fill>)> {
    let region = one(runner, region);
    labels(runner, text)
        .into_iter()
        .filter(|(bounds, _)| {
            let (x, y) = bounds.centre();
            x > f64::from(region.left)
                && x < f64::from(region.right)
                && y > f64::from(region.top)
                && y < f64::from(region.bottom)
        })
        .collect()
}

fn label_in(runner: &TestingRunner, region: &str, text: &str) -> Bounds {
    let found = labels_in(runner, region, text);
    assert_eq!(found.len(), 1, "{text:?} in {region:?}: {found:?}");
    found[0].0
}

fn shows(runner: &TestingRunner, text: &str) -> bool {
    !labels(runner, text).is_empty()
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

fn hover(runner: &mut TestingRunner, at: (f64, f64)) {
    runner.move_cursor(at);
    settle(runner);
}

fn click(runner: &mut TestingRunner, at: (f64, f64)) {
    runner.move_cursor(at);
    runner.click_cursor(at);
    settle(runner);
}

fn right_click(runner: &mut TestingRunner, at: (f64, f64)) {
    runner.move_cursor(at);
    for name in [MouseEventName::MouseDown, MouseEventName::MouseUp] {
        runner.send_event(PlatformEvent::Mouse {
            name,
            cursor: at.into(),
            button: Some(MouseButton::Right),
        });
        runner.sync_and_update();
    }
    settle(runner);
}

/// Longer than a long press takes.
const HELD: Duration = Duration::from_millis(700);

fn tap(runner: &mut TestingRunner, at: (f64, f64)) {
    runner.press_touch(at);
    runner.release_touch(at);
    settle(runner);
}

/// A finger that stays down for [`HELD`], moved to `to` on the way.
fn hold(runner: &mut TestingRunner, from: (f64, f64), to: (f64, f64)) {
    runner.press_touch(from);
    if to != from {
        runner.move_touch(to);
    }
    runner.poll(Duration::from_millis(5), HELD);
    runner.release_touch(to);
    settle(runner);
}

fn key(runner: &mut TestingRunner, key: NamedKey) {
    runner.press_key(Key::Named(key));
    settle(runner);
}

/// The colour of the pixel at `(x, y)`.
fn pixel(runner: &mut TestingRunner, x: f32, y: f32) -> [u8; 3] {
    let image = SkImage::from_encoded(runner.render()).expect("an image");
    let mut surface = raster_n32_premul((1, 1)).expect("a surface");
    surface
        .canvas()
        .draw_image(&image, (-(x as i32), -(y as i32)), None);
    let info = ImageInfo::new((1, 1), ColorType::RGBA8888, AlphaType::Unpremul, None);
    let mut found = [0u8; 4];
    assert!(surface.canvas().read_pixels(&info, &mut found, 4, (0, 0)));
    [found[0], found[1], found[2]]
}

fn rgb(token: tokens::Rgba) -> [u8; 3] {
    [token.r, token.g, token.b]
}

/// Presses Tab until the pixel at `(x, y)` takes the focus accent, which it must not have before.
fn tab_to_ring(runner: &mut TestingRunner, x: f32, y: f32) {
    let accent = rgb(tokens::OSCURO.acento_texto);
    assert_ne!(pixel(runner, x, y), accent, "ringed without focus");
    for _ in 0..30 {
        key(runner, NamedKey::Tab);
        if pixel(runner, x, y) == accent {
            return;
        }
    }
    panic!("no focus ring at ({x}, {y})");
}

/// Every file under `root`, `.git` included, with its bytes.
fn snapshot(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut found = BTreeMap::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(folder) = pending.pop() {
        for entry in fs::read_dir(folder).expect("a folder") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                found.insert(path.clone(), Vec::new());
                pending.push(path);
            } else {
                let bytes = fs::read(&path).expect("a file");
                found.insert(path, bytes);
            }
        }
    }
    found
}

fn branch(root: &Path, name: &str) {
    git(root, &["checkout", "--quiet", "-b", name]);
}

fn detach(root: &Path) -> String {
    git(root, &["checkout", "--quiet", "--detach"]);
    let sha = git(root, &["rev-parse", "--short", "HEAD"]);
    strings::head(&Head::Detached(sha))
}

/// `alpha` on branch `topic` and `beta` detached, both open, `beta` active; and what `beta`'s head reads.
fn two() -> (Place, PathBuf, PathBuf, String) {
    let place = place();
    let alpha = place.repo("alpha");
    branch(&alpha, "topic");
    let beta = place.repo("beta");
    let detached = detach(&beta);
    place.open(&[&alpha, &beta]);
    (place, alpha, beta, detached)
}

fn scanned(runner: &mut TestingRunner, detached: &str) {
    wait(runner, "the scans", |runner| {
        !labels_in(runner, strings::SIDEBAR(), "topic").is_empty()
            && !labels_in(runner, strings::SIDEBAR(), detached).is_empty()
    });
}

#[test]
fn each_open_workspace_shows_its_branch_under_its_name_and_the_active_one_the_accent_bar() {
    let (place, alpha, beta, detached) = two();
    let mut runner = start(&place, WIDE, 1.);
    scanned(&mut runner, &detached);
    for (name, head) in [("alpha", "topic"), ("beta", detached.as_str())] {
        let top = label_in(&runner, strings::SIDEBAR(), name);
        let under = label_in(&runner, strings::SIDEBAR(), head);
        assert!(top.bottom <= under.top + 0.5, "{top:?} {under:?}");
        assert!(under.inside(one(&runner, name)), "{under:?}");
    }
    for (name, root) in [("beta", &beta), ("alpha", &alpha), ("beta", &beta)] {
        let at = one(&runner, name).centre();
        click(&mut runner, at);
        assert_eq!(place.saved().active_workspace(), Some(root.as_path()));
        let bar = one(&runner, strings::ACTIVE_WORKSPACE());
        let entry = one(&runner, name);
        assert!(bar.right <= entry.left + 0.5, "{bar:?} {entry:?}");
        assert!(bar.top <= entry.top + 0.5 && bar.bottom >= entry.bottom - 0.5);
        hover(&mut runner, (700., 500.));
        let (x, y) = bar.centre();
        assert_eq!(
            pixel(&mut runner, x as f32, y as f32),
            rgb(tokens::ACENTO_VIVO)
        );
    }
}

#[test]
fn the_open_entry_at_the_bottom_goes_to_the_welcome_screen() {
    for size in [WIDE, NARROW] {
        let (place, ..) = two();
        let mut runner = start(&place, size, 1.);
        let open = one(&runner, strings::OPEN_ENTRY());
        let sidebar = one(&runner, strings::SIDEBAR());
        assert!(open.inside(sidebar), "{open:?}");
        assert!((open.bottom - size.1).abs() < 0.5, "{open:?}");
        assert!(open.height() >= tokens::OBJETIVO_TACTIL);
        assert!(open.top >= one(&runner, "beta").bottom);
        click(&mut runner, open.centre());
        assert!(shows(&runner, strings::RECENT()));
        assert_eq!(place.saved().open_workspaces().len(), 2);
    }
}

#[test]
fn the_close_button_shows_on_hover_and_closing_changes_nothing_on_disk() {
    let (place, alpha, beta, detached) = two();
    let mut runner = start(&place, WIDE, 1.);
    scanned(&mut runner, &detached);
    let close = strings::close_workspace("alpha");
    assert!(named(&runner, &close).is_empty());
    let before = snapshot(&alpha);

    let at = one(&runner, "alpha").centre();
    hover(&mut runner, at);
    let button = one(&runner, &close);
    assert!(button.width() >= tokens::OBJETIVO_TACTIL);
    assert!(button.height() >= tokens::OBJETIVO_TACTIL);
    assert!(button.inside(one(&runner, strings::SIDEBAR())));
    assert!(!button.overlaps(one(&runner, "alpha")));
    assert!(named(&runner, &strings::close_workspace("beta")).is_empty());
    hover(&mut runner, (700., 500.));
    assert!(named(&runner, &close).is_empty());

    hover(&mut runner, at);
    let target = one(&runner, &close).centre();
    click(&mut runner, target);
    assert!(named(&runner, "alpha").is_empty());
    let saved = place.saved();
    assert_eq!(saved.open_workspaces(), std::slice::from_ref(&beta));
    assert!(saved.recent().iter().any(|entry| entry.path == alpha));
    assert_eq!(snapshot(&alpha), before);

    // Closing the last one shows the welcome screen, which still lists both.
    let at = one(&runner, "beta").centre();
    hover(&mut runner, at);
    let target = one(&runner, &strings::close_workspace("beta")).centre();
    click(&mut runner, target);
    assert!(shows(&runner, strings::RECENT()));
    assert!(shows(&runner, "alpha") && shows(&runner, "beta"));
}

#[test]
fn the_context_menu_closes_the_workspace_also_in_the_folded_strip() {
    for size in [WIDE, NARROW] {
        let (place, alpha, beta, _) = two();
        let mut runner = start(&place, size, 1.);
        let entry = one(&runner, "alpha").centre();
        assert!(named(&runner, strings::CLOSE_WORKSPACE()).is_empty());

        right_click(&mut runner, entry);
        let item = one(&runner, strings::CLOSE_WORKSPACE());
        assert!(item.height() >= tokens::OBJETIVO_TACTIL, "{item:?}");
        assert!(item.right <= size.0 && item.bottom <= size.1, "{item:?}");
        // Opening the menu neither switches nor closes.
        assert_eq!(place.saved().active_workspace(), Some(beta.as_path()));

        // A press elsewhere, and Escape, leave everything open.
        click(&mut runner, (700., 500.));
        assert!(named(&runner, strings::CLOSE_WORKSPACE()).is_empty());
        right_click(&mut runner, entry);
        key(&mut runner, NamedKey::Escape);
        assert!(named(&runner, strings::CLOSE_WORKSPACE()).is_empty());
        assert_eq!(place.saved().open_workspaces().len(), 2);

        // Only one menu at a time.
        let other = one(&runner, "beta").centre();
        right_click(&mut runner, other);
        right_click(&mut runner, entry);
        let item = one(&runner, strings::CLOSE_WORKSPACE());
        click(&mut runner, item.centre());
        assert!(named(&runner, "alpha").is_empty(), "{size:?}");
        assert!(named(&runner, strings::CLOSE_WORKSPACE()).is_empty());
        let saved = place.saved();
        assert_eq!(saved.open_workspaces(), std::slice::from_ref(&beta));
        assert!(saved.recent().iter().any(|entry| entry.path == alpha));
    }
}

#[test]
fn a_tree_drag_released_over_an_open_menu_ends_there() {
    let (place, ..) = two();
    let mut runner = start(&place, NARROW, 1.);
    let entry = one(&runner, "alpha").centre();
    right_click(&mut runner, entry);
    let item = one(&runner, strings::CLOSE_WORKSPACE());
    let from = one(&runner, strings::RESIZE_TREE()).centre();
    let over = item.centre();
    assert!(from.0 > f64::from(item.right), "{from:?} {item:?}");

    runner.press_cursor(from);
    runner.move_cursor(over);
    runner.release_cursor(over);
    settle(&mut runner);
    let left = one(&runner, strings::RESIZE_TREE()).left;
    assert!(f64::from(left) < from.0 - 22., "the drag moved the tree");
    // A release inside the menu leaves it open.
    one(&runner, strings::CLOSE_WORKSPACE());

    hover(&mut runner, (700., 500.));
    assert_eq!(one(&runner, strings::RESIZE_TREE()).left, left);
}

#[test]
fn by_touch_a_long_press_opens_the_context_menu_of_the_folded_strip() {
    for scale in [1., 2.] {
        let (place, alpha, beta, _) = two();
        let mut runner = start(&place, NARROW, scale);
        // A short tap switches and opens no menu.
        let first = one(&runner, "alpha").centre();
        tap(&mut runner, first);
        assert_eq!(place.saved().active_workspace(), Some(alpha.as_path()));
        assert!(named(&runner, strings::CLOSE_WORKSPACE()).is_empty());

        // A finger that drags is scrolling the list: neither a menu nor a switch.
        let second = one(&runner, "beta").centre();
        hold(
            &mut runner,
            second,
            (second.0, second.1 + 16. * f64::from(scale)),
        );
        assert!(named(&runner, strings::CLOSE_WORKSPACE()).is_empty());
        assert_eq!(place.saved().active_workspace(), Some(alpha.as_path()));

        // Held still, it opens the menu without switching, and the release leaves it open.
        hold(&mut runner, second, second);
        let item = one(&runner, strings::CLOSE_WORKSPACE());
        assert_eq!(place.saved().active_workspace(), Some(alpha.as_path()));
        assert_eq!(place.saved().open_workspaces().len(), 2);

        tap(&mut runner, item.centre());
        assert!(named(&runner, "beta").is_empty());
        assert!(named(&runner, strings::CLOSE_WORKSPACE()).is_empty());
        let saved = place.saved();
        assert_eq!(saved.open_workspaces(), std::slice::from_ref(&alpha));
        assert!(saved.recent().iter().any(|entry| entry.path == beta));
    }
}

#[test]
fn by_touch_the_wide_sidebar_switches_on_a_tap_and_closes_with_its_button() {
    let (place, alpha, beta, _) = two();
    let mut runner = start(&place, WIDE, 1.);
    let entry = one(&runner, "alpha").centre();
    tap(&mut runner, entry);
    assert_eq!(place.saved().active_workspace(), Some(alpha.as_path()));
    one(&runner, &strings::close_workspace("alpha"));
    // A tap elsewhere puts the button away; the next one on the entry brings it back.
    tap(&mut runner, (700., 500.));
    assert!(named(&runner, &strings::close_workspace("alpha")).is_empty());
    tap(&mut runner, entry);
    let close = one(&runner, &strings::close_workspace("alpha"));
    tap(&mut runner, close.centre());
    assert!(named(&runner, "alpha").is_empty());
    assert_eq!(place.saved().open_workspaces(), std::slice::from_ref(&beta));
}

#[test]
fn the_keyboard_sees_its_focus_and_reaches_the_close_button() {
    let (place, _, beta, _) = two();
    let mut runner = start_keyboard(&place, WIDE);
    let entry = one(&runner, "alpha");
    tab_to_ring(&mut runner, entry.left + 1., entry.bottom - 8.);
    // The close button shows for the focused entry, and stays when the focus moves to it.
    let close = strings::close_workspace("alpha");
    one(&runner, &close);
    key(&mut runner, NamedKey::Tab);
    let button = one(&runner, &close);
    assert_eq!(
        pixel(&mut runner, button.left.ceil(), button.bottom - 8.),
        rgb(tokens::OSCURO.acento_texto)
    );
    key(&mut runner, NamedKey::Enter);
    assert_eq!(place.saved().open_workspaces(), [beta]);
}

#[test]
fn the_keyboard_opens_the_context_menu_of_the_folded_strip() {
    let (place, _, beta, _) = two();
    let mut runner = start_keyboard(&place, NARROW);
    let entry = one(&runner, "alpha");
    tab_to_ring(&mut runner, entry.left + 1., entry.bottom - 8.);
    key(&mut runner, NamedKey::ContextMenu);
    let item = one(&runner, strings::CLOSE_WORKSPACE());
    assert_eq!(
        pixel(&mut runner, item.left + 1., item.bottom - 8.),
        rgb(tokens::OSCURO.acento_texto)
    );
    key(&mut runner, NamedKey::Enter);
    assert_eq!(place.saved().open_workspaces(), [beta]);
}

#[test]
fn the_open_entry_and_the_refresh_button_draw_their_focus() {
    let (place, ..) = two();
    let mut runner = start_keyboard(&place, WIDE);
    let open = one(&runner, strings::OPEN_ENTRY());
    tab_to_ring(&mut runner, open.left + 1., open.bottom - 8.);
    let mut runner = start_keyboard(&place, WIDE);
    let refresh = one(&runner, strings::REFRESH());
    tab_to_ring(&mut runner, refresh.left.ceil(), refresh.top + 20.);
}

#[test]
fn switching_keeps_each_workspace_its_folders_selection_and_open_file() {
    let place = place();
    let alpha = place.repo("alpha");
    write(&alpha, "src/main.rs", "fn main() {}\n");
    let beta = place.repo("beta");
    write(&beta, "docs/a.md", "a\n");
    place.open(&[&alpha, &beta]);
    let state_file = place.state_file.clone();
    // The sidebar beside what the active workspace holds; a press there expands the first folder and opens its file.
    let probe = move || {
        let mut model = gvade::use_model(&git_cli(), Some(&state_file));
        let text = {
            let read = model.read();
            let open = read.active().expect("one is open");
            let rows: Vec<_> = open.tree.rows().iter().map(|row| &row.name).collect();
            format!(
                "{} rows={rows:?} selected={:?} file={:?}",
                open.name,
                open.tree.selected(),
                open.file.as_ref().map(|file| &file.path)
            )
        };
        rect()
            .expanded()
            .horizontal()
            .child(
                rect()
                    .width(Size::px(tokens::BARRA_LATERAL_ANCHO))
                    .height(Size::fill())
                    .a11y_alt(strings::SIDEBAR())
                    .child(Sidebar { folded: false }),
            )
            .child(
                rect()
                    .expanded()
                    .on_press(move |_| {
                        let mut model = model.write();
                        for movement in [Move::Down, Move::Right, Move::Down, Move::Enter] {
                            model.tree_move(movement);
                        }
                    })
                    .child(label().text(text)),
            )
            .into_element()
    };
    let mut runner = window(probe, WIDE, 1.);
    let state = |runner: &TestingRunner| {
        runner
            .find(|_, element| {
                Label::try_downcast(element)
                    .map(|label| label.text.to_string())
                    .filter(|text| text.contains(" rows="))
            })
            .expect("the probe")
    };
    wait(&mut runner, "beta", |runner| state(runner).contains("docs"));
    click(&mut runner, (700., 400.));
    wait(&mut runner, "the file of beta", |runner| {
        state(runner).contains("file=Some")
    });
    let in_beta = state(&runner);
    assert!(in_beta.contains("a.md"), "{in_beta}");

    let at = one(&runner, "alpha").centre();
    click(&mut runner, at);
    wait(&mut runner, "alpha", |runner| state(runner).contains("src"));
    let untouched = state(&runner);
    assert!(untouched.contains("selected=None file=None"), "{untouched}");
    click(&mut runner, (700., 400.));
    wait(&mut runner, "the file of alpha", |runner| {
        state(runner).contains("file=Some")
    });
    let in_alpha = state(&runner);
    assert!(in_alpha.contains("main.rs"), "{in_alpha}");

    for (name, expected) in [("beta", &in_beta), ("alpha", &in_alpha)] {
        let at = one(&runner, name).centre();
        click(&mut runner, at);
        wait(&mut runner, name, |runner| &state(runner) == expected);
    }
}

#[test]
fn the_folded_strip_shows_initials_with_name_and_branch_in_a_tooltip() {
    let place = place();
    let long = place.repo("galivelop-ade");
    branch(&long, "topic");
    let other = place.repo("beta");
    place.open(&[&long, &other]);
    let mut runner = start(&place, NARROW, 1.);
    wait(&mut runner, "the scan", |runner| shows(runner, "main"));
    let sidebar = one(&runner, strings::SIDEBAR());
    assert!((sidebar.width() - tokens::ESPACIO_56).abs() < 0.5);
    let initials = label_in(&runner, strings::SIDEBAR(), "GA");
    label_in(&runner, strings::SIDEBAR(), "B");
    assert!(labels_in(&runner, strings::SIDEBAR(), "galivelop-ade").is_empty());
    let entry = one(&runner, "galivelop-ade");
    assert!(entry.inside(sidebar) && initials.inside(entry), "{entry:?}");
    assert!(entry.width() >= tokens::OBJETIVO_TACTIL);
    assert!(entry.height() >= tokens::OBJETIVO_TACTIL);

    assert!(!shows(&runner, "topic"));
    hover(&mut runner, entry.centre());
    // The branch of the other workspace may still be being read when the tooltip opens.
    wait(&mut runner, "the tooltip's branch", |runner| {
        shows(runner, "topic")
    });
    // The header shows `beta`, the active one, so these labels are the tooltip's.
    let name = labels(&runner, "galivelop-ade");
    let head = labels(&runner, "topic");
    assert_eq!((name.len(), head.len()), (1, 1));
    let (name, head) = (name[0].0, head[0].0);
    assert!(name.bottom <= head.top + 0.5, "{name:?} {head:?}");
    for bounds in [name, head] {
        assert!(bounds.left >= sidebar.right, "{bounds:?}");
        assert!(bounds.right <= NARROW.0 && bounds.bottom <= NARROW.1);
        assert!(bounds.height() > tokens::LETRA_75, "{bounds:?}");
    }
    // No close button fits in the strip; the context menu has the action.
    assert!(named(&runner, &strings::close_workspace("galivelop-ade")).is_empty());
    hover(&mut runner, (700., 500.));
    assert!(!shows(&runner, "topic"));

    click(&mut runner, entry.centre());
    assert_eq!(place.saved().active_workspace(), Some(long.as_path()));
}

#[test]
fn the_tooltip_shows_over_the_handle_of_the_tree() {
    let (place, ..) = two();
    let mut runner = start(&place, NARROW, 1.);
    // Drag the tree to its narrowest, so the handle comes as close to the strip as it can.
    let from = one(&runner, strings::RESIZE_TREE()).centre();
    runner.press_cursor(from);
    runner.move_cursor((from.0 - 500., from.1));
    runner.release_cursor((from.0 - 500., from.1));
    settle(&mut runner);
    let line = one(&runner, strings::RESIZE_TREE()).left;
    let second = one(&runner, "beta");
    let y = second.top + 8.;
    assert_eq!(pixel(&mut runner, line, y), rgb(tokens::OSCURO.filete));
    hover(&mut runner, second.centre());
    assert_ne!(pixel(&mut runner, line, y), rgb(tokens::OSCURO.filete));
}

#[test]
fn the_header_shows_name_branch_path_mark_and_refreshes() {
    let place = place();
    let flow = place.repo("flow");
    write(&flow, ".claude/gw.json", "{}\n");
    let plain = place.repo("plain");
    place.open(&[&plain, &flow]);
    let mut runner = start(&place, WIDE, 1.);
    wait(&mut runner, "the scan", |runner| {
        !labels_in(runner, strings::HEADER(), "main").is_empty()
    });
    let header = one(&runner, strings::HEADER());
    let name = label_in(&runner, strings::HEADER(), "flow");
    let head = label_in(&runner, strings::HEADER(), "main");
    let mark = label_in(&runner, strings::HEADER(), strings::WORKFLOW());
    let path = labels_in(&runner, strings::HEADER(), &flow.display().to_string());
    assert_eq!(path.len(), 1);
    let dimmed = tokens::OSCURO.texto_3;
    assert_eq!(
        path[0].1,
        Some(Color::from_argb(dimmed.a, dimmed.r, dimmed.g, dimmed.b).into())
    );
    let refresh = one(&runner, strings::REFRESH());
    assert!(refresh.height() >= tokens::OBJETIVO_TACTIL);
    let all = [name, head, mark, path[0].0, refresh];
    for (index, first) in all.iter().enumerate() {
        assert!(first.inside(header), "{first:?} {header:?}");
        for second in &all[index + 1..] {
            assert!(!first.overlaps(*second), "{first:?} {second:?}");
        }
    }

    branch(&flow, "later");
    assert!(labels_in(&runner, strings::HEADER(), "later").is_empty());
    click(&mut runner, refresh.centre());
    wait(&mut runner, "the refresh", |runner| {
        !labels_in(runner, strings::HEADER(), "later").is_empty()
    });

    let detached = detach(&flow);
    click(&mut runner, refresh.centre());
    wait(&mut runner, "the detached head", |runner| {
        !labels_in(runner, strings::HEADER(), &detached).is_empty()
    });

    // Without the workflow there is no mark.
    let at = one(&runner, "plain").centre();
    click(&mut runner, at);
    label_in(&runner, strings::HEADER(), "plain");
    assert!(labels_in(&runner, strings::HEADER(), strings::WORKFLOW()).is_empty());
}

#[test]
fn a_missing_workspace_says_so_in_the_sidebar_and_the_header() {
    let (place, alpha, ..) = two();
    fs::remove_dir_all(&alpha).expect("removed");
    let mut runner = start(&place, WIDE, 1.);
    wait(&mut runner, "the scan", |runner| {
        !labels_in(runner, strings::SIDEBAR(), strings::MISSING()).is_empty()
    });
    let at = one(&runner, "alpha").centre();
    click(&mut runner, at);
    label_in(&runner, strings::HEADER(), strings::MISSING());
}

#[test]
fn long_names_and_paths_push_and_overlap_nothing() {
    let place = place();
    let name = format!("a-very-long-repository-name-{}", "x".repeat(120));
    let head = format!("feature/a-very-long-branch-name-{}", "y".repeat(120));
    let long = place.repo(&name);
    write(&long, ".claude/gw.json", "{}\n");
    branch(&long, &head);
    place.open(&[&long]);
    for (size, scale) in [(NARROW, 1.), (NARROW, 2.), (WIDE, 1.)] {
        let mut runner = start(&place, size, scale);
        wait(&mut runner, "the scan", |runner| {
            !labels_in(runner, strings::HEADER(), &head).is_empty()
        });
        let window = Bounds {
            left: 0.,
            top: 0.,
            right: size.0 * scale,
            bottom: size.1 * scale,
        };
        let sidebar = one(&runner, strings::SIDEBAR());
        let header = one(&runner, strings::HEADER());
        let width = if size == WIDE {
            tokens::BARRA_LATERAL_ANCHO
        } else {
            tokens::ESPACIO_56
        };
        assert!((sidebar.width() - width * scale).abs() < 0.5, "{sidebar:?}");
        assert!((header.right - window.right).abs() < 0.5, "{header:?}");
        let refresh = one(&runner, strings::REFRESH());
        assert!(refresh.width() >= tokens::OBJETIVO_TACTIL * scale);
        let all = [
            label_in(&runner, strings::HEADER(), &name),
            label_in(&runner, strings::HEADER(), &head),
            label_in(&runner, strings::HEADER(), strings::WORKFLOW()),
            label_in(&runner, strings::HEADER(), &long.display().to_string()),
            refresh,
        ];
        for (index, first) in all.iter().enumerate() {
            assert!(
                first.inside(header),
                "{size:?} {scale}: {first:?} {header:?}"
            );
            assert!(first.width() > 0.);
            for second in &all[index + 1..] {
                assert!(!first.overlaps(*second), "{first:?} {second:?}");
            }
        }
        let at = one(&runner, &name).centre();
        hover(&mut runner, at);
        let entry = one(&runner, &name);
        assert!(entry.inside(sidebar), "{entry:?}");
        if size == WIDE {
            let close = one(&runner, &strings::close_workspace(&name));
            assert!(close.inside(sidebar) && !close.overlaps(entry), "{close:?}");
            assert!(label_in(&runner, strings::SIDEBAR(), &name).inside(entry));
        } else {
            // The header's and the tooltip's.
            let found = labels(&runner, &name);
            assert_eq!(found.len(), 2);
            for (bounds, _) in found {
                assert!(bounds.inside(window), "{bounds:?}");
            }
        }
    }
}

#[test]
fn at_960_by_600_and_scale_2_many_workspaces_leave_the_open_entry_in_place() {
    let place = place();
    let roots: Vec<_> = (0..14)
        .map(|n| place.repo(&format!("repo-{n:02}")))
        .collect();
    place.open(&roots.iter().map(PathBuf::as_path).collect::<Vec<_>>());
    let runner = start(&place, NARROW, 2.);
    let sidebar = one(&runner, strings::SIDEBAR());
    let open = one(&runner, strings::OPEN_ENTRY());
    assert!(open.inside(sidebar), "{open:?}");
    assert!((open.bottom - 1200.).abs() < 0.5, "{open:?}");
    assert!(open.height() >= tokens::OBJETIVO_TACTIL * 2.);
    let first = one(&runner, "repo-00");
    assert!(first.width() >= tokens::OBJETIVO_TACTIL * 2.);
    assert!(first.height() >= tokens::OBJETIVO_TACTIL * 2.);
    let refresh = one(&runner, strings::REFRESH());
    assert!(
        refresh.inside(one(&runner, strings::HEADER())),
        "{refresh:?}"
    );
}

#[test]
fn notices_stay_visible_on_the_workspace_screen_until_dismissed() {
    let (place, ..) = two();
    let mut runner = start(&place, NARROW, 1.);
    // A file where the config folder was: the next save fails.
    let config = place.dir.path().join("config");
    fs::remove_dir_all(&config).expect("removed");
    fs::write(&config, "not a folder").expect("written");
    let at = one(&runner, "alpha").centre();
    click(&mut runner, at);
    hover(&mut runner, (700., 500.));
    let notice = |runner: &TestingRunner| {
        runner.find(|node, element| {
            Label::try_downcast(element)
                .filter(|label| label.text.starts_with(strings::STATE_NOT_SAVED()))
                .map(|_| {
                    let area = node.layout().area;
                    (area.min_y(), area.max_x(), area.max_y())
                })
        })
    };
    let (top, right, bottom) = notice(&runner).expect("the notice");
    assert!(right <= NARROW.0 && bottom <= NARROW.1);
    assert!(top >= one(&runner, strings::HEADER()).bottom - 0.5);
    let tree = one(&runner, strings::TREE());
    assert!(tree.top >= bottom - 0.5 && tree.height() > 300., "{tree:?}");
    let size = runner.find(|_, element| {
        Label::try_downcast(element)
            .filter(|label| label.text.starts_with(strings::STATE_NOT_SAVED()))
            .map(|label| label.text_style_data.font_size)
    });
    assert_eq!(size, Some(Some(tokens::LETRA_100.into())));
    let dismiss = one(&runner, strings::DISMISS());
    assert!(dismiss.right <= NARROW.0);
    click(&mut runner, dismiss.centre());
    assert!(notice(&runner).is_none());
}

#[test]
fn escape_and_tab_close_the_context_menu_and_give_the_focus_back_to_its_entry() {
    for closing in [NamedKey::Escape, NamedKey::Tab] {
        let (place, ..) = two();
        let mut runner = start_keyboard(&place, NARROW);
        let entry = one(&runner, "alpha");
        let (x, y) = (entry.left + 1., entry.bottom - 8.);
        let accent = rgb(tokens::OSCURO.acento_texto);
        tab_to_ring(&mut runner, x, y);
        key(&mut runner, NamedKey::ContextMenu);
        assert_ne!(pixel(&mut runner, x, y), accent, "the item has the focus");
        key(&mut runner, closing);
        assert!(
            named(&runner, strings::CLOSE_WORKSPACE()).is_empty(),
            "{closing:?}"
        );
        assert_eq!(pixel(&mut runner, x, y), accent, "{closing:?}");
        assert_eq!(place.saved().open_workspaces().len(), 2);
    }
}

#[test]
fn shift_f10_opens_the_context_menu_and_f10_alone_does_not() {
    let (place, ..) = two();
    let mut runner = start_keyboard(&place, NARROW);
    let entry = one(&runner, "alpha");
    tab_to_ring(&mut runner, entry.left + 1., entry.bottom - 8.);
    for (modifiers, opens) in [(Modifiers::empty(), false), (Modifiers::SHIFT, true)] {
        runner.send_event(PlatformEvent::Keyboard {
            name: KeyboardEventName::KeyDown,
            key: Key::Named(NamedKey::F10),
            code: Code::Unidentified,
            modifiers,
        });
        settle(&mut runner);
        assert_eq!(
            !named(&runner, strings::CLOSE_WORKSPACE()).is_empty(),
            opens
        );
    }
}

#[test]
fn enter_on_a_focused_entry_switches_to_its_workspace() {
    let (place, alpha, ..) = two();
    let mut runner = start_keyboard(&place, NARROW);
    let entry = one(&runner, "alpha");
    tab_to_ring(&mut runner, entry.left + 1., entry.bottom - 8.);
    key(&mut runner, NamedKey::Enter);
    assert_eq!(place.saved().active_workspace(), Some(alpha.as_path()));
}
