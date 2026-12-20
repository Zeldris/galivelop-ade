//! Marking recent entries and open workspaces whose repository is gone.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use common::*;
use gvade_core::git::{Git, GitCli, GitError, Head};
use gvade_core::state::{AppState, Presence, presence_of};
use gvade_core::workspace::Workspace;

fn presence(path: &Path) -> Presence {
    presence_of(&GitCli::default(), path)
}

#[test]
fn a_repository_and_a_linked_worktree_are_present() {
    let scratch = scratch();
    let root = repo(scratch.path(), "mi repo ñ");
    git(
        &root,
        &["worktree", "add", "--quiet", "-b", "side", "../linked"],
    );
    assert_eq!(presence(&root), Presence::Present);
    assert_eq!(presence(&scratch.path().join("linked")), Presence::Present);
    assert_eq!(presence(&init(scratch.path(), "empty")), Presence::Present);
}

#[test]
fn a_path_that_is_gone_or_is_not_a_folder_is_missing() {
    let scratch = scratch();
    write(scratch.path(), "file", "x");
    for path in ["gone", "file", "file/below"] {
        assert_eq!(
            presence(&scratch.path().join(path)),
            Presence::Missing,
            "{path}"
        );
    }
}

#[test]
fn a_folder_that_is_no_longer_a_repository_is_missing() {
    let scratch = scratch();
    let root = repo(scratch.path(), "project");
    fs::remove_dir_all(root.join(".git")).expect("no more git");
    assert_eq!(presence(&root), Presence::Missing);
    assert_eq!(
        presence(&bare(scratch.path(), "bare.git")),
        Presence::Missing
    );
}

#[test]
fn a_folder_that_only_a_parent_repository_answers_for_is_missing() {
    let scratch = scratch();
    let outer = repo(scratch.path(), "outer");
    let inner = repo(&outer, "inner");
    fs::remove_dir_all(inner.join(".git")).expect("no more git");
    assert_eq!(presence(&inner), Presence::Missing);
    fs::create_dir(inner.join(".git")).expect("an empty .git");
    assert_eq!(presence(&inner), Presence::Missing);
}

#[test]
fn a_git_failure_is_not_proof_that_the_repository_is_gone() {
    let scratch = scratch();
    let root = repo(scratch.path(), "project");
    let found = presence_of(&Refusing, &root);
    assert!(
        matches!(&found, Presence::Unverified { reason } if reason.contains("dubious ownership")),
        "{found:?}"
    );
    assert!(!found.is_missing());
    let found = presence_of(
        &GitCli::with_program(scratch.path().join("no-such-git")),
        &root,
    );
    assert!(
        matches!(&found, Presence::Unverified { reason } if reason.contains("git was not found")),
        "{found:?}"
    );
    // A path that is gone needs no git to be known as gone.
    assert!(presence_of(&Refusing, &scratch.path().join("gone")).is_missing());
}

#[test]
fn marking_covers_recent_and_open_workspaces_and_removes_nothing() {
    let scratch = scratch();
    let kept = repo(scratch.path(), "kept");
    let lost = repo(scratch.path(), "lost");
    let only_open = scratch.path().join("only-open");
    let git = GitCli::default();
    let mut state = AppState::default();
    for root in [&kept, &lost] {
        state.remember(&Workspace::open(&git, root).expect("opens"), UNIX_EPOCH);
    }
    let lost_root = state.recent()[0].path.clone();
    state.open_workspace(lost_root.clone());
    state.open_workspace(only_open.clone());
    fs::remove_dir_all(&lost).expect("gone");
    let before = state.clone();

    let snapshot = state.clone();
    let marks = thread::spawn(move || snapshot.presences(&GitCli::default()))
        .join()
        .expect("the thread");

    assert_eq!(marks.len(), 3);
    assert_eq!(marks[&state.recent()[1].path], Presence::Present);
    assert!(marks[&lost_root].is_missing());
    assert!(marks[&only_open].is_missing());
    assert_eq!(state, before);

    assert!(state.remove_recent(&lost_root));
    assert!(!state.remove_recent(&lost_root));
    assert_eq!(state.recent().len(), 1);
    // Removing from recent does not close it: that is another call.
    assert_eq!(state.open_workspaces().len(), 2);
}

#[test]
fn the_state_can_cross_threads() {
    fn sendable<T: Send>() {}
    sendable::<AppState>();
    sendable::<Presence>();
    sendable::<gvade_core::state::StateFile>();
    sendable::<gvade_core::state::StateError>();
    sendable::<gvade_core::state::Loaded>();
}

/// A double whose git refuses the repository, as with "dubious ownership"; real `git` is covered by the other tests.
struct Refusing;

impl Git for Refusing {
    fn top_level(&self, _: &Path) -> Result<PathBuf, GitError> {
        Err(GitError::Failed {
            command: "git rev-parse".into(),
            stderr: "fatal: detected dubious ownership in repository".into(),
        })
    }
    fn is_bare(&self, _: &Path) -> Result<bool, GitError> {
        unreachable!("not asked")
    }
    fn is_linked_worktree(&self, _: &Path) -> bool {
        unreachable!("not asked")
    }
    fn head(&self, _: &Path) -> Result<Head, GitError> {
        unreachable!("not asked")
    }
    fn last_commit_time(&self, _: &Path) -> Result<Option<SystemTime>, GitError> {
        unreachable!("not asked")
    }
    fn files(&self, _: &Path) -> Result<Vec<PathBuf>, GitError> {
        unreachable!("not asked")
    }
}
