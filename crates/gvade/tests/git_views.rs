//! The git state of the workspace in the header, headless, over real `git` in temporary folders (T11 done-when 13 and
//! the refresh of 15). The window's focus event is played by writing the state that event writes.
#![cfg_attr(not(unix), allow(dead_code, unused_imports))]

// The same repositories as the core's tests.
#[path = "../../gvade-core/tests/common/mod.rs"]
mod common;

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use common::*;
use freya::prelude::*;
use freya_testing::prelude::*;
use gvade::model::{Model, SharedGit};
use gvade::strings;
use gvade::views::header::Header;
use gvade_core::git::GitCli;
use gvade_core::state::StateFile;
use gvade_core::workspace::Workspace;
use tempfile::TempDir;

fn git_cli() -> SharedGit {
    Arc::new(GitCli::default())
}

/// A repository, open in the state file of one test.
struct Place {
    dir: TempDir,
    root: PathBuf,
    state_file: StateFile,
}

/// A repository with what `fill` does to it (given the test's folder and the repository), left open.
fn place(fill: impl FnOnce(&Path, &Path)) -> Place {
    let dir = scratch();
    let state_file = StateFile::at(dir.path().join("config").join("recent.json"));
    let root = repo(dir.path(), "alpha");
    let root = Workspace::open(&GitCli::default(), &root)
        .expect("opens")
        .root;
    fill(dir.path(), &root);
    let mut model = Model::load(git_cli(), Some(state_file.clone()));
    model.open(&root).expect("opens");
    Place {
        dir,
        root,
        state_file,
    }
}

/// What a test takes out of the running interface.
#[derive(Clone, Default)]
struct Seen {
    platform: Rc<RefCell<Option<PlatformWindow>>>,
    model: Rc<RefCell<Option<State<Model>>>>,
}

/// The header alone, over a model the test can read.
struct HeaderAlone {
    state_file: StateFile,
    seen: Seen,
}

impl PartialEq for HeaderAlone {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Component for HeaderAlone {
    fn render(&self) -> impl IntoElement {
        let model = gvade::use_model(&git_cli(), Some(&self.state_file));
        let seen = self.seen.clone();
        use_hook(move || *seen.model.borrow_mut() = Some(model));
        Header
    }
}

struct Window {
    runner: TestingRunner,
    platform: PlatformWindow,
    model: Option<State<Model>>,
}

/// The whole app, or, with `header_only`, [`HeaderAlone`].
fn start(place: &Place, header_only: bool) -> Window {
    let state_file = place.state_file.clone();
    let seen = Seen::default();
    let sink = seen.clone();
    let app = gvade::app(git_cli(), Some(state_file.clone()));
    let wrapped = move || {
        let held = sink.clone();
        use_hook(move || *held.platform.borrow_mut() = Some(Platform::get().current_window()));
        if header_only {
            HeaderAlone {
                state_file: state_file.clone(),
                seen: sink.clone(),
            }
            .into_element()
        } else {
            app().into_element()
        }
    };
    let (mut runner, ()) = TestingRunner::new(wrapped, (1280., 800.).into(), |_| {}, 1.);
    runner.sync_and_update();
    runner.sync_and_update();
    let platform = seen.platform.borrow_mut().take().expect("the platform");
    let model = seen.model.borrow_mut().take();
    Window {
        runner,
        platform,
        model,
    }
}

impl Window {
    fn labels(&self, text: &str) -> usize {
        self.runner
            .find_many(|_, element| {
                Label::try_downcast(element)
                    .filter(|label| label.text == text)
                    .map(|_| ())
            })
            .len()
    }

    /// The centre of the one element named `name` for assistive technology.
    fn named(&self, name: &str) -> Option<(f64, f64)> {
        let found = self.runner.find_many(|node, element| {
            (element.accessibility().builder.label() == Some(name)).then(|| {
                let area = node.layout().area;
                (
                    f64::from((area.min_x() + area.max_x()) / 2.),
                    f64::from((area.min_y() + area.max_y()) / 2.),
                )
            })
        });
        assert!(found.len() <= 1, "{name:?}: {found:?}");
        found.first().copied()
    }

    /// Runs the interface until a label reads `text`, for at most ten seconds.
    fn wait(&mut self, text: &str) {
        let started = Instant::now();
        while self.labels(text) == 0 {
            assert!(
                started.elapsed() < Duration::from_secs(10),
                "timed out waiting for {text:?}"
            );
            self.runner.poll_n(Duration::from_millis(5), 1);
        }
        self.runner.sync_and_update();
    }

    fn settle(&mut self) {
        self.runner
            .poll(Duration::from_millis(5), Duration::from_millis(100));
        self.runner.sync_and_update();
    }

    fn f5(&mut self) {
        self.runner.press_key(Key::Named(NamedKey::F5));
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
fn the_header_shows_the_branch_what_is_ahead_and_behind_and_the_changes() {
    let place = place(|parent, root| {
        let origin = bare(parent, "origin.git");
        let origin = origin.to_str().expect("UTF-8");
        git(root, &["remote", "add", "origin", origin]);
        write(root, "theirs.txt", "theirs\n");
        commit(root, "theirs");
        git(root, &["push", "--quiet", "-u", "origin", "main"]);
        git(root, &["reset", "--quiet", "--hard", "HEAD~1"]);
        commit(root, "mine");
        commit(root, "mine again");
        write(root, "readme.txt", "changed\n");
        write(root, "new.txt", "new\n");
    });
    let mut window = start(&place, true);
    window.wait("2 changes");
    assert_eq!(window.labels("main"), 1);
    assert_eq!(window.labels(&strings::ahead_behind(2, 1)), 1);
    assert!(
        window.named("2 ahead and 1 behind origin/main").is_some(),
        "the counts have no name for a screen reader"
    );
    assert_eq!(window.labels(strings::MERGE_IN_PROGRESS()), 0);

    let model = window.model.expect("the model");
    let requested = move || model.peek().active().expect("open").changes_requested;
    assert!(!requested());
    let at = window.named("2 changes").expect("the button");
    window.runner.move_cursor(at);
    window.runner.click_cursor(at);
    window.settle();
    assert!(requested(), "the button asks for the Changes view");
}

#[test]
fn the_header_says_a_merge_is_in_progress_and_a_head_is_detached() {
    let place = place(|_, root| {
        git(root, &["switch", "--quiet", "-c", "other"]);
        write(root, "readme.txt", "theirs\n");
        commit(root, "theirs");
        git(root, &["switch", "--quiet", "main"]);
        write(root, "readme.txt", "mine\n");
        commit(root, "mine");
        assert!(!try_git(root, &["merge", "other"]).status.success());
    });
    let mut window = start(&place, false);
    window.wait(strings::MERGE_IN_PROGRESS());
    assert_eq!(window.labels("1 change"), 1);

    git(&place.root, &["merge", "--abort"]);
    git(&place.root, &["checkout", "--quiet", "--detach"]);
    let sha = git(&place.root, &["rev-parse", "--short=7", "HEAD"]);
    window.f5();
    window.wait(&format!("detached at {sha}"));
    window.wait("0 changes");
    assert_eq!(window.labels(strings::MERGE_IN_PROGRESS()), 0);
}

#[test]
fn f5_and_the_focus_of_the_window_read_the_git_state_again() {
    let place = place(|_, _| {});
    let mut window = start(&place, false);
    window.wait("0 changes");

    write(&place.root, "one.txt", "one\n");
    window.f5();
    window.wait("1 change");

    window.system_focus(false);
    write(&place.root, "two.txt", "two\n");
    window.system_focus(true);
    window.wait("2 changes");
}

#[cfg(unix)]
#[test]
fn reading_the_state_of_an_untrusted_workspace_runs_no_filter_of_it() {
    let place = place(|parent, root| {
        write(root, ".gitattributes", "*.txt filter=mark\n");
        commit(root, "attributes");
        let marker = parent.join("filter-ran");
        let clean = format!("touch '{}'; cat", marker.display());
        git(root, &["config", "filter.mark.clean", &clean]);
        // Written again as it was: git has to read it to know that nothing changed.
        write(root, "readme.txt", "hello\n");
    });
    let marker = place.dir.path().join("filter-ran");
    let mut window = start(&place, false);
    window.wait("0 changes");
    assert!(!marker.exists(), "the filter ran");

    git(&place.root, &["status", "--porcelain"]);
    assert!(marker.exists(), "the fixture's filter does not run at all");
}
