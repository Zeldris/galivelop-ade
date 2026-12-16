//! The end of a terminal (T10 done-when 14-15, Q-299 and Q-300), headless over the model on temp repos. The shells are
//! real short-lived processes in their own group, so the tests are unix only; closing the real window and the Windows
//! teardown of the ConPTY are not covered here.
#![cfg(unix)]

#[path = "../../gvade-core/tests/common/mod.rs"]
mod common;

use std::cell::RefCell;
use std::fs;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime};

use common::*;
use freya::prelude::*;
use freya::terminal::{TerminalBackend, TerminalError, TerminalHandle, TerminalOutput};
use freya_testing::prelude::*;
use gvade::model::{ExitRequest, Model};
use gvade::views::terminal_panel::open;
use gvade_core::git::GitCli;
use gvade_core::session::{SessionRecord, SessionState, create_session};
use gvade_core::state::{AppState, StateFile};
use gvade_core::terminal::Place;
use gvade_core::workspace::Workspace;

/// A backend that only names a process, as the PTY's does.
struct Shell(u32, Option<TerminalOutput>);

impl TerminalBackend for Shell {
    fn start(&mut self, output: TerminalOutput) -> Result<(), TerminalError> {
        // Kept: the terminal reads as closed once every sender is gone.
        self.1 = Some(output);
        Ok(())
    }
    fn write(&mut self, _: &[u8]) -> Result<(), TerminalError> {
        Ok(())
    }
    fn resize(&mut self, _: u16, _: u16) {}
    fn process_id(&self) -> Option<u32> {
        Some(self.0)
    }
}

/// A shell in `folder` that ignores the hang-up (so it lives until the grace is over) and leads its own group; a
/// thread reaps it, as the terminal's reader thread does. Returns the shell's pid and its child's.
fn stubborn_shell(folder: &Path) -> (u32, u32) {
    let mut shell = Command::new("sh")
        .arg("-c")
        .arg("trap '' HUP; sleep 60 & echo $!; wait")
        .current_dir(folder)
        .process_group(0)
        .stdout(std::process::Stdio::piped())
        .spawn()
        .expect("spawns");
    let mut line = String::new();
    std::io::BufRead::read_line(
        &mut std::io::BufReader::new(shell.stdout.take().expect("piped")),
        &mut line,
    )
    .expect("reads");
    let child = line.trim().parse().expect("the pid of the child");
    let pid = shell.id();
    std::thread::spawn(move || shell.wait());
    (pid, child)
}

/// `kill -0`: whether the process is there.
fn alive(pid: u32) -> bool {
    Command::new("kill")
        .args(["-0", &pid.to_string()])
        .stderr(std::process::Stdio::null())
        .status()
        .expect("runs kill")
        .success()
}

/// A terminal handle over `backend`; the window it needs lives as long as the returned runner.
fn handle(pid: u32) -> (TestingRunner, TerminalHandle) {
    let made = Rc::new(RefCell::new(None));
    let handed = made.clone();
    let app = move || {
        use_hook(|| *handed.borrow_mut() = Some(open(Shell(pid, None)).expect("starts")));
        rect().into_element()
    };
    let (mut runner, ()) = TestingRunner::new(app, (200., 100.).into(), |_| {}, 1.);
    runner.poll(Duration::from_millis(5), Duration::from_millis(50));
    let handle = made.borrow().clone().expect("mounted");
    (runner, handle)
}

fn settle(model: &mut Model) {
    while model.has_jobs() {
        for job in model.take_jobs() {
            let outcome = std::thread::spawn(move || job.run()).join().expect("job");
            model.apply(outcome);
        }
    }
}

/// A model with the workspace open and an ended session `one` in its state file.
fn viewing(dir: &Path) -> (Model, SessionRecord) {
    let root = repo(dir, "project");
    let root = Workspace::open(&GitCli::default(), &root)
        .expect("opens")
        .root;
    let created = create_session(&GitCli::default(), &root, "one").expect("created");
    let one = SessionRecord {
        id: "id-one".to_owned(),
        name: "one".to_owned(),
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
    };
    let mut state = AppState::default();
    state.add_session(one.clone());
    let file = StateFile::at(dir.join("state.json"));
    file.save(&state).expect("saved");
    let mut model = Model::load(Arc::new(GitCli::default()), Some(file));
    model.open(&root).expect("opens");
    settle(&mut model);
    model.open_cleanup(&root);
    settle(&mut model);
    (model, one)
}

#[test]
fn removing_a_worktree_waits_for_its_terminal_to_end_and_the_line_shows_only_while_alive() {
    let dir = scratch();
    let (mut model, one) = viewing(dir.path());
    // Without a terminal there is nothing to say.
    assert!(!model.session_terminal_alive(&one.id), "no terminal yet");
    let (pid, child) = stubborn_shell(&one.worktree);
    let (_runner, terminal) = handle(pid);
    model.add_terminal(Place::Session(one.worktree.clone()), Ok(terminal));
    assert!(
        model.session_terminal_alive(&one.id),
        "alive: the line shows"
    );
    assert!(alive(pid));

    model.remove_session(&one.id);
    let jobs = model.take_jobs();
    let removal = std::thread::spawn(move || {
        let mut outcomes = Vec::new();
        for job in jobs {
            outcomes.push(job.run());
        }
        outcomes
    });
    // The shell ignores the hang-up: for the whole grace it is alive, and then the worktree must still be there.
    let started = Instant::now();
    while started.elapsed() < Duration::from_millis(600) {
        assert!(
            one.worktree.exists(),
            "the worktree went while the terminal's child was alive"
        );
        assert!(alive(pid), "still within the grace");
        assert!(alive(child), "its child too");
        std::thread::sleep(Duration::from_millis(50));
    }
    for outcome in removal.join().expect("job") {
        model.apply(outcome);
    }
    assert!(!alive(pid), "the shell is gone");
    assert!(!alive(child), "its child is gone");
    assert!(!one.worktree.exists(), "the worktree is removed");
    assert!(!model.session_terminal_alive(&one.id), "the line is gone");
    assert!(model.state().session(&one.id).is_none());
}

#[test]
fn a_refused_removal_leaves_the_terminal_alive() {
    let dir = scratch();
    let (mut model, one) = viewing(dir.path());
    // An uncommitted file: git refuses the plain removal and the force question is asked.
    fs::write(one.worktree.join("dirty.txt"), "x").expect("written");
    let (pid, child) = stubborn_shell(&one.worktree);
    let (_runner, terminal) = handle(pid);
    model.add_terminal(Place::Session(one.worktree.clone()), Ok(terminal));
    model.remove_session(&one.id);
    settle(&mut model);
    assert!(one.worktree.exists(), "refused: the worktree stays");
    assert!(alive(pid) && alive(child), "the terminal was not touched");
    assert!(
        model.session_terminal_alive(&one.id),
        "the line still shows"
    );
    // Reap what the test started.
    gvade_core::terminal::end(pid, Duration::from_millis(100));
}

/// The worktree becomes clean between the check and what would be the removal's own: the refusal still stands, or the
/// worktree would go with the shell alive. `core.excludesFile` is a FIFO: the check's `git status` opens it once it has
/// looked at the tracked files, and waits there until the test has seen it.
#[test]
fn a_worktree_that_becomes_clean_after_the_refusal_is_not_removed_under_its_shell() {
    let dir = scratch();
    let (mut model, one) = viewing(dir.path());
    let edited = one.worktree.join("readme.txt");
    let clean = fs::read(&edited).expect("read");
    fs::write(&edited, "edited in the terminal\n").expect("written");
    let fifo = dir.path().join("excludes");
    let made = Command::new("mkfifo").arg(&fifo).status();
    assert!(made.expect("runs mkfifo").success());
    git(
        &one.workspace_root,
        &["config", "core.excludesFile", &fifo.to_string_lossy()],
    );
    let (pid, child) = stubborn_shell(&one.worktree);
    let (_runner, terminal) = handle(pid);
    model.add_terminal(Place::Session(one.worktree.clone()), Ok(terminal));
    model.remove_session(&one.id);

    let cleaned = Arc::new(AtomicBool::new(false));
    let seen = cleaned.clone();
    // Left behind at the end, blocked on the FIFO: nothing reads it any more.
    std::thread::spawn(move || {
        // Each open waits for a `git` at the other end, and lets it go on.
        while let Ok(opened) = fs::OpenOptions::new().write(true).open(&fifo) {
            if !seen.load(Ordering::SeqCst) {
                fs::write(&edited, &clean).expect("written");
                seen.store(true, Ordering::SeqCst);
            }
            drop(opened);
            std::thread::sleep(Duration::from_millis(5));
        }
    });
    settle(&mut model);
    let shell_alive = alive(pid) && alive(child);
    // Reap what the test started.
    gvade_core::terminal::end(pid, Duration::from_millis(100));
    assert!(
        cleaned.load(Ordering::SeqCst),
        "the check read the excludes"
    );
    assert!(one.worktree.exists(), "refused: the worktree stays");
    assert!(shell_alive, "the terminal was not touched");
    let view = model.cleanup().expect("open");
    assert!(view.confirm.is_some(), "the refusal is told");
}

#[test]
fn a_forced_removal_that_anothers_lock_refuses_leaves_the_terminal_alive() {
    let dir = scratch();
    let (mut model, one) = viewing(dir.path());
    fs::write(one.worktree.join("dirty.txt"), "x").expect("written");
    let (pid, child) = stubborn_shell(&one.worktree);
    let (_runner, terminal) = handle(pid);
    model.add_terminal(Place::Session(one.worktree.clone()), Ok(terminal));
    model.remove_session(&one.id);
    settle(&mut model);
    // Locked by another while the force question is on screen.
    let path = one.worktree.to_string_lossy().into_owned();
    git(
        &one.workspace_root,
        &["worktree", "lock", "--reason", "theirs", &path],
    );
    model.confirm_removal(&one.id);
    settle(&mut model);
    let shell_alive = alive(pid) && alive(child);
    // Reap what the test started.
    gvade_core::terminal::end(pid, Duration::from_millis(100));
    let view = model.cleanup().expect("open");
    let told = view.refused.clone().expect("told");
    assert!(told.contains("locked: theirs"), "{told}");
    assert!(one.worktree.exists(), "the worktree stays");
    assert!(shell_alive, "the locked terminal was not touched");
}

#[test]
fn a_dead_or_missing_terminal_has_no_line_and_closing_the_ade_ends_every_terminal_without_asking() {
    let dir = scratch();
    let (mut model, one) = viewing(dir.path());
    let (pid, _) = stubborn_shell(&one.worktree);
    let (other, _) = stubborn_shell(dir.path());
    let (_runner, terminal) = handle(pid);
    let (_runner2, second) = handle(other);
    model.add_terminal(Place::Session(one.worktree.clone()), Ok(terminal));
    model.add_terminal(Place::Workspace(dir.path().to_path_buf()), Ok(second));
    model.add_terminal(
        Place::Workspace(PathBuf::from("/elsewhere")),
        Err("no shell".to_owned()),
    );
    assert!(model.session_terminal_alive(&one.id));
    assert_eq!(model.request_exit(), ExitRequest::Exit, "asks nothing");
    assert!(!alive(pid) && !alive(other), "both shells are gone");
    assert!(!model.session_terminal_alive(&one.id), "no line once ended");
}
