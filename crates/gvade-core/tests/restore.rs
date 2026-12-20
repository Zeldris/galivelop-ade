//! Restoring at start the workspaces open at the last close.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use common::*;
use gvade_core::git::{Git, GitCli, GitError, Head};
use gvade_core::state::{AppState, Restored, Unopened};
use gvade_core::workspace::Workspace;

fn root_of(path: &Path) -> PathBuf {
    Workspace::open(&GitCli::default(), path)
        .expect("opens")
        .root
}

fn opened(restored: &Restored) -> &Workspace {
    restored.workspace.as_ref().expect("opened")
}

#[test]
fn open_workspaces_come_back_in_order_and_missing_ones_keep_their_folder_name() {
    let scratch = scratch();
    let outer = repo(scratch.path(), "outer");
    let first = root_of(&repo(scratch.path(), "first"));
    let inner = root_of(&repo(&outer, "inner ñ"));
    let gone = root_of(&repo(scratch.path(), "gone"));
    let last = root_of(&repo(scratch.path(), "last"));
    let mut state = AppState::default();
    // None of them is in the recent list.
    for root in [&first, &inner, &gone, &last] {
        state.open_workspace(root.clone());
    }
    state.activate(&inner);
    fs::remove_dir_all(inner.join(".git")).expect("no more git");
    fs::remove_dir_all(&gone).expect("gone");
    let before = state.clone();
    // Opening alone would give the parent repository.
    assert_eq!(root_of(&inner), root_of(&outer));

    let restored = state.restore(&GitCli::default());

    let roots: Vec<&PathBuf> = restored.iter().map(|one| &one.root).collect();
    assert_eq!(roots, [&first, &inner, &gone, &last]);
    let names: Vec<&str> = restored.iter().map(|one| one.name.as_str()).collect();
    assert_eq!(names, ["first", "inner ñ", "gone", "last"]);
    assert_eq!(opened(&restored[0]).root, first);
    assert_eq!(restored[1].workspace, Err(Unopened::Missing));
    assert_eq!(restored[2].workspace, Err(Unopened::Missing));
    assert_eq!(opened(&restored[3]).head, Head::Branch("main".into()));
    assert_eq!(state, before);
    assert_eq!(state.active_workspace(), Some(inner.as_path()));
}

#[test]
fn a_workspace_git_cannot_answer_for_is_not_opened_nor_called_missing() {
    let scratch = scratch();
    let root = root_of(&repo(scratch.path(), "project"));
    let mut state = AppState::default();
    state.open_workspace(root.clone());
    for git in [&Refusing as &dyn Git, &Headless(GitCli::default())] {
        let restored = state.restore(git);
        assert_eq!(restored[0].name, "project");
        assert!(
            matches!(&restored[0].workspace, Err(Unopened::Unverified { reason }) if reason.contains("dubious ownership")),
            "{restored:?}"
        );
    }
    assert!(AppState::default().restore(&Refusing).is_empty());
}

fn refusal() -> GitError {
    GitError::Failed {
        command: "git".into(),
        stderr: "fatal: detected dubious ownership in repository".into(),
    }
}

/// A double whose git refuses every question; real `git` is covered by the other test.
struct Refusing;

impl Git for Refusing {
    fn top_level(&self, _: &Path) -> Result<PathBuf, GitError> {
        Err(refusal())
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

/// Real git for the top level, refusing `HEAD`: the repository is there but cannot be opened.
struct Headless(GitCli);

impl Git for Headless {
    fn top_level(&self, path: &Path) -> Result<PathBuf, GitError> {
        self.0.top_level(path)
    }
    fn is_bare(&self, _: &Path) -> Result<bool, GitError> {
        unreachable!("not asked")
    }
    fn is_linked_worktree(&self, _: &Path) -> bool {
        unreachable!("not asked")
    }
    fn head(&self, _: &Path) -> Result<Head, GitError> {
        Err(refusal())
    }
    fn last_commit_time(&self, _: &Path) -> Result<Option<SystemTime>, GitError> {
        unreachable!("not asked")
    }
    fn files(&self, _: &Path) -> Result<Vec<PathBuf>, GitError> {
        unreachable!("not asked")
    }
}
