//! The actions of the Changes tab (T9 done-when 12-13): each button and key on files and hunks, Undo, the wait while
//! a turn runs, and the refresh when a turn ends, on F5 and on window focus, with nothing stale left after it.
#![cfg_attr(not(unix), allow(dead_code, unused_imports))]

#[path = "../../gvade-core/tests/common/mod.rs"]
mod common;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant, SystemTime};

use common::*;
use freya::prelude::*;
use freya_testing::prelude::*;
use gvade::model::Model;
use gvade::sessions::TrustGate;
use gvade::strings;
use gvade::views::session_pane::SessionPane;
use gvade_core::agent::acp::{self, SessionId};
use gvade_core::agent::permission::PermissionPolicy;
use gvade_core::agent::process::ProcessEnd;
use gvade_core::agent::{Agent, AgentError, AgentEvent, Spend};
use gvade_core::git::GitCli;
use gvade_core::session::{LiveSession, SessionRecord, create_session};
use gvade_core::state::StateFile;
use gvade_core::trust::{GitGate, TrustStore};
use gvade_core::workspace::Workspace;
use tempfile::TempDir;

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

/// The twenty lines of `a.txt`, with the first and the last as given: two hunks away from each other.
fn lines(first: &str, last: &str) -> String {
    let middle: String = (2..20).map(|n| format!("line {n}\n")).collect();
    format!("{first}\n{middle}{last}\n")
}

const BASE: (&str, &str) = ("one", "twenty");
const HUNK_1: &str = "pending hunk @@ -1,";
const HUNK_2: &str = "pending hunk @@ -17,";

struct Fixture {
    model: Model,
    workspace: PathBuf,
    worktree: PathBuf,
    events: Sender<AgentEvent>,
    dir: TempDir,
}

/// One live session open in its pane; its worktree has `a.txt` changed in two places and the untracked `new.txt`.
fn fixture(state_file: Option<StateFile>, dir: TempDir) -> Fixture {
    let root = repo(dir.path(), "project");
    write(&root, "a.txt", &lines(BASE.0, BASE.1));
    commit(&root, "a");
    let root = Workspace::open(&GitCli::default(), &root)
        .expect("opens")
        .root;
    let mut model = Model::load(Arc::new(GitCli::default()), state_file);
    model.open(&root).expect("opens");
    while model.has_jobs() {
        for job in model.take_jobs() {
            let outcome = std::thread::spawn(move || job.run()).join().expect("job");
            model.apply(outcome);
        }
    }
    let created = create_session(&GitCli::default(), &root, "work").expect("created");
    write(&created.worktree, "a.txt", &lines("ONE", "TWENTY"));
    write(&created.worktree, "new.txt", "x\n");
    let (events, receiver) = mpsc::channel();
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
    model.set_trust(trusted_gate(dir.path(), &record.workspace_root, &worktree));
    let workspace = record.workspace_root.clone();
    model.add_live_session(record, live);
    model.open_session("one");
    Fixture {
        model,
        workspace,
        worktree,
        events,
        dir,
    }
}

/// A real trust store under `dir` with `workspace` and its session `worktree` trusted: git operations
/// (Q-263) run only through the gate, never with it off.
fn trusted_gate(dir: &Path, workspace: &Path, worktree: &Path) -> TrustGate {
    let store = TrustStore::at(dir.join("config").join("trust.json")).with_home(dir.join("home"));
    if let GitGate::Ask(shown) = store
        .git_gate_with_worktree(workspace, worktree)
        .expect("a gate")
    {
        store.record(&shown).expect("records the trust");
    }
    TrustGate::Store(Arc::new(store))
}

/// A button of the test harness that does to the model what the app does on its own.
fn probe(name: &'static str, mut act: impl FnMut() + 'static) -> Element {
    rect()
        .width(Size::px(80.))
        .height(Size::px(20.))
        .a11y_alt(name)
        .on_press(move |_| act())
        .into_element()
}

struct Pane {
    runner: TestingRunner,
    workspace: PathBuf,
    worktree: PathBuf,
    events: Sender<AgentEvent>,
    _dir: TempDir,
}

fn pane() -> Pane {
    let Fixture {
        model,
        workspace,
        worktree,
        events,
        dir,
    } = fixture(None, scratch());
    let model = std::cell::RefCell::new(Some(model));
    let (mut runner, ()) = TestingRunner::new(
        move || {
            let taken = model.borrow_mut().take();
            let mut shared = use_state(|| taken.expect("the model is taken once"));
            use_provide_context(move || shared);
            rect()
                .expanded()
                .child(
                    rect()
                        .horizontal()
                        .child(probe("probe prompt", move || {
                            shared.write().send_prompt("one", "go");
                        }))
                        .child(probe("probe pump", move || {
                            shared.write().pump_sessions();
                        }))
                        .child(probe("probe refresh", move || shared.write().refresh())),
                )
                .child(SessionPane)
        },
        (1280., 1000.).into(),
        |_| {},
        1.,
    );
    runner.sync_and_update();
    runner.sync_and_update();
    let mut pane = Pane {
        runner,
        workspace,
        worktree,
        events,
        _dir: dir,
    };
    press(
        &mut pane.runner,
        &strings::tab_name(strings::CHANGES_TAB(), false),
    );
    wait(&mut pane.runner, "the changes", |r| shows(r, "+ONE"));
    pane
}

type Point = (f64, f64);

/// The centre of the element whose accessibility label starts with `name`, and whether it is disabled.
fn found(runner: &TestingRunner, name: &str) -> Option<(Point, Point, bool)> {
    runner.find(|node, element| {
        let accessibility = element.accessibility();
        let label = accessibility.builder.label()?;
        label.starts_with(name).then(|| {
            let area = node.layout().area;
            (
                (
                    f64::from((area.min_x() + area.max_x()) / 2.),
                    f64::from((area.min_y() + area.max_y()) / 2.),
                ),
                (f64::from(area.min_x()) + 3., f64::from(area.min_y()) + 2.),
                accessibility.builder.is_disabled(),
            )
        })
    })
}

fn has(runner: &TestingRunner, name: &str) -> bool {
    found(runner, name).is_some()
}

fn disabled(runner: &TestingRunner, name: &str) -> bool {
    found(runner, name)
        .unwrap_or_else(|| panic!("{name:?} missing"))
        .2
}

/// Whether a label holds `part` anywhere in its text.
fn mentions(runner: &TestingRunner, part: &str) -> bool {
    runner
        .find(|_, element| Label::try_downcast(element).filter(|label| label.text.contains(part)))
        .is_some()
}

fn shows(runner: &TestingRunner, text: &str) -> bool {
    runner
        .find(|_, element| Label::try_downcast(element).filter(|label| label.text == text))
        .is_some()
}

fn says(runner: &TestingRunner, start: &str) -> bool {
    runner
        .find(|_, element| {
            Label::try_downcast(element).filter(|label| label.text.starts_with(start))
        })
        .is_some()
}

fn settle(runner: &mut TestingRunner) {
    runner.sync_and_update();
    runner.poll_n(Duration::from_millis(5), 5);
    runner.sync_and_update();
}

fn click(runner: &mut TestingRunner, at: (f64, f64)) {
    runner.move_cursor(at);
    runner.click_cursor(at);
    settle(runner);
}

fn press(runner: &mut TestingRunner, name: &str) {
    wait(runner, name, |r| has(r, name));
    let at = found(runner, name).expect("waited for").0;
    click(runner, at);
}

/// Gives the focus to the file or hunk `name` (a press on its edge, away from its buttons) and types `letter`.
fn key(runner: &mut TestingRunner, name: &str, letter: &str) {
    wait(runner, name, |r| has(r, name));
    let at = found(runner, name).expect("waited for").1;
    click(runner, at);
    runner.press_key(Key::Character(letter.into()));
    settle(runner);
}

fn wait(runner: &mut TestingRunner, what: &str, done: impl Fn(&TestingRunner) -> bool) {
    let started = Instant::now();
    while !done(runner) {
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "timed out waiting for {what}"
        );
        runner.poll_n(Duration::from_millis(5), 1);
        runner.sync_and_update();
    }
}

fn staged(worktree: &Path) -> String {
    git(worktree, &["diff", "--cached"])
}

fn read(worktree: &Path, file: &str) -> Option<String> {
    std::fs::read_to_string(worktree.join(file)).ok()
}

const UNTRACKED_ROW: &str = "new, untracked new.txt";

#[test]
fn the_buttons_of_a_hunk_accept_take_back_and_reject_it_and_undo_brings_it_back() {
    let mut pane = pane();
    let (runner, worktree) = (&mut pane.runner, &pane.worktree);
    assert!(
        disabled(runner, "Take back pending hunk @@ -1,"),
        "nothing to take back"
    );
    assert!(!has(runner, strings::UNDO_REJECT()));

    press(runner, "Accept pending hunk @@ -1,");
    wait(runner, "accepted", |r| {
        has(r, "Take back accepted hunk @@ -1,")
    });
    assert!(staged(worktree).contains("+ONE"));
    assert!(!staged(worktree).contains("+TWENTY"), "only that hunk");

    press(runner, "Take back accepted hunk @@ -1,");
    wait(runner, "taken back", |r| {
        has(r, "Accept pending hunk @@ -1,")
    });
    assert_eq!(staged(worktree), "");

    press(runner, "Reject pending hunk @@ -1,");
    wait(runner, "rejected", |r| {
        has(r, strings::UNDO_REJECT()) && !shows(r, "+ONE")
    });
    assert_eq!(read(worktree, "a.txt"), Some(lines("one", "TWENTY")));

    press(runner, strings::UNDO_REJECT());
    wait(runner, "undone", |r| {
        shows(r, "+ONE") && !has(r, strings::UNDO_REJECT())
    });
    assert_eq!(read(worktree, "a.txt"), Some(lines("ONE", "TWENTY")));
}

#[test]
fn the_keys_act_on_the_focused_hunk() {
    let mut pane = pane();
    let (runner, worktree) = (&mut pane.runner, &pane.worktree);
    key(runner, HUNK_2, "a");
    wait(runner, "accepted", |r| has(r, "accepted hunk @@ -17,"));
    assert!(staged(worktree).contains("+TWENTY"));
    assert!(!staged(worktree).contains("+ONE"));

    key(runner, "accepted hunk @@ -17,", "u");
    wait(runner, "taken back", |r| has(r, HUNK_2));
    assert_eq!(staged(worktree), "");

    key(runner, HUNK_2, "r");
    wait(runner, "rejected", |r| has(r, strings::UNDO_REJECT()));
    assert_eq!(read(worktree, "a.txt"), Some(lines("ONE", "twenty")));
}

#[test]
fn the_buttons_of_a_file_accept_take_back_and_reject_it() {
    let mut pane = pane();
    let (runner, worktree) = (&mut pane.runner, &pane.worktree);
    press(runner, "Accept a.txt");
    wait(runner, "accepted", |r| has(r, "accepted hunk @@ -17,"));
    assert!(staged(worktree).contains("+ONE") && staged(worktree).contains("+TWENTY"));
    assert!(
        disabled(runner, "Reject a.txt"),
        "accepted is taken back first"
    );

    press(runner, "Take back a.txt");
    wait(runner, "taken back", |r| has(r, HUNK_2));
    assert_eq!(staged(worktree), "");

    press(runner, "Reject a.txt");
    wait(runner, "rejected", |r| {
        has(r, strings::UNDO_REJECT()) && !shows(r, "a.txt")
    });
    assert_eq!(read(worktree, "a.txt"), Some(lines(BASE.0, BASE.1)));
}

#[test]
fn the_keys_act_on_the_focused_file_and_an_untracked_one_is_whole() {
    let mut pane = pane();
    let (runner, worktree) = (&mut pane.runner, &pane.worktree);
    key(runner, UNTRACKED_ROW, "a");
    wait(runner, "accepted", |r| has(r, "added new.txt"));
    assert!(staged(worktree).contains("new.txt"));

    key(runner, "added new.txt", "u");
    wait(runner, "taken back", |r| has(r, UNTRACKED_ROW));
    assert_eq!(staged(worktree), "");
    assert!(
        !has(runner, "Accept pending hunk"),
        "an untracked file has no hunk actions"
    );
    assert!(has(runner, "Accept new.txt") && disabled(runner, "Take back new.txt"));

    key(runner, UNTRACKED_ROW, "r");
    wait(runner, "rejected", |r| {
        has(r, strings::UNDO_REJECT()) && !has(r, UNTRACKED_ROW)
    });
    assert_eq!(read(worktree, "new.txt"), None);
    press(runner, strings::UNDO_REJECT());
    wait(runner, "undone", |r| has(r, UNTRACKED_ROW));
    assert_eq!(read(worktree, "new.txt").as_deref(), Some("x\n"));
}

fn turn_ended() -> AgentEvent {
    AgentEvent::TurnEnded {
        stop_reason: acp::StopReason::EndTurn,
        spend: Spend::default(),
    }
}

#[test]
fn while_a_turn_runs_nothing_is_acted_on_and_its_end_reads_the_changes_again() {
    let mut pane = pane();
    let (runner, worktree) = (&mut pane.runner, &pane.worktree);
    key(runner, UNTRACKED_ROW, "r");
    wait(runner, "rejected", |r| {
        has(r, strings::UNDO_REJECT()) && has(r, "Accept a.txt")
    });
    assert!(!shows(runner, strings::CHANGES_BLOCKED()));

    press(runner, "probe prompt");
    wait(runner, "the reason", |r| {
        shows(r, strings::CHANGES_BLOCKED())
    });
    for name in [
        "Accept a.txt",
        "Reject a.txt",
        "Accept pending hunk @@ -1,",
        "Reject pending hunk @@ -1,",
        strings::UNDO_REJECT(),
    ] {
        assert!(disabled(runner, name), "{name} while the turn runs");
    }
    press(runner, "Accept a.txt");
    press(runner, strings::UNDO_REJECT());
    key(runner, HUNK_1, "a");
    key(runner, HUNK_1, "r");
    runner.poll_n(Duration::from_millis(20), 10);
    assert_eq!(staged(worktree), "");
    assert_eq!(read(worktree, "a.txt"), Some(lines("ONE", "TWENTY")));
    assert_eq!(read(worktree, "new.txt"), None);

    write(worktree, "from-the-agent.txt", "y\n");
    pane.events.send(turn_ended()).expect("sent");
    press(runner, "probe pump");
    wait(runner, "the changes of the turn", |r| {
        has(r, "new, untracked from-the-agent.txt") && !shows(r, strings::CHANGES_BLOCKED())
    });
    assert!(!disabled(runner, "Accept a.txt") && !disabled(runner, strings::UNDO_REJECT()));
}

#[test]
fn a_refresh_leaves_no_stale_selection() {
    let mut pane = pane();
    let (runner, worktree) = (&mut pane.runner, &pane.worktree);
    press(runner, UNTRACKED_ROW);
    wait(runner, "the second file", |r| has(r, "Accept new.txt"));

    write(worktree, "0-before.txt", "z\n");
    press(runner, "probe refresh");
    wait(runner, "the list", |r| {
        has(r, "new, untracked 0-before.txt")
    });
    assert!(
        has(runner, "Accept new.txt"),
        "the same file, not the same place"
    );

    std::fs::remove_file(worktree.join("new.txt")).expect("removed");
    std::fs::remove_file(worktree.join("0-before.txt")).expect("removed");
    press(runner, "probe refresh");
    wait(runner, "the first file", |r| has(r, "Accept a.txt"));
    assert!(!has(runner, "Accept new.txt"));
}

#[test]
fn an_action_on_changes_that_moved_does_nothing_and_reads_them_again() {
    let mut pane = pane();
    let (runner, worktree) = (&mut pane.runner, &pane.worktree);
    write(worktree, "a.txt", &lines("UNO", "TWENTY"));
    press(runner, "Accept a.txt");
    wait(runner, "read again", |r| shows(r, "+UNO"));
    assert_eq!(staged(worktree), "");
    assert!(!says(runner, "Not done"));
}

#[test]
fn an_action_that_fails_says_why() {
    let mut pane = pane();
    let (runner, worktree) = (&mut pane.runner, &pane.worktree);
    let lock = git(
        worktree,
        &[
            "rev-parse",
            "--path-format=absolute",
            "--git-path",
            "index.lock",
        ],
    );
    std::fs::write(&lock, "").expect("locked");
    press(runner, "Accept a.txt");
    wait(runner, "the error", |r| says(r, "Not done: "));
    assert!(has(runner, HUNK_1), "the changes stay on screen");
}

#[test]
fn an_action_after_a_trusted_file_changed_is_refused_with_why() {
    let mut pane = pane();
    let (runner, worktree) = (&mut pane.runner, &pane.worktree);
    // A workflow file appears in the session worktree after the trust was given (Q-284).
    write(worktree, ".claude/gw/scripts/check.sh", "true\n");
    press(runner, "Accept a.txt");
    wait(runner, "the refusal", |r| says(r, "Not done: "));
    assert!(
        mentions(runner, "//worktree/.claude/gw/scripts (new)"),
        "the gate's reason is shown"
    );
    assert_eq!(staged(worktree), "", "git never ran");
}

#[test]
fn a_commit_after_a_trusted_file_changed_is_refused() {
    let mut pane = pane();
    workflow_task(&pane.worktree, "T9");
    let (runner, worktree) = (&mut pane.runner, &pane.worktree);
    let before = last_message(worktree);
    press(runner, "probe refresh");
    wait(runner, "the prefill", |r| typed(r) == "T9: ");
    // Accepting is refused too, so the file is staged by hand: only the commit's own gate stops it.
    git(worktree, &["add", "a.txt"]);
    press(runner, "probe refresh");
    wait(runner, "accepted", |r| {
        shows(r, &strings::accepted_files(1))
    });
    write_message(runner, "box");
    press(runner, strings::COMMIT_NAME());
    wait(runner, "the refusal", |r| {
        mentions(r, "//worktree/.claude/gw.json (new)")
    });
    assert_eq!(last_message(worktree), before, "nothing committed");
}

#[test]
fn undo_is_gone_once_the_session_ends() {
    let mut pane = pane();
    let runner = &mut pane.runner;
    key(runner, UNTRACKED_ROW, "r");
    wait(runner, "rejected", |r| has(r, strings::UNDO_REJECT()));
    pane.events
        .send(AgentEvent::Ended(ProcessEnd {
            status: None,
            killed: false,
            stderr_tail: String::new(),
            write_failed: None,
        }))
        .expect("sent");
    press(runner, "probe pump");
    wait(runner, "no undo", |r| !has(r, strings::UNDO_REJECT()));
}

/// The whole app on a saved session, its Changes tab open, with the window of the system.
fn app() -> (TestingRunner, PlatformWindow, PathBuf, TempDir) {
    let dir = scratch();
    let state_file = StateFile::at(dir.path().join("state.json"));
    let Fixture { worktree, dir, .. } = fixture(Some(state_file.clone()), dir);
    let seen = std::rc::Rc::new(std::cell::RefCell::new(None));
    let sink = seen.clone();
    let root = move || {
        let sink = sink.clone();
        use_hook(move || *sink.borrow_mut() = Some(Platform::get().current_window()));
        gvade::app(Arc::new(GitCli::default()), Some(state_file.clone()))()
    };
    let (mut runner, ()) = TestingRunner::new(root, (1280., 1000.).into(), |_| {}, 1.);
    runner.sync_and_update();
    runner.sync_and_update();
    let platform = seen.borrow_mut().take().expect("the window");
    wait(&mut runner, "the session", |r| shows(r, "work"));
    let line = runner
        .find(|node, element| {
            let area = node.layout().area;
            Label::try_downcast(element)
                .filter(|label| label.text == "work")
                .map(|_| {
                    (
                        f64::from((area.min_x() + area.max_x()) / 2.),
                        f64::from((area.min_y() + area.max_y()) / 2.),
                    )
                })
        })
        .expect("the session line");
    click(&mut runner, line);
    press(
        &mut runner,
        &strings::tab_name(strings::CHANGES_TAB(), false),
    );
    wait(&mut runner, "the changes", |r| shows(r, "+ONE"));
    (runner, platform, worktree, dir)
}

#[test]
fn f5_and_the_focus_of_the_window_read_the_changes_again() {
    let (mut runner, platform, worktree, _dir) = app();

    write(&worktree, "after-f5.txt", "y\n");
    settle(&mut runner);
    assert!(!has(&runner, "new, untracked after-f5.txt"), "no watcher");
    runner.press_key(Key::Named(NamedKey::F5));
    wait(&mut runner, "after F5", |r| {
        has(r, "new, untracked after-f5.txt")
    });

    write(&worktree, "after-focus.txt", "y\n");
    let mut focused = platform.is_app_focused;
    focused.set_if_modified(false);
    settle(&mut runner);
    assert!(!has(&runner, "new, untracked after-focus.txt"));
    focused.set_if_modified(true);
    wait(&mut runner, "after the focus", |r| {
        has(r, "new, untracked after-focus.txt")
    });
}

/// What the commit box holds, read from its field; the placeholder when it is empty.
fn typed(runner: &TestingRunner) -> String {
    let area = runner
        .find(|node, element| {
            let accessibility = element.accessibility();
            let label = accessibility.builder.label()?;
            (label == strings::COMMIT_MESSAGE()).then(|| node.layout().area)
        })
        .expect("the commit box");
    runner
        .find(|node, element| {
            let paragraph = Paragraph::try_downcast(element)?;
            let at = node.layout().area;
            (at.min_y() >= area.min_y() && at.max_y() <= area.max_y()).then(|| {
                paragraph
                    .spans
                    .iter()
                    .map(|span| span.text.to_string())
                    .collect()
            })
        })
        .expect("its text")
}

/// Puts the focus in the commit box, after what it holds.
fn focus_message(runner: &mut TestingRunner) {
    wait(runner, "the commit box", |r| {
        has(r, strings::COMMIT_MESSAGE())
    });
    let (centre, ..) = found(runner, strings::COMMIT_MESSAGE()).expect("waited for");
    click(runner, centre);
    runner.press_key(Key::Named(NamedKey::End));
    settle(runner);
}

fn write_message(runner: &mut TestingRunner, words: &str) {
    focus_message(runner);
    runner.write_text(words);
    settle(runner);
    settle(runner);
}

/// A `commit-msg` hook for the fixture's repository.
fn commit_hook(pane: &Pane, script: &str) {
    let hooks = pane._dir.path().join("hooks");
    std::fs::create_dir_all(&hooks).expect("the hooks folder");
    let path = hooks.join("commit-msg");
    std::fs::write(&path, script).expect("the hook");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
            .expect("an executable hook");
        exec_ready(&path);
    }
    let folder = hooks.to_str().expect("utf-8");
    git(&pane.worktree, &["config", "core.hooksPath", folder]);
}

/// Makes the worktree a workflow repo with `task` in progress.
fn workflow_task(worktree: &Path, task: &str) {
    write(
        worktree,
        ".claude/gw.json",
        "{\"log\": \"docs/handoff.md\"}\n",
    );
    write(
        worktree,
        "docs/handoff.md",
        &format!(
            "# Log\n\n## Current state\n\n| Field | Value |\n|---|---|\n| **Phase / task** | In progress: {task} |\n"
        ),
    );
}

fn last_message(worktree: &Path) -> String {
    git(worktree, &["log", "-1", "--format=%B"])
        .trim()
        .to_owned()
}

fn accept_a(runner: &mut TestingRunner) {
    press(runner, "modified a.txt");
    press(runner, "Accept a.txt");
    wait(runner, "accepted", |r| {
        shows(r, &strings::accepted_files(1))
    });
}

#[test]
fn the_commit_box_commits_the_accepted_files_and_prefills_again() {
    let mut pane = pane();
    workflow_task(&pane.worktree, "T9");
    // The workflow files are on the trust list (Q-284): the person trusts the changed list again.
    trusted_gate(pane._dir.path(), &pane.workspace, &pane.worktree);
    let (runner, worktree) = (&mut pane.runner, &pane.worktree);
    press(runner, "probe refresh");
    wait(runner, "the prefill", |r| typed(r) == "T9: ");
    assert!(shows(runner, &strings::accepted_files(0)));
    assert!(shows(runner, strings::COMMIT_NOTHING()));
    assert!(disabled(runner, strings::COMMIT_NAME()), "nothing accepted");

    accept_a(runner);
    assert!(!disabled(runner, strings::COMMIT_NAME()));
    write_message(runner, "box");
    assert_eq!(typed(runner), "T9: box");
    press(runner, strings::COMMIT_NAME());
    wait(runner, "committed and prefilled again", |r| {
        shows(r, &strings::accepted_files(0)) && typed(r) == "T9: "
    });
    assert_eq!(last_message(worktree), "T9: box");
    assert!(disabled(runner, strings::COMMIT_NAME()));
}

#[test]
fn the_keys_of_the_changes_do_nothing_while_typing_in_the_box() {
    let mut pane = pane();
    let (runner, worktree) = (&mut pane.runner, &pane.worktree);
    key(runner, UNTRACKED_ROW, "z");
    focus_message(runner);
    for letter in ["a", "u", "r"] {
        runner.write_text(letter);
        settle(runner);
    }
    runner.poll_n(Duration::from_millis(20), 10);
    assert_eq!(typed(runner), "aur");
    assert_eq!(staged(worktree), "");
    assert_eq!(read(worktree, "new.txt"), Some("x\n".to_owned()));
}

#[test]
fn a_refresh_keeps_a_message_the_person_edited() {
    let mut pane = pane();
    let (runner, worktree) = (&mut pane.runner, &pane.worktree);
    write_message(runner, "mine");
    workflow_task(worktree, "T9");
    press(runner, "probe refresh");
    wait(runner, "read again", |r| {
        has(r, "new, untracked docs/handoff.md")
    });
    settle(runner);
    assert_eq!(typed(runner), "mine");
}

#[test]
fn a_refused_commit_shows_the_hook_output_and_keeps_the_message() {
    let mut pane = pane();
    commit_hook(
        &pane,
        "#!/bin/sh\ni=0\nwhile [ $i -lt 2000 ]; do echo \"line $i of the hook\"; i=$((i+1)); done\necho no way\nexit 1\n",
    );
    let (runner, worktree) = (&mut pane.runner, &pane.worktree);
    accept_a(runner);
    assert!(shows(runner, strings::COMMIT_BLANK()));
    assert!(disabled(runner, strings::COMMIT_NAME()), "no message");
    write_message(runner, "kept");
    press(runner, strings::COMMIT_NAME());
    wait(runner, "the output", |r| has(r, strings::COMMIT_OUTPUT()));
    assert!(says(runner, strings::OUTPUT_CUT()), "cut from the start");
    assert!(
        runner
            .find(|_, element| Label::try_downcast(element)
                .filter(|label| label.text.ends_with("no way")))
            .is_some()
    );
    assert_eq!(typed(runner), "kept");
    assert_eq!(last_message(worktree), "a");
    assert!(
        !disabled(runner, strings::COMMIT_NAME()),
        "it can be tried again"
    );
}

#[test]
fn while_a_commit_runs_nothing_else_is_acted_on_and_it_lands_when_the_tab_is_left() {
    let mut pane = pane();
    let go = pane._dir.path().join("go");
    let runs = pane._dir.path().join("runs");
    commit_hook(
        &pane,
        &format!(
            "#!/bin/sh\n[ -n \"$1\" ] || exit 0\necho x >> '{}'\ni=0\nwhile [ ! -e '{}' ] && [ $i -lt 600 ]; do sleep 0.05; i=$((i+1)); done\n",
            runs.display(),
            go.display()
        ),
    );
    let (runner, worktree) = (&mut pane.runner, &pane.worktree);
    accept_a(runner);
    write_message(runner, "slow");
    press(runner, strings::COMMIT_NAME());
    wait(runner, "running", |r| shows(r, strings::COMMITTING()));
    for name in [strings::COMMIT_NAME(), "Take back a.txt", "Accept new.txt"] {
        if has(runner, name) {
            assert!(disabled(runner, name), "{name} while the commit runs");
        }
    }
    assert!(disabled(runner, "Take back a.txt"));
    press(runner, strings::COMMIT_NAME());
    press(runner, "Take back a.txt");
    focus_message(runner);
    runner.press_key(Key::Named(NamedKey::Enter));
    settle(runner);

    press(runner, &strings::tab_name(strings::TRANSCRIPT_TAB(), false));
    std::fs::write(&go, "").expect("let it go");
    let started = Instant::now();
    while last_message(worktree) != "slow" {
        assert!(started.elapsed() < Duration::from_secs(10), "not committed");
        runner.poll_n(Duration::from_millis(5), 1);
    }
    runner.poll_n(Duration::from_millis(20), 10);
    press(runner, &strings::tab_name(strings::CHANGES_TAB(), false));
    wait(runner, "an empty box", |r| {
        shows(r, &strings::accepted_files(0)) && typed(r) == strings::COMMIT_MESSAGE()
    });
    assert_eq!(std::fs::read_to_string(&runs).expect("ran"), "x\n", "once");
}

#[test]
fn a_running_turn_disables_the_commit() {
    let mut pane = pane();
    let runner = &mut pane.runner;
    accept_a(runner);
    write_message(runner, "waits");
    press(runner, "probe prompt");
    wait(runner, "the reason", |r| {
        shows(r, strings::CHANGES_BLOCKED())
    });
    assert!(disabled(runner, strings::COMMIT_NAME()));
}
