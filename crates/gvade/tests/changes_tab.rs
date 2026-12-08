//! The Changes tab of the session pane (T9 done-when 10-11): headless at the smallest window (stacked) and at the
//! design size (side by side), over a temp repo with a modified file, a binary file, a too-large file and a session
//! commit.

#[path = "../../gvade-core/tests/common/mod.rs"]
mod common;

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use common::*;
use freya::prelude::*;
use freya_testing::prelude::*;
use gvade::strings;
use gvade::views::changes::ChangesView;
use gvade_core::changes::{self, Changes};
use gvade_core::git::GitCli;
use tempfile::TempDir;

#[derive(Clone, Copy, Debug)]
struct Bounds {
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
}

/// A session worktree cut at its first commit, with one session commit and three uncommitted files.
fn fixture() -> (TempDir, PathBuf, Changes) {
    let dir = scratch();
    let root = repo(dir.path(), "project");
    write(&root, "a.txt", "old\nsame\n");
    commit(&root, "a");
    let base = git(&root, &["rev-parse", "HEAD"]).trim().to_owned();
    write(&root, "c.txt", "from the agent\n");
    commit(&root, "add c");
    write(&root, "a.txt", "new\nsame\n");
    write(&root, "bin.dat", "\0\u{1}\u{2}binary");
    let big: String = (0..6000).map(|n| format!("line {n}\n")).collect();
    write(&root, "big.txt", &big);
    let changes = changes::read(&GitCli::default(), &root, &base, None).expect("read");
    (dir, root, changes)
}

fn window(root: &Path, changes: Changes, (width, height): (f32, f32)) -> TestingRunner {
    let (root, changes) = (root.to_path_buf(), Rc::new(changes));
    let app = move || {
        ChangesView {
            worktree: root.clone(),
            changes: changes.clone(),
        }
        .into_element()
    };
    let (mut runner, ()) = TestingRunner::new(app, (width, height).into(), |_| {}, 1.);
    runner.sync_and_update();
    runner.sync_and_update();
    runner
}

/// The bounds of the element whose accessibility label starts with `name`.
fn bounds(runner: &TestingRunner, name: &str) -> Option<Bounds> {
    runner.find(|node, element| {
        let accessibility = element.accessibility();
        let label = accessibility.builder.label()?;
        label.starts_with(name).then(|| {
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

fn region(runner: &TestingRunner, name: &str) -> Bounds {
    bounds(runner, name).unwrap_or_else(|| panic!("{name:?} missing"))
}

fn shows(runner: &TestingRunner, text: &str) -> bool {
    runner
        .find(|_, element| Label::try_downcast(element).filter(|label| label.text == text))
        .is_some()
}

fn press(runner: &mut TestingRunner, name: &str) {
    let area = region(runner, name);
    let at = (
        f64::from((area.left + area.right) / 2.),
        f64::from((area.top + area.bottom) / 2.),
    );
    runner.move_cursor(at);
    runner.click_cursor(at);
    runner.sync_and_update();
}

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

/// The list, the diff of the first file, then the binary and the too-large file, at one window size.
fn walk(size: (f32, f32)) -> (Bounds, Bounds) {
    let (_dir, root, changes) = fixture();
    let mut runner = window(&root, changes, size);
    let list = region(&runner, strings::CHANGED_FILES);
    let diff = region(&runner, strings::DIFF);

    // The list: status letter, path and counts, and the session commit folded under the uncommitted changes.
    assert!(shows(&runner, strings::UNCOMMITTED_CHANGES));
    assert!(shows(&runner, "M") && shows(&runner, "a.txt") && shows(&runner, "+1 -1"));
    assert!(shows(&runner, "?") && shows(&runner, "bin.dat") && shows(&runner, "big.txt"));
    assert!(shows(&runner, strings::SESSION_COMMITS));
    let commit = region(&runner, "▸ ");
    assert!(commit.top >= region(&runner, "new, untracked big.txt").bottom);
    assert!(!shows(&runner, "c.txt"), "the commit is folded");
    press(&mut runner, "▸ ");
    assert!(shows(&runner, "c.txt"), "the commit unfolds");

    // The first file is selected: its hunk header, then its lines with their markers.
    assert!(region(&runner, "modified a.txt, +1 -1, selected").top >= 0.);
    assert!(shows(&runner, "@@ -1,2 +1,2 @@"));
    assert!(shows(&runner, "-old") && shows(&runner, "+new") && shows(&runner, " same"));

    press(&mut runner, "new, untracked bin.dat");
    assert!(shows(&runner, "binary file, 1 KiB"));
    assert!(!shows(&runner, "+new"));

    press(&mut runner, "new, untracked big.txt");
    assert!(!shows(&runner, "+line 0"), "only the counts until asked");
    let button = format!("{} big.txt", strings::SHOW_ANYWAY);
    assert!(bounds(&runner, &button).is_some(), "{button} is named");
    press(&mut runner, &button);
    wait(&mut runner, "the whole file", |runner| {
        shows(runner, "+line 5999")
    });
    (list, diff)
}

#[test]
fn at_the_smallest_window_the_diff_sits_under_the_list() {
    let (list, diff) = walk((960., 600.));
    assert!(diff.top >= list.bottom, "{list:?} {diff:?}");
    assert!(diff.bottom <= 600. && diff.right <= 960.);
}

#[test]
fn at_the_design_size_the_diff_sits_beside_the_list() {
    let (list, diff) = walk((1280., 800.));
    assert!(diff.left >= list.right, "{list:?} {diff:?}");
    assert!(diff.top < list.bottom && list.top < diff.bottom, "same row");
    assert!(diff.right <= 1280. && diff.bottom <= 800.);
}

#[test]
fn a_too_large_file_says_its_counts() {
    let (_dir, root, changes) = fixture();
    let mut runner = window(&root, changes, (1280., 800.));
    press(&mut runner, "new, untracked big.txt");
    let said = runner.find(|_, element| {
        Label::try_downcast(element)
            .map(|label| label.text.clone())
            .filter(|text| text.starts_with("Too large to show ("))
    });
    let said = said.expect("the line of a file past the limits");
    assert!(said.contains(" -0"), "{said}");
}
