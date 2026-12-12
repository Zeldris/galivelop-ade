//! Aborting a merge and undoing the ADE's last one (T11, done-when 8).
#![cfg_attr(not(unix), allow(dead_code, unused_imports))]

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::{bare, commit, git, repo, scratch, try_git, write};
use gvade_core::git::GitCli;
use gvade_core::git::merge::{MergeError, abort_merge, undo_merge, undoable_merge};
use gvade_core::git::sync::{BringIn, Confirmation, bring_in_upstream};
use gvade_core::interpreters::Lookup;
use gvade_core::job::{JobResult, Jobs};

fn head(root: &Path) -> String {
    git(root, &["rev-parse", "HEAD"])
}

/// A repository whose `main` tracks `origin/main`, and a second one that pushes to it.
fn pair(parent: &Path) -> (PathBuf, PathBuf) {
    let origin = bare(parent, "origin.git");
    let url = origin.to_str().unwrap();
    let root = repo(parent, "work");
    git(&root, &["remote", "add", "origin", url]);
    git(&root, &["push", "--quiet", "-u", "origin", "main"]);
    let other = repo(parent, "other");
    git(&other, &["remote", "add", "origin", url]);
    git(&other, &["fetch", "--quiet", "origin"]);
    git(&other, &["reset", "--quiet", "--hard", "origin/main"]);
    (root, other)
}

fn publish(other: &Path, file: &str, content: &str) {
    write(other, file, content);
    commit(other, "theirs");
    git(other, &["push", "--quiet", "origin", "main"]);
}

/// Both sides get a commit of their own, and `root` fetches theirs.
fn diverge(root: &Path, other: &Path) {
    publish(other, "theirs.txt", "theirs\n");
    write(root, "ours.txt", "ours\n");
    commit(root, "ours");
    git(root, &["fetch", "--quiet", "origin"]);
}

fn bring(root: &Path, jobs: &Jobs, confirmed: Confirmation) -> JobResult {
    let git = GitCli::default();
    let lookup = Lookup::from_env();
    match bring_in_upstream(
        &git,
        common::trusted(root),
        jobs,
        root,
        &lookup,
        confirmed,
        |_| {},
    )
    .expect("a bring in")
    {
        BringIn::Started(job) => job.wait(),
        BringIn::Diverged { .. } => panic!("diverged"),
    }
}

/// A merge commit made by a merge job; returns what `HEAD` was before it.
fn merged(root: &Path, other: &Path, jobs: &Jobs) -> String {
    diverge(root, other);
    let before = head(root);
    let result = bring(root, jobs, common::merge_of(root));
    assert!(result.success(), "{:?}", result.last_lines);
    before
}

fn undo(root: &Path, jobs: &Jobs) -> JobResult {
    undo_merge(
        &GitCli::default(),
        common::trusted(root),
        jobs,
        root,
        |_| {},
    )
    .expect("a job")
    .wait()
}

fn undo_error(root: &Path, jobs: &Jobs) -> MergeError {
    let error = undo_merge(
        &GitCli::default(),
        common::trusted(root),
        jobs,
        root,
        |_| {},
    )
    .err()
    .expect("refused");
    let asked = undoable_merge(&GitCli::default(), jobs, root).expect_err("refused");
    assert_eq!(error.to_string(), asked.to_string());
    error
}

/// A conflicted merge in progress.
fn conflict(root: &Path) {
    git(root, &["switch", "--quiet", "-c", "side"]);
    write(root, "readme.txt", "side\n");
    commit(root, "side");
    git(root, &["switch", "--quiet", "main"]);
    write(root, "readme.txt", "main\n");
    commit(root, "main");
    assert!(!try_git(root, &["merge", "side"]).status.success());
}

#[test]
fn aborting_needs_a_merge_in_progress() {
    let dir = scratch();
    let root = repo(dir.path(), "work");
    let error = abort_merge(
        &GitCli::default(),
        common::trusted(&root),
        &Jobs::new(),
        &root,
        |_| {},
    )
    .err()
    .expect("refused");
    assert!(matches!(error, MergeError::NotMerging), "{error}");
}

#[test]
fn a_conflicted_merge_is_aborted_on_a_branch_or_detached() {
    for detached in [false, true] {
        let dir = scratch();
        let root = repo(dir.path(), "work");
        conflict(&root);
        if detached {
            // The same conflict, merged again with `HEAD` on no branch.
            git(&root, &["merge", "--abort"]);
            git(&root, &["switch", "--quiet", "--detach"]);
            assert!(!try_git(&root, &["merge", "side"]).status.success());
        }
        let before = head(&root);
        let jobs = Jobs::new();
        let error = undo_error(&root, &jobs);
        assert!(matches!(error, MergeError::MergeInProgress), "{error}");
        let result = abort_merge(
            &GitCli::default(),
            common::trusted(&root),
            &jobs,
            &root,
            |_| {},
        )
        .expect("a job")
        .wait();
        assert!(result.success(), "{:?}", result.last_lines);
        assert_eq!(head(&root), before);
        assert_eq!(
            fs::read_to_string(root.join("readme.txt")).unwrap(),
            "main\n"
        );
        let merge_head = try_git(&root, &["rev-parse", "--verify", "MERGE_HEAD"]);
        assert!(!merge_head.status.success());
    }
}

#[test]
fn the_merge_of_the_last_merge_job_is_undone_once() {
    let dir = scratch();
    let (root, other) = pair(dir.path());
    let jobs = Jobs::new();
    let before = merged(&root, &other, &jobs);
    assert_eq!(
        undoable_merge(&GitCli::default(), &jobs, &root).unwrap(),
        head(&root)
    );
    let result = undo(&root, &jobs);
    assert!(result.success(), "{:?}", result.last_lines);
    assert_eq!(head(&root), before);
    assert!(!root.join("theirs.txt").exists());
    let error = undo_error(&root, &jobs);
    assert!(matches!(error, MergeError::NoMergeToUndo), "{error}");
}

#[test]
fn a_merge_the_ade_did_not_make_is_not_undone() {
    let dir = scratch();
    let (root, other) = pair(dir.path());
    diverge(&root, &other);
    git(&root, &["merge", "--quiet", "--no-edit", "origin/main"]);
    let error = undo_error(&root, &Jobs::new());
    assert!(matches!(error, MergeError::NoMergeToUndo), "{error}");
}

#[test]
fn a_fast_forward_onto_their_merge_commit_is_not_undone() {
    let dir = scratch();
    let (root, other) = pair(dir.path());
    git(&other, &["switch", "--quiet", "-c", "side"]);
    write(&other, "side.txt", "side\n");
    commit(&other, "side");
    git(&other, &["switch", "--quiet", "main"]);
    git(
        &other,
        &["merge", "--quiet", "--no-ff", "--no-edit", "side"],
    );
    git(&other, &["push", "--quiet", "origin", "main"]);
    git(&root, &["fetch", "--quiet", "origin"]);
    let jobs = Jobs::new();
    assert!(bring(&root, &jobs, Confirmation::None).success());
    assert_eq!(head(&root), head(&other));
    let error = undo_error(&root, &jobs);
    assert!(matches!(error, MergeError::NoMergeToUndo), "{error}");
}

#[test]
fn a_later_merge_job_that_merged_nothing_leaves_nothing_to_undo() {
    let dir = scratch();
    let (root, other) = pair(dir.path());
    let jobs = Jobs::new();
    merged(&root, &other, &jobs);
    assert!(bring(&root, &jobs, Confirmation::None).success());
    let error = undo_error(&root, &jobs);
    assert!(matches!(error, MergeError::NoMergeToUndo), "{error}");
}

#[test]
fn a_moved_or_detached_head_keeps_the_merge() {
    let dir = scratch();
    let (root, other) = pair(dir.path());
    let jobs = Jobs::new();
    merged(&root, &other, &jobs);
    let merge = head(&root);

    git(&root, &["switch", "--quiet", "--detach"]);
    let error = undo_error(&root, &jobs);
    assert!(matches!(error, MergeError::Detached), "{error}");

    // The same commit on another branch is not where the job merged.
    git(&root, &["switch", "--quiet", "-c", "copy"]);
    let error = undo_error(&root, &jobs);
    assert!(matches!(error, MergeError::Moved { .. }), "{error}");

    git(&root, &["switch", "--quiet", "main"]);
    write(&root, "later.txt", "later\n");
    commit(&root, "later");
    let later = head(&root);
    let error = undo_error(&root, &jobs);
    assert!(matches!(error, MergeError::Moved { .. }), "{error}");
    assert!(error.to_string().contains(&merge[..7]), "{error}");
    assert_eq!(head(&root), later);
}

#[test]
fn a_merge_commit_on_the_remote_is_not_undone() {
    let dir = scratch();
    let (root, other) = pair(dir.path());
    let jobs = Jobs::new();
    merged(&root, &other, &jobs);
    let merge = head(&root);
    git(&root, &["push", "--quiet", "origin", "main"]);
    let error = undo_error(&root, &jobs);
    assert!(
        matches!(&error, MergeError::Pushed { on, .. } if on == "origin/main"),
        "{error}"
    );
    assert_eq!(head(&root), merge);
}

#[test]
fn a_merge_commit_on_a_local_upstream_is_not_undone() {
    let dir = scratch();
    let (root, other) = pair(dir.path());
    let jobs = Jobs::new();
    merged(&root, &other, &jobs);
    git(&root, &["branch", "--quiet", "keep"]);
    git(&root, &["branch", "--quiet", "-u", "keep"]);
    let error = undo_error(&root, &jobs);
    assert!(matches!(error, MergeError::Pushed { .. }), "{error}");
    assert!(error.to_string().contains("its upstream"), "{error}");
}

#[test]
fn reset_keep_refuses_to_lose_a_local_change() {
    let dir = scratch();
    let (root, other) = pair(dir.path());
    let jobs = Jobs::new();
    merged(&root, &other, &jobs);
    let merge = head(&root);
    write(&root, "theirs.txt", "mine\n");
    let result = undo(&root, &jobs);
    assert!(!result.success());
    let said = result.last_lines.join("\n");
    assert!(said.contains("'theirs.txt' not uptodate"), "{said}");
    assert_eq!(head(&root), merge);
    assert_eq!(
        fs::read_to_string(root.join("theirs.txt")).unwrap(),
        "mine\n"
    );
    // It stays on offer.
    assert!(undoable_merge(&GitCli::default(), &jobs, &root).is_ok());
}

/// The protected branch comes in through a script that commits first and then merges, like `merge-main.py`; its
/// python is `python3`, which Windows may not have.
#[cfg(unix)]
#[test]
fn undoing_a_merge_of_the_protected_branch_keeps_what_was_committed_before_it() {
    use gvade_core::git::sync::bring_in_protected;

    let dir = scratch();
    let (root, other) = pair(dir.path());
    write(
        &root,
        ".claude/gw.json",
        "{\"protectedBranch\": \"main\"}\n",
    );
    write(
        &root,
        ".claude/gw/scripts/merge-main.py",
        "import subprocess\n\
         def git(*args): subprocess.run(['git', *args], check=True)\n\
         git('commit', '--quiet', '--allow-empty', '-m', 'ledger')\n\
         git('fetch', '--quiet', 'origin')\n\
         git('merge', '--quiet', '--no-edit', 'origin/main')\n",
    );
    commit(&root, "workflow");
    git(&root, &["switch", "--quiet", "-c", "topic"]);
    publish(&other, "theirs.txt", "theirs\n");
    let jobs = Jobs::new();
    let lookup = Lookup::from_env();
    let result = bring_in_protected(
        &GitCli::default(),
        common::trusted(&root),
        &jobs,
        &root,
        &lookup,
        |_| {},
    )
    .expect("a job")
    .wait();
    assert!(result.success(), "{:?}", result.last_lines);
    let result = undo(&root, &jobs);
    assert!(result.success(), "{:?}", result.last_lines);
    assert_eq!(git(&root, &["log", "-1", "--format=%s"]), "ledger");
}
