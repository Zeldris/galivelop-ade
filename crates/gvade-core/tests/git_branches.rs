//! Branches of a workspace against real repositories (T11, done-when 2).

mod common;

use std::path::{Path, PathBuf};

use common::{bare, commit, git, repo, scratch, try_git, write};
use gvade_core::git::GitCli;
use gvade_core::git::branches::{
    BranchError, BranchList, LocalBranch, RemoteBranch, create_branch, delete_branch,
    list_branches, switch_branch, switch_remote_branch,
};
use gvade_core::git::status::Upstream;

fn list(root: &Path) -> BranchList {
    list_branches(&GitCli::default(), root).expect("a list")
}

fn names(branches: &[LocalBranch]) -> Vec<&str> {
    branches.iter().map(|b| b.name.as_str()).collect()
}

/// What git says when it refuses `args`.
fn said(root: &Path, args: &[&str]) -> String {
    let output = try_git(root, args);
    assert!(!output.status.success(), "git {args:?} succeeded");
    String::from_utf8_lossy(&output.stderr).trim().to_owned()
}

fn current(root: &Path) -> String {
    git(root, &["branch", "--show-current"])
}

/// A repository whose `main` tracks `origin/main`, with `remote-only` and `agent/far` only on the origin.
fn tracking(parent: &Path) -> PathBuf {
    let origin = bare(parent, "origin.git");
    let root = repo(parent, "work");
    git(
        &root,
        &["remote", "add", "origin", origin.to_str().unwrap()],
    );
    git(&root, &["push", "--quiet", "-u", "origin", "main"]);
    git(
        &root,
        &[
            "push",
            "--quiet",
            "origin",
            "main:feat/remote-only",
            "main:agent/far",
        ],
    );
    git(&root, &["remote", "set-head", "origin", "main"]);
    root
}

#[test]
fn local_remote_only_and_session_branches_apart() {
    let dir = scratch();
    let root = tracking(dir.path());
    git(&root, &["branch", "plain"]);
    git(&root, &["branch", "agent/s1"]);
    let worktree = dir.path().join("wt");
    git(
        &root,
        &[
            "worktree",
            "add",
            "--quiet",
            "-b",
            "in-worktree",
            worktree.to_str().unwrap(),
        ],
    );
    commit(&root, "ahead");
    let list = list(&root);
    assert_eq!(names(&list.local), ["main", "plain"]);
    assert_eq!(names(&list.sessions), ["agent/s1", "in-worktree"]);
    let main = &list.local[0];
    assert!(main.current);
    assert_eq!(
        main.upstream,
        Some(Upstream {
            name: "origin/main".to_owned(),
            gone: false,
            ahead: 1,
            behind: 0
        })
    );
    assert_eq!(list.local[1].upstream, None);
    assert!(!list.local[1].current && list.local[1].worktree.is_none());
    let remote = |name: &str, session| RemoteBranch {
        remote: "origin".to_owned(),
        name: name.to_owned(),
        session,
    };
    assert_eq!(
        list.remote_only,
        [remote("agent/far", true), remote("feat/remote-only", false)]
    );
}

#[test]
fn behind_and_gone_upstreams_and_the_workflow_prefix() {
    let dir = scratch();
    let root = tracking(dir.path());
    write(
        &root,
        ".claude/gw.json",
        r#"{"branchPrefixes": {"agent": ["claude/*"]}}"#,
    );
    commit(&root, "settings");
    git(&root, &["push", "--quiet"]);
    git(&root, &["reset", "--quiet", "--keep", "HEAD~1"]);
    write(
        &root,
        ".claude/gw.json",
        r#"{"branchPrefixes": {"agent": ["claude/*"]}}"#,
    );
    git(
        &root,
        &["branch", "--track", "lost", "origin/feat/remote-only"],
    );
    git(
        &root,
        &["update-ref", "-d", "refs/remotes/origin/feat/remote-only"],
    );
    git(&root, &["branch", "claude/s1"]);
    git(&root, &["branch", "agent/not-a-session"]);
    let list = list(&root);
    assert_eq!(names(&list.sessions), ["claude/s1"]);
    assert_eq!(names(&list.local), ["agent/not-a-session", "lost", "main"]);
    let upstream = |at: usize| list.local[at].upstream.clone().expect("an upstream");
    assert!(upstream(1).gone);
    assert_eq!((upstream(2).ahead, upstream(2).behind), (0, 1));
}

#[test]
fn no_branches_before_the_first_commit() {
    let dir = scratch();
    let root = common::init(dir.path(), "work");
    assert_eq!(list(&root), BranchList::default());
    let error =
        create_branch(&GitCli::default(), common::trusted(&root), &root, "early").unwrap_err();
    assert!(matches!(&error, BranchError::Refused { .. }), "{error}");
    assert!(error.to_string().contains("HEAD"), "{error}");
}

#[test]
fn switching_and_gits_refusal_as_it_is() {
    let dir = scratch();
    let root = repo(dir.path(), "work");
    let cli = GitCli::default();
    git(&root, &["switch", "--quiet", "-c", "other"]);
    write(&root, "readme.txt", "other\n");
    commit(&root, "other");
    git(&root, &["switch", "--quiet", "main"]);
    write(&root, "readme.txt", "uncommitted\n");
    let error = switch_branch(&cli, common::trusted(&root), &root, "other").unwrap_err();
    assert!(matches!(&error, BranchError::Refused { .. }), "{error:?}");
    // Git's own words, whatever the person's language.
    assert_eq!(error.to_string(), said(&root, &["switch", "other"]));
    assert_eq!(current(&root), "main");
    git(&root, &["restore", "readme.txt"]);
    switch_branch(&cli, common::trusted(&root), &root, "other").expect("switched");
    assert_eq!(current(&root), "other");
    for name in ["nope", "-", "@{-1}", "HEAD~1"] {
        let error = switch_branch(&cli, common::trusted(&root), &root, name).unwrap_err();
        assert!(
            matches!(&error, BranchError::NoSuchBranch { .. }),
            "{name}: {error}"
        );
    }
}

#[test]
fn a_remote_only_branch_becomes_a_tracking_branch() {
    let dir = scratch();
    let root = tracking(dir.path());
    let cli = GitCli::default();
    switch_remote_branch(
        &cli,
        common::trusted(&root),
        &root,
        "origin",
        "feat/remote-only",
    )
    .expect("switched");
    assert_eq!(current(&root), "feat/remote-only");
    assert_eq!(
        git(&root, &["rev-parse", "--abbrev-ref", "@{upstream}"]),
        "origin/feat/remote-only"
    );
    let error = switch_remote_branch(
        &cli,
        common::trusted(&root),
        &root,
        "origin",
        "feat/remote-only",
    )
    .unwrap_err();
    assert!(
        matches!(&error, BranchError::NoSuchBranch { .. }),
        "{error}"
    );
    let error = switch_remote_branch(&cli, common::trusted(&root), &root, "origin", "agent/far")
        .unwrap_err();
    assert!(
        matches!(&error, BranchError::SessionBranch { .. }),
        "{error}"
    );
    assert_eq!(current(&root), "feat/remote-only");
}

#[test]
fn session_and_worktree_branches_are_never_switched_to_or_deleted() {
    let dir = scratch();
    let root = repo(dir.path(), "work");
    let cli = GitCli::default();
    git(&root, &["branch", "agent/s1"]);
    let worktree = dir.path().join("wt");
    git(
        &root,
        &[
            "worktree",
            "add",
            "--quiet",
            "-b",
            "in-worktree",
            worktree.to_str().unwrap(),
        ],
    );
    for name in ["agent/s1", "in-worktree"] {
        for result in [
            switch_branch(&cli, common::trusted(&root), &root, name),
            delete_branch(&cli, common::trusted(&root), &root, name),
        ] {
            let error = result.unwrap_err();
            assert!(
                matches!(&error, BranchError::SessionBranch { .. }),
                "{error}"
            );
        }
    }
    assert_eq!(names(&list(&root).sessions), ["agent/s1", "in-worktree"]);
    assert_eq!(current(&root), "main");
}

#[test]
fn create_from_head_with_a_checked_name() {
    let dir = scratch();
    let root = repo(dir.path(), "work");
    let cli = GitCli::default();
    create_branch(&cli, common::trusted(&root), &root, "feat/ñ-1").expect("created");
    assert_eq!(
        git(&root, &["rev-parse", "feat/ñ-1"]),
        git(&root, &["rev-parse", "HEAD"])
    );
    assert_eq!(current(&root), "main");
    git(&root, &["switch", "--quiet", "feat/ñ-1"]);
    git(&root, &["switch", "--quiet", "main"]);
    for name in ["", "a b", "a..b", "-x", "HEAD", "@{-1}", "x.lock"] {
        let error = create_branch(&cli, common::trusted(&root), &root, name).unwrap_err();
        assert!(
            matches!(&error, BranchError::InvalidName { .. }),
            "{name}: {error}"
        );
    }
    let error = create_branch(&cli, common::trusted(&root), &root, "agent/mine").unwrap_err();
    assert!(
        matches!(&error, BranchError::SessionPrefix { .. }),
        "{error}"
    );
    let error = create_branch(&cli, common::trusted(&root), &root, "main").unwrap_err();
    assert!(matches!(&error, BranchError::Refused { .. }), "{error}");
    assert_eq!(error.to_string(), said(&root, &["branch", "main", "HEAD"]));
}

#[test]
fn only_a_merged_branch_is_deleted() {
    let dir = scratch();
    let root = repo(dir.path(), "work");
    let cli = GitCli::default();
    git(&root, &["branch", "merged"]);
    git(&root, &["switch", "--quiet", "-c", "unmerged"]);
    commit(&root, "more");
    git(&root, &["switch", "--quiet", "main"]);
    delete_branch(&cli, common::trusted(&root), &root, "merged").expect("deleted");
    let error = delete_branch(&cli, common::trusted(&root), &root, "unmerged").unwrap_err();
    assert_eq!(
        error.to_string(),
        said(&root, &["branch", "-d", "unmerged"])
    );
    let error = delete_branch(&cli, common::trusted(&root), &root, "main").unwrap_err();
    assert!(matches!(&error, BranchError::Refused { .. }), "{error}");
    assert_eq!(names(&list(&root).local), ["main", "unmerged"]);
}

#[test]
fn a_merge_in_progress_refuses_to_create_and_to_delete() {
    let dir = scratch();
    let root = repo(dir.path(), "work");
    git(&root, &["branch", "merged"]);
    git(&root, &["switch", "--quiet", "-c", "side"]);
    write(&root, "readme.txt", "side\n");
    commit(&root, "side");
    git(&root, &["switch", "--quiet", "main"]);
    write(&root, "readme.txt", "main\n");
    commit(&root, "main");
    assert!(!try_git(&root, &["merge", "side"]).status.success());

    let reason = "a merge is in progress: commit it or abort it first";
    let error = create_branch(&GitCli::default(), common::trusted(&root), &root, "new")
        .expect_err("refused");
    assert_eq!(error.to_string(), reason);
    let error = delete_branch(&GitCli::default(), common::trusted(&root), &root, "merged")
        .expect_err("refused");
    assert_eq!(error.to_string(), reason);
    assert_eq!(names(&list(&root).local), ["main", "merged", "side"]);
}
