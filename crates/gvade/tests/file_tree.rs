//! The virtualized tree pane, the file view and the missing-workspace notice, headless, over real `git` in temporary
//! folders (T4 done-when 11, with 13).

// The same repositories as the core's tests.
#[path = "../../gvade-core/tests/common/mod.rs"]
mod common;

use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use common::*;
use freya::elements::paragraph::Paragraph;
use freya::prelude::*;
use freya_testing::prelude::*;
use gvade::model::{Model, SharedGit};
use gvade::strings;
use gvade::views::file_view::Copier;
use gvade_core::git::GitCli;
use gvade_core::state::{AppState, StateFile};
use gvade_core::tokens;
use gvade_core::workspace::Workspace;
use tempfile::TempDir;

const WIDE: (f32, f32) = (1280., 800.);
const NARROW: (f32, f32) = (960., 600.);

fn git_cli() -> SharedGit {
    Arc::new(GitCli::default())
}

/// A repository, open in the state file of one test.
struct Place {
    _dir: TempDir,
    root: PathBuf,
    state_file: StateFile,
}

/// A repository with what `fill` writes in it, committed (so that no row carries a mark) and left open.
fn place(fill: impl FnOnce(&Path)) -> Place {
    let dir = scratch();
    let state_file = StateFile::at(dir.path().join("config").join("recent.json"));
    let root = repo(dir.path(), "alpha");
    let root = Workspace::open(&GitCli::default(), &root)
        .expect("opens")
        .root;
    fill(&root);
    commit(&root, "files");
    let mut model = Model::load(git_cli(), Some(state_file.clone()));
    model.open(&root).expect("opens");
    Place {
        _dir: dir,
        root,
        state_file,
    }
}

impl Place {
    fn saved(&self) -> AppState {
        self.state_file.load().expect("loads").state
    }
}

/// What the app copied, in order, instead of the clipboard of whoever runs the tests.
type Copied = Rc<RefCell<Vec<String>>>;

fn start(place: &Place, (width, height): (f32, f32), scale: f32) -> (TestingRunner, Copied) {
    let copied = Copied::default();
    let sink = copied.clone();
    let app = gvade::app(git_cli(), Some(place.state_file.clone()));
    let wrapped = move || {
        let sink = sink.clone();
        use_provide_context(move || {
            Copier(Rc::new(move |text: String| sink.borrow_mut().push(text)))
        });
        app().into_element()
    };
    let physical = (width * scale, height * scale);
    let (mut runner, ()) = TestingRunner::new(wrapped, physical.into(), |_| {}, f64::from(scale));
    runner.sync_and_update();
    runner.sync_and_update();
    (runner, copied)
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
    fn of(area: Area) -> Self {
        Self {
            left: area.min_x(),
            top: area.min_y(),
            right: area.max_x(),
            bottom: area.max_y(),
        }
    }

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

    fn holds(self, (x, y): (f64, f64)) -> bool {
        x > f64::from(self.left)
            && x < f64::from(self.right)
            && y > f64::from(self.top)
            && y < f64::from(self.bottom)
    }
}

fn labels(runner: &TestingRunner, text: &str) -> Vec<Bounds> {
    runner.find_many(|node, element| {
        Label::try_downcast(element)
            .filter(|label| label.text == text)
            .map(|_| Bounds::of(node.layout().area))
    })
}

/// The elements named `name` for assistive technology.
fn named(runner: &TestingRunner, name: &str) -> Vec<Bounds> {
    runner.find_many(|node, element| {
        (element.accessibility().builder.label() == Some(name))
            .then(|| Bounds::of(node.layout().area))
    })
}

fn one(runner: &TestingRunner, name: &str) -> Bounds {
    let found = named(runner, name);
    assert_eq!(found.len(), 1, "{name:?}: {found:?}");
    found[0]
}

/// The labels reading `text` inside the region named `region`.
fn labels_in(runner: &TestingRunner, region: &str, text: &str) -> Vec<Bounds> {
    let region = one(runner, region);
    let mut found = labels(runner, text);
    found.retain(|bounds| region.holds(bounds.centre()));
    found
}

fn label_in(runner: &TestingRunner, region: &str, text: &str) -> Bounds {
    let found = labels_in(runner, region, text);
    assert_eq!(found.len(), 1, "{text:?} in {region:?}: {found:?}");
    found[0]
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

fn click(runner: &mut TestingRunner, at: (f64, f64)) {
    runner.move_cursor(at);
    runner.click_cursor(at);
    settle(runner);
}

fn key(runner: &mut TestingRunner, key: NamedKey) {
    runner.press_key(Key::Named(key));
    settle(runner);
}

/// Ctrl (Cmd on macOS) with `letter`.
fn shortcut(runner: &mut TestingRunner, letter: &str) {
    runner.send_event(PlatformEvent::Keyboard {
        name: KeyboardEventName::KeyDown,
        key: Key::Character(letter.into()),
        code: Code::Unidentified,
        modifiers: Modifiers::ctrl_or_meta(),
    });
    settle(runner);
}

/// Waits for the row `name` of the tree and clicks it.
fn choose(runner: &mut TestingRunner, name: &str) {
    wait(runner, name, |runner| !named(runner, name).is_empty());
    let at = one(runner, name).centre();
    click(runner, at);
}

/// The paragraphs of the file view: what each reads, where it is and what is selected in it.
type Line = (String, Bounds, Vec<(usize, usize)>);

fn lines(runner: &TestingRunner) -> Vec<Line> {
    runner.find_many(|node, element| {
        let paragraph = Paragraph::try_downcast(element)?;
        let read: String = paragraph
            .spans
            .iter()
            .map(|span| span.text.as_ref())
            .collect();
        let bounds = Bounds::of(node.layout().area);
        Some((read, bounds, paragraph.highlights.clone()))
    })
}

fn line(runner: &TestingRunner, text: &str) -> Bounds {
    let found = lines(runner);
    let line = found.iter().find(|(read, ..)| read == text);
    line.unwrap_or_else(|| panic!("no line {text:?}")).1
}

fn reads(runner: &TestingRunner, text: &str) -> bool {
    lines(runner).iter().any(|(read, ..)| read == text)
}

/// Drags the mouse from `from` to `to`.
fn drag(runner: &mut TestingRunner, from: (f64, f64), to: (f64, f64)) {
    runner.move_cursor(from);
    runner.press_cursor(from);
    runner.move_cursor(to);
    runner.release_cursor(to);
    settle(runner);
}

/// The start of a line.
fn before(line: Bounds) -> (f64, f64) {
    (f64::from(line.left) + 0.5, line.centre().1)
}

/// A point of a line past the end of any short text.
fn after(line: Bounds) -> (f64, f64) {
    (f64::from(line.left) + 200., line.centre().1)
}

fn numbered(count: usize) -> String {
    (1..=count).map(|n| format!("line {n}\n")).collect()
}

fn last_copy(copied: &Copied) -> String {
    copied.borrow().last().cloned().expect("something copied")
}

#[test]
fn a_tree_of_thousands_of_rows_draws_only_those_in_sight() {
    let place = place(|root| {
        for n in 0..5000 {
            write(root, &format!("f{n:05}.txt"), "x\n");
        }
    });
    let (mut runner, _) = start(&place, WIDE, 1.);
    wait(&mut runner, "the tree", |r| {
        !named(r, "f00000.txt").is_empty()
    });
    let rows = |runner: &TestingRunner| {
        runner
            .find_many(|_, element| {
                let node = element.accessibility();
                let name = node.builder.label()?;
                (name.starts_with('f') && name.ends_with(".txt")).then_some(())
            })
            .len()
    };
    let drawn = rows(&runner);
    assert!((5..40).contains(&drawn), "{drawn} rows drawn");

    let at = one(&runner, strings::TREE()).centre();
    runner.scroll(at, (0., -1_000_000.));
    settle(&mut runner);
    assert!(!named(&runner, "f04999.txt").is_empty(), "the last row");
    let drawn = rows(&runner);
    assert!((5..40).contains(&drawn), "{drawn} rows drawn");
}

#[test]
fn folders_open_and_close_and_a_file_replaces_the_one_shown() {
    let place = place(|root| {
        write(root, "src/one.txt", "first file\n");
        write(root, "two.txt", "second file\n");
    });
    let (mut runner, _) = start(&place, WIDE, 1.);
    wait(&mut runner, "the tree", |r| !named(r, "src").is_empty());
    assert!(shows(&runner, strings::NOTHING_OPEN()));
    assert!(named(&runner, "one.txt").is_empty(), "folders start closed");

    choose(&mut runner, "src");
    choose(&mut runner, "one.txt");
    assert!(reads(&runner, "first file"));
    assert!(!shows(&runner, strings::NOTHING_OPEN()));

    choose(&mut runner, "two.txt");
    assert!(reads(&runner, "second file"));
    assert!(!reads(&runner, "first file"), "no tabs");

    choose(&mut runner, "src");
    assert!(named(&runner, "one.txt").is_empty(), "closed again");
    assert!(reads(&runner, "second file"));
}

#[test]
fn enter_on_the_focused_row_opens_the_file() {
    let place = place(|root| {
        write(root, "one.txt", "first file\n");
        write(root, "two.txt", "second file\n");
    });
    let (mut runner, _) = start(&place, WIDE, 1.);
    choose(&mut runner, "one.txt");
    // The next stops of the focus after a row are the rows below it: the repository's own file, then the other.
    key(&mut runner, NamedKey::Tab);
    key(&mut runner, NamedKey::Tab);
    key(&mut runner, NamedKey::Enter);
    assert!(reads(&runner, "second file"));
}

#[test]
fn a_file_of_thousands_of_lines_draws_only_those_in_sight() {
    let place = place(|root| write(root, "big.txt", &numbered(20_000)));
    let (mut runner, _) = start(&place, WIDE, 1.);
    choose(&mut runner, "big.txt");
    assert!(reads(&runner, "line 1"));
    label_in(&runner, strings::FILE_VIEW(), "1");
    let drawn = lines(&runner).len();
    assert!((10..60).contains(&drawn), "{drawn} lines drawn");

    let at = one(&runner, strings::FILE_VIEW()).centre();
    runner.scroll(at, (0., -10_000_000.));
    settle(&mut runner);
    assert!(reads(&runner, "line 20000"));
    label_in(&runner, strings::FILE_VIEW(), "20000");
    let drawn = lines(&runner).len();
    assert!((10..60).contains(&drawn), "{drawn} lines drawn");
}

#[test]
fn binary_truncated_and_lossy_files_say_so() {
    let place = place(|root| {
        fs::write(root.join("a.bin"), [0u8, 1, 2, 3]).expect("writes");
        write(root, "b.txt", &"0123456789abcdef\n".repeat(200_000));
        fs::write(root.join("c.txt"), b"caf\xe9\n").expect("writes");
        write(root, "d.txt", "plain\n");
    });
    let (mut runner, _) = start(&place, WIDE, 1.);

    choose(&mut runner, "a.bin");
    assert!(shows(&runner, &strings::binary_file(4)));
    assert!(lines(&runner).is_empty());

    choose(&mut runner, "b.txt");
    assert!(shows(&runner, strings::TRUNCATED()));
    assert!(!shows(&runner, strings::LOSSY()));
    assert!(reads(&runner, "0123456789abcdef"));

    choose(&mut runner, "c.txt");
    assert!(shows(&runner, strings::LOSSY()));
    assert!(!shows(&runner, strings::TRUNCATED()));
    assert!(reads(&runner, "caf\u{fffd}"));

    choose(&mut runner, "d.txt");
    assert!(!shows(&runner, strings::LOSSY()));
    assert!(!shows(&runner, strings::TRUNCATED()));
}

#[test]
fn a_drag_selects_across_lines_and_ctrl_c_copies_the_text_without_the_numbers() {
    // A tab and a form feed, which the view shows as spaces.
    const FILE: &str = "alpha\n\tbeta\n\ngamma\x0c!";
    let place = place(|root| write(root, "a.txt", &format!("{FILE}\n")));
    let (mut runner, copied) = start(&place, WIDE, 1.);
    choose(&mut runner, "a.txt");
    let first = line(&runner, "alpha");
    let second = line(&runner, "    beta");
    let last = line(&runner, "gamma !");

    click(&mut runner, before(first));
    shortcut(&mut runner, "c");
    assert!(copied.borrow().is_empty(), "nothing selected yet");

    drag(&mut runner, before(first), after(last));
    let selected = lines(&runner)
        .iter()
        .filter(|(.., selected)| !selected.is_empty())
        .count();
    assert_eq!(selected, 4, "highlighted");
    shortcut(&mut runner, "c");
    assert_eq!(last_copy(&copied), FILE);

    // Upwards, from the end of the second line to the start of the first.
    drag(&mut runner, after(second), before(first));
    shortcut(&mut runner, "c");
    assert_eq!(last_copy(&copied), "alpha\n\tbeta");

    click(&mut runner, before(first));
    shortcut(&mut runner, "a");
    shortcut(&mut runner, "c");
    assert_eq!(last_copy(&copied), FILE);

    // Read-only.
    runner.write_text("z");
    shortcut(&mut runner, "x");
    shortcut(&mut runner, "v");
    assert!(reads(&runner, "alpha"));
    assert_eq!(lines(&runner).len(), 4);
}

#[test]
fn a_drag_past_the_bottom_scrolls_and_keeps_selecting() {
    let place = place(|root| write(root, "big.txt", &numbered(500)));
    let (mut runner, copied) = start(&place, WIDE, 1.);
    choose(&mut runner, "big.txt");
    let first = line(&runner, "line 1");
    let view = one(&runner, strings::FILE_VIEW());
    runner.move_cursor(before(first));
    runner.press_cursor(before(first));
    let below = (view.centre().0, f64::from(view.bottom) + 20.);
    for step in 0..80 {
        runner.move_cursor((below.0 + f64::from(step % 2), below.1));
    }
    runner.release_cursor(below);
    settle(&mut runner);
    assert!(!reads(&runner, "line 1"), "scrolled");
    shortcut(&mut runner, "c");
    let text = last_copy(&copied);
    assert!(text.starts_with("line 1\nline 2\n"), "{text:?}");
    assert!(text.lines().count() > 60, "{}", text.lines().count());
}

#[test]
fn a_drag_that_leaves_the_rows_selects_up_to_the_nearest_line_and_column() {
    let place = place(|root| write(root, "a.txt", "one\ntwo\nthree\n"));
    let (mut runner, copied) = start(&place, WIDE, 1.);
    choose(&mut runner, "a.txt");
    let view = one(&runner, strings::FILE_VIEW());
    let [first, second, third] = ["one", "two", "three"].map(|text| line(&runner, text));

    // Into the blank space under the last line.
    let under = (after(third).0, f64::from(third.bottom) + 100.);
    drag(&mut runner, before(first), under);
    shortcut(&mut runner, "c");
    assert_eq!(last_copy(&copied), "one\ntwo\nthree");

    // Out to the left, over the tree.
    let left = (f64::from(view.left) - 50., second.centre().1);
    drag(&mut runner, after(third), left);
    shortcut(&mut runner, "c");
    assert_eq!(last_copy(&copied), "two\nthree");

    // Out to the right.
    let right = (f64::from(view.right) + 50., second.centre().1);
    drag(&mut runner, before(first), right);
    shortcut(&mut runner, "c");
    assert_eq!(last_copy(&copied), "one\ntwo");
}

#[test]
fn the_scrollbars_leave_the_last_line_and_the_end_of_the_longest_in_sight() {
    let long = "wide ".repeat(1000);
    let place = place(|root| write(root, "a.txt", &format!("{}{long}\n", numbered(100))));
    for scale in [1., 2.] {
        let (mut runner, _) = start(&place, WIDE, scale);
        choose(&mut runner, "a.txt");
        let view = one(&runner, strings::FILE_VIEW());
        runner.scroll(view.centre(), (0., -1_000_000.));
        settle(&mut runner);
        runner.scroll(view.centre(), (-1_000_000., 0.));
        settle(&mut runner);
        let last = line(&runner, &long);
        let bar = tokens::ESPACIO_12 * scale;
        assert!(last.bottom <= view.bottom - bar + 0.5, "{last:?} {view:?}");
        // The scroll moves by whole pixels.
        assert!(last.right < view.right - bar + scale, "{last:?} {view:?}");
    }
}

#[test]
fn a_refresh_keeps_the_place_in_an_unchanged_file_and_shows_a_changed_one() {
    let place = place(|root| write(root, "big.txt", &numbered(500)));
    let (mut runner, _) = start(&place, WIDE, 1.);
    choose(&mut runner, "big.txt");
    let view = one(&runner, strings::FILE_VIEW());
    runner.scroll(view.centre(), (0., -2000.));
    settle(&mut runner);
    assert!(!reads(&runner, "line 1"), "scrolled");
    let from = (f64::from(view.left) + 100., view.centre().1);
    drag(&mut runner, from, (from.0 + 100., from.1 + 100.));
    let shown = format!("{:?}", lines(&runner));
    assert!(
        lines(&runner).iter().any(|(.., marked)| !marked.is_empty()),
        "selected"
    );

    // The new row says that the refresh has arrived.
    write(&place.root, "new.txt", "new\n");
    let refresh = one(&runner, strings::REFRESH()).centre();
    click(&mut runner, refresh);
    wait(&mut runner, "the new file", |r| {
        !named(r, "new.txt, untracked").is_empty()
    });
    settle(&mut runner);
    assert_eq!(format!("{:?}", lines(&runner)), shown);

    write(&place.root, "big.txt", "changed\n");
    click(&mut runner, refresh);
    wait(&mut runner, "the new text", |r| reads(r, "changed"));
    assert_eq!(lines(&runner).len(), 1);
}

#[test]
fn a_missing_workspace_offers_close_and_remove_from_recent_in_place_of_the_tree() {
    let place = place(|_| {});
    fs::remove_dir_all(&place.root).expect("removes");
    let (mut runner, _) = start(&place, WIDE, 1.);
    let notice = strings::repository_missing(&place.root);
    wait(&mut runner, "the notice", |r| shows(r, &notice));
    label_in(&runner, strings::TREE(), &notice);
    assert_eq!(place.saved().recent().len(), 1);

    let at = one(&runner, strings::REMOVE_FROM_RECENT()).centre();
    click(&mut runner, at);
    assert!(place.saved().recent().is_empty());
    assert!(shows(&runner, &notice), "it stays open");
    assert!(
        named(&runner, strings::REMOVE_FROM_RECENT()).is_empty(),
        "done"
    );

    let at = one(&runner, strings::CLOSE()).centre();
    click(&mut runner, at);
    assert!(!shows(&runner, &notice));
}

#[test]
fn the_missing_notice_fits_the_narrowest_tree_at_every_scale() {
    let place = place(|_| {});
    fs::remove_dir_all(&place.root).expect("removes");
    for scale in [1., 2.] {
        let (mut runner, _) = start(&place, NARROW, scale);
        wait(&mut runner, "the notice", |r| shows(r, strings::CLOSE()));
        let handle = one(&runner, strings::RESIZE_TREE()).centre();
        drag(&mut runner, handle, (0., handle.1));
        let tree = one(&runner, strings::TREE());
        assert!((tree.width() - 200. * scale).abs() < 1., "{tree:?}");
        let buttons = [strings::CLOSE(), strings::REMOVE_FROM_RECENT()].map(|name| {
            let button = one(&runner, name);
            let text = label_in(&runner, strings::TREE(), name);
            assert!(button.inside(tree), "{name} {button:?} in {tree:?}");
            assert!(button.height() >= tokens::OBJETIVO_TACTIL * scale - 0.5);
            assert!(text.inside(button), "{name}: {text:?} in {button:?}");
            // Not cut to an ellipsis, which would leave it narrower. 8 px is under a letter of every
            // data font: Consolas, the narrowest, takes 8.8.
            let letters = name.len() as f32;
            assert!(text.width() > 8. * letters * scale, "{name}: {text:?}");
            button
        });
        assert!(!buttons[0].overlaps(buttons[1]), "{buttons:?}");
        let notice = strings::repository_missing(&place.root);
        let notice = label_in(&runner, strings::TREE(), &notice);
        assert!(notice.inside(tree), "{notice:?} in {tree:?}");
        assert!(!notice.overlaps(buttons[0]), "{notice:?} {buttons:?}");
    }
}

/// Fails where no family of the data stack is installed and the generic `monospace` names none.
#[test]
fn the_data_font_is_monospaced() {
    // Longer than the view, so that each row is as wide as its text.
    let lines = ["i".repeat(500), "W".repeat(500)];
    let place = place(|root| {
        write(root, "narrow.txt", &lines[0]);
        write(root, "wide.txt", &lines[1]);
    });
    let (mut runner, _) = start(&place, WIDE, 1.);
    let [narrow, wide] =
        [("narrow.txt", &lines[0]), ("wide.txt", &lines[1])].map(|(name, text)| {
            choose(&mut runner, name);
            wait(&mut runner, name, |r| reads(r, text));
            settle(&mut runner);
            line(&runner, text).width()
        });
    assert!((narrow - wide).abs() < 1., "{narrow} and {wide}");
}

#[test]
fn long_names_and_lines_stay_in_their_pane_at_every_size() {
    let name = format!("{}.txt", "long-name-".repeat(20));
    let long = "wide ".repeat(1000);
    let place = place(|root| {
        let mut content = format!("{long}\n").into_bytes();
        content.extend(b"caf\xe9\n");
        fs::write(root.join(&name), content).expect("writes");
        write(root, "deep/a/b/c/d/e/f/g/h/i/j/k/l/m/n/leaf.txt", "x\n");
    });
    let folders = "deep a b c d e f g h i j k l m n";
    for size in [NARROW, WIDE] {
        for scale in [1., 2.] {
            let (mut runner, _) = start(&place, size, scale);
            wait(&mut runner, "the tree", |r| !named(r, "deep").is_empty());
            for folder in folders.split(' ') {
                // The deeper folders are below the window, or partly so: from the bottom of the tree they are whole.
                let at = one(&runner, strings::TREE()).centre();
                runner.scroll(at, (0., -100_000.));
                settle(&mut runner);
                choose(&mut runner, folder);
            }
            wait(&mut runner, "the deepest file", |r| {
                !named(r, "leaf.txt").is_empty()
            });
            let tree = one(&runner, strings::TREE());
            let at = tree.centre();
            runner.scroll(at, (0., -100_000.));
            settle(&mut runner);

            let row = one(&runner, &name);
            assert!(row.inside(tree), "{row:?} in {tree:?}");
            assert!(row.height() >= tokens::OBJETIVO_TACTIL * scale - 0.5);
            let text = label_in(&runner, strings::TREE(), &name);
            assert!(text.inside(row), "{text:?} in {row:?}");
            let bar = tokens::ESPACIO_12 * scale;
            assert!(text.right <= tree.right - bar + 0.5, "{text:?} {tree:?}");
            let leaf = one(&runner, "leaf.txt");
            let text = label_in(&runner, strings::TREE(), "leaf.txt");
            assert!(text.inside(leaf), "{text:?} {leaf:?}");
            assert!(
                text.width() > 40. * scale,
                "deep names stay readable: {text:?}"
            );

            choose(&mut runner, &name);
            let view = one(&runner, strings::FILE_VIEW());
            let notice = label_in(&runner, strings::FILE_VIEW(), strings::LOSSY());
            assert!(notice.inside(view), "{notice:?} in {view:?}");
            let shown = line(&runner, &long);
            let number = label_in(&runner, strings::FILE_VIEW(), "1");
            assert!(
                shown.top >= notice.bottom - 0.5,
                "{shown:?} under {notice:?}"
            );
            assert!(number.inside(view) && number.right <= shown.left + 0.5);
            assert!(shown.width() > view.width(), "one row, not wrapped");
            assert!(shown.height() <= 24. * scale + 0.5, "{shown:?}");

            // Sideways, to the end of the line.
            runner.scroll(view.centre(), (-1_000_000., 0.));
            settle(&mut runner);
            let shown = line(&runner, &long);
            // The scroll moves by whole pixels.
            let bar = tokens::ESPACIO_12 * scale;
            assert!(
                shown.right < view.right - bar + scale,
                "{shown:?} in {view:?}"
            );
        }
    }
}

/// A row's mark: the letter and the glyph, read by a screen reader as the change.
fn mark_of(runner: &TestingRunner, row: &str) -> Option<String> {
    let at = one(runner, row);
    let found: Vec<String> = runner.find_many(|node, element| {
        let label = Label::try_downcast(element)?;
        let bounds = Bounds::of(node.layout().area);
        // The mark is a letter, a space and a glyph.
        let marked = label.text.chars().count() == 3 && label.text.chars().nth(1) == Some(' ');
        (bounds.inside(at) && marked).then(|| label.text.to_string())
    });
    found.into_iter().next()
}

#[test]
fn changed_files_and_the_folders_holding_them_carry_a_letter_and_a_glyph_that_follow_the_changes() {
    let place = place(|root| {
        write(root, "src/kept.txt", "kept\n");
        write(root, "src/edited.txt", "before\n");
        write(root, "plain/still.txt", "still\n");
    });
    write(&place.root, "src/edited.txt", "after\n");
    write(&place.root, "src/new.txt", "new\n");
    let (mut runner, _) = start(&place, WIDE, 1.);
    wait(&mut runner, "the tree", |r| {
        !named(r, "src, holds changes (modified)").is_empty()
    });
    assert_eq!(
        mark_of(&runner, "src, holds changes (modified)").as_deref(),
        Some("M ●")
    );
    // A folder without changes carries nothing.
    assert!(!named(&runner, "plain").is_empty());
    assert_eq!(mark_of(&runner, "plain"), None);

    choose(&mut runner, "src, holds changes (modified)");
    wait(&mut runner, "the files", |r| {
        !named(r, "edited.txt, modified").is_empty()
    });
    assert_eq!(
        mark_of(&runner, "edited.txt, modified").as_deref(),
        Some("M ●")
    );
    assert_eq!(
        mark_of(&runner, "new.txt, untracked").as_deref(),
        Some("? ◌")
    );
    assert_eq!(mark_of(&runner, "kept.txt"), None);

    // F5 reads the status again: the edited file is back as committed.
    commit(&place.root, "everything");
    shortcut_f5(&mut runner);
    wait(&mut runner, "no marks", |r| {
        !named(r, "edited.txt").is_empty() && !named(r, "src").is_empty()
    });
}

fn shortcut_f5(runner: &mut TestingRunner) {
    key(runner, NamedKey::F5);
}
