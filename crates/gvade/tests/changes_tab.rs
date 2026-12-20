//! The Changes tab of the session pane (T9 done-when 10-11): headless at the smallest window (stacked) and at the
//! design size (side by side), over a temp repo with a modified file, a binary file, a too-large file and a session
//! commit; then mounted in the session pane, where the tab is offered only while the worktree exists.

#[path = "../../gvade-core/tests/common/mod.rs"]
mod common;

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant, SystemTime};

use common::*;
use freya::prelude::*;
use freya_testing::prelude::*;
use gvade::model::{ChangeKind, Model};
use gvade::strings;
use gvade::views::changes::ChangesView;
use gvade::views::cleanup::CleanupView;
use gvade::views::session_pane::SessionPane;
use gvade_core::agent::acp::SessionId;
use gvade_core::agent::permission::PermissionPolicy;
use gvade_core::agent::{Agent, AgentError, AgentEvent};
use gvade_core::changes::{self, Changes};
use gvade_core::git::{GitCli, Trust};
use gvade_core::session::{LiveSession, SessionRecord, SessionState, create_session};
use gvade_core::state::{AppState, StateFile};
use gvade_core::tokens::{OSCURO, Rgba};
use gvade_core::workspace::Workspace;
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
    let changes =
        changes::read(&GitCli::default(), &root, &base, None, Trust::Trusted).expect("read");
    (dir, root, changes)
}

fn window(root: &Path, changes: Changes, (width, height): (f32, f32)) -> TestingRunner {
    let (root, changes) = (root.to_path_buf(), Rc::new(changes));
    let app = move || {
        ChangesView {
            worktree: root.clone(),
            changes: changes.clone(),
            controls: None,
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
    let list = region(&runner, strings::CHANGED_FILES());
    let diff = region(&runner, strings::DIFF());

    // The list: status letter, path and counts, and the session commit folded under the uncommitted changes.
    assert!(shows(&runner, strings::UNCOMMITTED_CHANGES()));
    assert!(shows(&runner, "M") && shows(&runner, "a.txt") && shows(&runner, "+1 -1"));
    assert!(shows(&runner, "?") && shows(&runner, "bin.dat") && shows(&runner, "big.txt"));
    assert!(shows(&runner, strings::SESSION_COMMITS()));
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
    let button = format!("{} big.txt", strings::SHOW_ANYWAY());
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

/// The label `text` drawn in `ink`.
fn shows_in(runner: &TestingRunner, text: &str, ink: Rgba) -> bool {
    let ink: Color = Color::from_argb(ink.a, ink.r, ink.g, ink.b);
    runner
        .find(|_, element| {
            Label::try_downcast(element).filter(|label| {
                label.text == text && label.text_style_data.color == Some(ink.into())
            })
        })
        .is_some()
}

#[test]
fn a_staged_hunk_is_marked_accepted_and_the_lines_have_their_colours() {
    let dir = scratch();
    let root = repo(dir.path(), "project");
    write(&root, "a.txt", "old\nsame\n");
    commit(&root, "a");
    let base = git(&root, &["rev-parse", "HEAD"]).trim().to_owned();
    write(&root, "a.txt", "new\nsame\n");
    git(&root, &["add", "a.txt"]);
    let changes =
        changes::read(&GitCli::default(), &root, &base, None, Trust::Trusted).expect("read");
    let runner = window(&root, changes, (1280., 800.));
    assert!(
        shows_in(&runner, "@@ -1,2 +1,2 @@", OSCURO.tinta_2),
        "header"
    );
    assert!(
        shows_in(&runner, strings::HUNK_ACCEPTED(), OSCURO.tinta),
        "accepted mark"
    );
    assert!(shows_in(&runner, "+new", OSCURO.estado.hecho), "added");
    assert!(shows_in(&runner, "-old", OSCURO.peligro), "removed");
    assert!(shows_in(&runner, " same", OSCURO.tinta), "context");
}

struct Fake;

impl Agent for Fake {
    fn start_session(
        &mut self,
        _: &Path,
        _: Arc<dyn PermissionPolicy>,
    ) -> Result<Receiver<AgentEvent>, AgentError> {
        Err(AgentError::AlreadyStarted)
    }
    fn session_id(&self) -> Option<SessionId> {
        None
    }
    fn prompt(&mut self, _: &str) -> Result<(), AgentError> {
        Ok(())
    }
    fn cancel(&mut self) -> Result<(), AgentError> {
        Ok(())
    }
    fn close(&mut self) -> Result<(), AgentError> {
        Ok(())
    }
}

/// A model with one live session open in its pane, whose worktree has an uncommitted change, and that worktree.
fn opened_session() -> (Model, PathBuf, TempDir) {
    let dir = scratch();
    let root = repo(dir.path(), "project");
    let root = Workspace::open(&GitCli::default(), &root)
        .expect("opens")
        .root;
    let mut model = Model::load(Arc::new(GitCli::default()), None);
    model.open(&root).expect("opens");
    while model.has_jobs() {
        for job in model.take_jobs() {
            let outcome = std::thread::spawn(move || job.run()).join().expect("job");
            model.apply(outcome);
        }
    }
    let created = create_session(&GitCli::default(), &root, "work").expect("created");
    write(&created.worktree, "only-here.txt", "x\n");
    let (_sender, receiver) = mpsc::channel();
    let live = LiveSession::new("one", &root, &created.worktree, Box::new(Fake), receiver);
    let worktree = created.worktree.clone();
    let record = SessionRecord {
        id: "one".to_owned(),
        name: "work".to_owned(),
        agent: "fake".to_owned(),
        workspace_root: root,
        worktree: created.worktree,
        branch: created.branch,
        base_commit: created.base_commit,
        base_branch: created.base_branch,
        created: SystemTime::now(),
        ended: None,
        state: None,
        agent_session_id: None,
    };
    model.add_live_session(record, live);
    model.open_session("one");
    (model, worktree, dir)
}

fn pane(model: Model) -> TestingRunner {
    let model = std::cell::RefCell::new(Some(model));
    let (mut runner, ()) = TestingRunner::new(
        move || {
            let taken = model.borrow_mut().take();
            let shared = use_state(|| taken.expect("the model is taken once"));
            use_provide_context(move || shared);
            rect().expanded().child(SessionPane)
        },
        (1280., 800.).into(),
        |_| {},
        1.,
    );
    runner.sync_and_update();
    runner.sync_and_update();
    runner
}

#[test]
fn the_pane_offers_the_changes_tab_and_switches_to_it_and_back() {
    let (model, _worktree, _dir) = opened_session();
    let mut runner = pane(model);
    let changes_tab = strings::tab_name(strings::CHANGES_TAB(), false);
    assert!(bounds(&runner, &strings::tab_name(strings::TRANSCRIPT_TAB(), true)).is_some());
    assert!(bounds(&runner, &changes_tab).is_some());
    press(&mut runner, &changes_tab);
    assert!(bounds(&runner, &strings::tab_name(strings::CHANGES_TAB(), true)).is_some());
    wait(
        &mut runner,
        "the changes read off the UI thread",
        |runner| shows(runner, "only-here.txt"),
    );
    press(
        &mut runner,
        &strings::tab_name(strings::TRANSCRIPT_TAB(), false),
    );
    assert!(!shows(&runner, "only-here.txt"), "the transcript is back");
    assert!(bounds(&runner, &strings::tab_name(strings::TRANSCRIPT_TAB(), true)).is_some());
}

#[test]
fn without_its_worktree_the_session_has_no_changes_tab() {
    let (model, worktree, _dir) = opened_session();
    std::fs::remove_dir_all(&worktree).expect("removed");
    let runner = pane(model);
    assert!(
        bounds(&runner, strings::SESSION_PANE()).is_some(),
        "the pane is there"
    );
    assert!(bounds(&runner, &strings::tab_name(strings::CHANGES_TAB(), false)).is_none());
    assert!(bounds(&runner, &strings::tab_name(strings::TRANSCRIPT_TAB(), true)).is_none());
}

#[test]
fn leaving_the_tab_while_it_reads_does_not_crash() {
    let (model, _worktree, _dir) = opened_session();
    let mut runner = pane(model);
    press(
        &mut runner,
        &strings::tab_name(strings::CHANGES_TAB(), false),
    );
    assert!(shows(&runner, strings::CHANGES_LOADING()), "still reading");
    press(
        &mut runner,
        &strings::tab_name(strings::TRANSCRIPT_TAB(), false),
    );
    // The read ends after the tab is gone: its result must find nothing to write, not a dropped state.
    std::thread::sleep(Duration::from_millis(1500));
    runner.poll_n(Duration::from_millis(5), 20);
    runner.sync_and_update();
    assert!(bounds(&runner, &strings::tab_name(strings::TRANSCRIPT_TAB(), true)).is_some());
}

fn settle(model: &mut Model) {
    while model.has_jobs() {
        for job in model.take_jobs() {
            let outcome = std::thread::spawn(move || job.run()).join().expect("job");
            model.apply(outcome);
        }
    }
}

/// A model with the cleanup view open over ended sessions `names`, each with an untracked file; those in `gone` have
/// lost their worktree.
fn cleanup_open(names: &[&str], gone: &[&str]) -> (Model, TempDir) {
    let dir = scratch();
    let root = repo(dir.path(), "project");
    let root = Workspace::open(&GitCli::default(), &root)
        .expect("opens")
        .root;
    let mut state = AppState::default();
    for name in names {
        let created = create_session(&GitCli::default(), &root, name).expect("created");
        write(&created.worktree, "only-here.txt", "x\n");
        if gone.contains(name) {
            std::fs::remove_dir_all(&created.worktree).expect("removed");
        }
        state.add_session(SessionRecord {
            id: format!("id-{name}"),
            name: (*name).to_owned(),
            agent: "fake".to_owned(),
            workspace_root: root.clone(),
            worktree: created.worktree,
            branch: created.branch,
            base_commit: created.base_commit,
            base_branch: created.base_branch,
            created: SystemTime::UNIX_EPOCH,
            ended: Some(SystemTime::UNIX_EPOCH),
            state: Some(SessionState::Ended),
            agent_session_id: None,
        });
    }
    let file = StateFile::at(dir.path().join("state.json"));
    file.save(&state).expect("saved");
    let mut model = Model::load(Arc::new(GitCli::default()), Some(file));
    model.open(&root).expect("opens");
    settle(&mut model);
    model.open_cleanup(&root);
    settle(&mut model);
    (model, dir)
}

/// The session pane with the cleanup view over it while it is open, as the app mounts them.
fn pane_under_cleanup(model: Model) -> TestingRunner {
    let model = std::cell::RefCell::new(Some(model));
    let (mut runner, ()) = TestingRunner::new(
        move || {
            let taken = model.borrow_mut().take();
            let shared = use_state(|| taken.expect("the model is taken once"));
            use_provide_context(move || shared);
            let mut ending = shared;
            rect()
                .expanded()
                // F8 ends the job on the changes of "work"; a key, as the cleanup view covers the window.
                .on_global_key_down(move |event: Event<KeyboardEventData>| {
                    // F9 ends a commit that failed.
                    let failed = event.key == Key::Named(NamedKey::F9);
                    if event.key != Key::Named(NamedKey::F8) && !failed {
                        return;
                    }
                    let mut model = ending.write();
                    if failed {
                        model.finish_commit("id-work", Err("the hook said no".to_owned()));
                    } else if model.commit_box("id-work").committing {
                        model.finish_commit("id-work", Ok(()));
                    } else {
                        model.finish_change("id-work", ChangeKind::Other, Ok(()));
                    }
                })
                .child(SessionPane)
                .maybe_child(shared.read().cleanup().is_some().then_some(CleanupView))
        },
        (1280., 800.).into(),
        |_| {},
        1.,
    );
    runner.sync_and_update();
    runner.sync_and_update();
    runner
}

#[test]
fn the_cleanup_view_opens_a_session_on_its_changes() {
    let (model, _dir) = cleanup_open(&["work"], &[]);
    let mut runner = pane_under_cleanup(model);
    press(&mut runner, &strings::cleanup_changes_named("work"));
    runner.sync_and_update();
    assert!(
        bounds(&runner, strings::CLEANUP_DIALOG()).is_none(),
        "the cleanup view closed"
    );
    assert!(bounds(&runner, &strings::tab_name(strings::CHANGES_TAB(), true)).is_some());
    wait(&mut runner, "the changes of the session", |runner| {
        shows(runner, "only-here.txt")
    });
    // The tabs work as before.
    press(
        &mut runner,
        &strings::tab_name(strings::TRANSCRIPT_TAB(), false),
    );
    assert!(!shows(&runner, "only-here.txt"), "the transcript is back");
    assert!(bounds(&runner, &strings::tab_name(strings::TRANSCRIPT_TAB(), true)).is_some());
}

#[test]
fn a_session_without_its_worktree_gets_no_changes_control_in_the_cleanup_view() {
    let (model, _dir) = cleanup_open(&["kept", "lost"], &["lost"]);
    let runner = pane_under_cleanup(model);
    assert!(bounds(&runner, &strings::cleanup_remove_named("lost")).is_some());
    assert!(bounds(&runner, &strings::cleanup_changes_named("kept")).is_some());
    assert!(bounds(&runner, &strings::cleanup_changes_named("lost")).is_none());
}

fn disabled(runner: &TestingRunner, name: &str) -> bool {
    runner
        .find(|_, element| {
            let accessibility = element.accessibility();
            let label = accessibility.builder.label()?;
            (label == name).then(|| accessibility.builder.is_disabled())
        })
        .unwrap_or_else(|| panic!("{name:?} missing"))
}

fn end_the_job(runner: &mut TestingRunner, failed: bool) {
    let key = if failed { NamedKey::F9 } else { NamedKey::F8 };
    runner.press_key(Key::Named(key));
    runner.sync_and_update();
    runner.sync_and_update();
}

#[test]
fn remove_and_forget_are_off_while_the_session_is_worked_on_and_say_why() {
    // (a commit and not an action, the worktree is gone, the job fails)
    for (commit_job, gone, failed) in [
        (false, false, false),
        (true, false, false),
        (false, true, false),
        (true, false, true),
        (true, true, true),
    ] {
        let lost: &[&str] = if gone { &["work"] } else { &[] };
        let (mut model, _dir) = cleanup_open(&["work", "other"], lost);
        if commit_job {
            model.set_commit_message("id-work", "words".to_owned());
            model.begin_commit("id-work").expect("claimed");
        } else {
            model.begin_change("id-work").expect("claimed");
        }
        let mut runner = pane_under_cleanup(model);
        let why = strings::cleanup_busy("work");
        assert!(shows(&runner, &why), "commit {commit_job}");
        assert!(!shows(&runner, &strings::cleanup_busy("other")));
        assert!(disabled(
            &runner,
            &strings::cleanup_remove_busy_named("work")
        ));
        assert!(!disabled(&runner, &strings::cleanup_remove_named("other")));
        if gone {
            assert!(disabled(
                &runner,
                &strings::cleanup_forget_busy_named("work")
            ));
        }
        end_the_job(&mut runner, failed);
        assert!(!shows(&runner, &why), "commit {commit_job}");
        assert!(!disabled(&runner, &strings::cleanup_remove_named("work")));
        if gone {
            assert!(!disabled(&runner, &strings::cleanup_forget_named("work")));
        }
    }
}

#[test]
fn remove_anyway_is_off_while_the_session_is_worked_on_and_says_why() {
    let (mut model, _dir) = cleanup_open(&["work"], &[]);
    model.remove_session("id-work");
    settle(&mut model);
    assert!(model.cleanup().expect("open").confirm.is_some());
    model.begin_change("id-work").expect("claimed");
    let mut runner = pane_under_cleanup(model);
    assert!(shows(&runner, &strings::cleanup_busy("work")));
    assert!(disabled(
        &runner,
        &strings::cleanup_force_busy_named("work")
    ));
    end_the_job(&mut runner, false);
    assert!(!shows(&runner, &strings::cleanup_busy("work")));
    assert!(!disabled(&runner, strings::CLEANUP_FORCE()));
}

#[test]
fn the_changes_tab_waits_and_says_why_while_the_worktree_is_being_removed() {
    let (mut model, _dir) = cleanup_open(&["work"], &[]);
    let worktree = model
        .state()
        .session("id-work")
        .expect("record")
        .worktree
        .clone();
    git(&worktree, &["add", "only-here.txt"]);
    model.set_commit_message("id-work", "words".to_owned());
    // Remove, Esc, then that session's Changes tab, before git answers.
    model.remove_session("id-work");
    model.escape_cleanup();
    model.open_session("id-work");
    let jobs = model.take_jobs();
    let answers: Vec<_> = jobs.into_iter().map(|job| job.run()).collect();
    let answers = Rc::new(std::cell::RefCell::new(answers));
    let model = std::cell::RefCell::new(Some(model));
    let (mut runner, ()) = TestingRunner::new(
        move || {
            let taken = model.borrow_mut().take();
            let mut shared = use_state(|| taken.expect("the model is taken once"));
            use_provide_context(move || shared);
            let pending = answers.clone();
            rect()
                .expanded()
                // F8 lets the removal answer.
                .on_global_key_down(move |event: Event<KeyboardEventData>| {
                    if event.key == Key::Named(NamedKey::F8) {
                        for answer in pending.borrow_mut().drain(..) {
                            shared.write().apply(answer);
                        }
                    }
                })
                .child(SessionPane)
        },
        (1280., 1000.).into(),
        |_| {},
        1.,
    );
    runner.sync_and_update();
    runner.sync_and_update();
    press(
        &mut runner,
        &strings::tab_name(strings::CHANGES_TAB(), false),
    );
    wait(&mut runner, "the changes of the session", |runner| {
        shows(runner, "only-here.txt")
    });
    assert!(shows(&runner, strings::CHANGES_REMOVING()));
    assert!(bounds(&runner, strings::CHANGES_REMOVING()).is_some());
    assert!(disabled(&runner, strings::COMMIT_NAME()));
    end_the_job(&mut runner, false);
    assert!(!shows(&runner, strings::CHANGES_REMOVING()));
    assert!(!disabled(&runner, strings::COMMIT_NAME()));
}
