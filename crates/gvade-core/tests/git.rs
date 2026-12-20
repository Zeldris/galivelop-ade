//! The subprocess implementation of `Git` against real repositories.
#![cfg_attr(not(unix), allow(dead_code, unused_imports))]

mod common;

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, UNIX_EPOCH};

use common::*;
use gvade_core::git::{Git, GitCli, GitError, Head};

fn cli() -> GitCli {
    GitCli::default()
}

#[test]
fn top_level_of_a_folder_or_a_file_inside_the_tree() {
    let scratch = scratch();
    let root = repo(scratch.path(), "project");
    write(&root, "deep/er/file.txt", "x");
    for path in [
        root.clone(),
        root.join("deep/er"),
        root.join("deep/er/file.txt"),
    ] {
        assert_same_path(&cli().top_level(&path).expect("a top level"), &root);
    }
}

#[test]
fn top_level_keeps_spaces_and_non_ascii_names() {
    let scratch = scratch();
    let root = repo(scratch.path(), "mi proyecto ñandú 日本");
    let top = cli().top_level(&root).expect("a top level");
    assert_eq!(top.file_name(), root.file_name());
    assert_same_path(&top, &root);
}

#[test]
fn top_level_outside_git_is_not_a_work_tree() {
    let scratch = scratch();
    let error = cli().top_level(scratch.path()).expect_err("no repository");
    assert!(matches!(error, GitError::NotAWorkTree { .. }), "{error:?}");
    assert!(error.to_string().contains("working tree"), "{error}");
}

#[test]
fn top_level_inside_the_git_folder_is_not_a_work_tree() {
    let scratch = scratch();
    let root = repo(scratch.path(), "project");
    let error = cli().top_level(&root.join(".git")).expect_err("no tree");
    assert!(matches!(error, GitError::NotAWorkTree { .. }), "{error:?}");
}

#[test]
fn a_bare_repository_is_detected_and_has_no_top_level() {
    let scratch = scratch();
    let root = bare(scratch.path(), "project.git");
    for path in [root.clone(), root.join("objects")] {
        assert!(cli().is_bare(&path).expect("an answer"));
        let error = cli().top_level(&path).expect_err("bare");
        assert!(matches!(error, GitError::Bare { .. }), "{error:?}");
        assert!(error.to_string().contains("bare"), "{error}");
    }
}

#[test]
fn a_repository_with_a_working_tree_is_not_bare() {
    let scratch = scratch();
    let root = repo(scratch.path(), "project");
    assert!(!cli().is_bare(&root).expect("an answer"));
}

#[test]
fn a_linked_worktree_is_detected_and_is_its_own_top_level() {
    let scratch = scratch();
    let root = repo(scratch.path(), "project");
    let linked = scratch.path().join("linked");
    git(
        &root,
        &["worktree", "add", "--quiet", "-b", "side", "../linked"],
    );
    assert!(cli().is_linked_worktree(&linked));
    assert!(!cli().is_linked_worktree(&root));
    assert_same_path(&cli().top_level(&linked).expect("a top level"), &linked);
    assert_eq!(
        cli().head(&linked).expect("a head"),
        Head::Branch("side".into())
    );
}

#[test]
fn head_is_the_branch_even_before_the_first_commit() {
    let scratch = scratch();
    let root = init(scratch.path(), "empty");
    assert_eq!(
        cli().head(&root).expect("a head"),
        Head::Branch("main".into())
    );
}

#[test]
fn head_keeps_the_whole_branch_name_even_with_a_tag_of_the_same_name() {
    let scratch = scratch();
    let root = repo(scratch.path(), "project");
    git(&root, &["checkout", "--quiet", "-b", "feat/x"]);
    git(&root, &["tag", "feat/x"]);
    assert_eq!(
        cli().head(&root).expect("a head"),
        Head::Branch("feat/x".into())
    );
}

#[test]
fn a_detached_head_is_its_short_sha() {
    let scratch = scratch();
    let root = repo(scratch.path(), "project");
    git(&root, &["checkout", "--quiet", "--detach"]);
    let sha = git(&root, &["rev-parse", "HEAD"]);
    let Head::Detached(short) = cli().head(&root).expect("a head") else {
        panic!("not detached");
    };
    assert!(short.len() >= 7 && short.len() < sha.len(), "{short}");
    assert!(sha.starts_with(&short), "{short} {sha}");
}

#[test]
fn last_commit_time_is_the_committer_time_of_head() {
    let scratch = scratch();
    let root = repo(scratch.path(), "project");
    assert_eq!(
        cli().last_commit_time(&root).expect("an answer"),
        Some(UNIX_EPOCH + Duration::from_secs(1_700_000_000))
    );
}

#[test]
fn a_repository_with_no_commits_has_no_last_commit_time() {
    let scratch = scratch();
    let root = init(scratch.path(), "empty");
    assert_eq!(cli().last_commit_time(&root).expect("an answer"), None);
}

#[test]
fn last_commit_time_outside_git_is_an_error_not_an_empty_repository() {
    let scratch = scratch();
    let error = cli()
        .last_commit_time(scratch.path())
        .expect_err("no repository");
    assert!(matches!(error, GitError::NotAWorkTree { .. }), "{error:?}");
}

#[test]
fn files_are_the_tracked_and_the_untracked_that_are_not_ignored() {
    let scratch = scratch();
    let root = init(scratch.path(), "project");
    write(&root, ".gitignore", "ignored.log\nbuild/\n");
    write(&root, "tracked file.txt", "x");
    write(&root, "carpeta/ñandú.txt", "x");
    commit(&root, "first");
    write(&root, "carpeta/new.txt", "x");
    write(&root, "ignored.log", "x");
    write(&root, "build/out.bin", "x");
    let mut files = cli().files(&root).expect("a list");
    files.sort();
    let mut expected: Vec<PathBuf> = [
        ".gitignore",
        "carpeta/new.txt",
        "carpeta/ñandú.txt",
        "tracked file.txt",
    ]
    .iter()
    .map(PathBuf::from)
    .collect();
    expected.sort();
    assert_eq!(files, expected);
}

#[test]
fn a_file_in_conflict_is_listed_once() {
    let scratch = scratch();
    let root = repo(scratch.path(), "project");
    git(&root, &["checkout", "--quiet", "-b", "other"]);
    write(&root, "readme.txt", "other\n");
    commit(&root, "other");
    git(&root, &["checkout", "--quiet", "main"]);
    write(&root, "readme.txt", "main\n");
    commit(&root, "main");
    assert!(!try_git(&root, &["merge", "other"]).status.success());
    assert_eq!(
        cli().files(&root).expect("a list"),
        [PathBuf::from("readme.txt")]
    );
}

#[test]
fn an_empty_repository_lists_no_files() {
    let scratch = scratch();
    let root = init(scratch.path(), "empty");
    assert!(cli().files(&root).expect("a list").is_empty());
}

#[test]
fn a_missing_git_binary_is_its_own_error_and_says_so() {
    let scratch = scratch();
    let missing = scratch.path().join("no-such-git");
    let git = GitCli::with_program(&missing);
    let path = scratch.path();
    let errors = [
        git.top_level(path).map(drop),
        git.is_bare(path).map(drop),
        git.head(path).map(drop),
        git.last_commit_time(path).map(drop),
        git.files(path).map(drop),
    ];
    for result in errors {
        let error = result.expect_err("no binary");
        assert!(matches!(error, GitError::Missing { .. }), "{error:?}");
        let message = error.to_string();
        assert!(message.contains("git was not found"), "{message}");
        assert!(message.contains("no-such-git"), "{message}");
    }
}

#[test]
fn a_binary_that_cannot_run_is_not_reported_as_missing() {
    let scratch = scratch();
    let not_a_program = scratch.path().join("plain.txt");
    fs::write(&not_a_program, "text").expect("a file");
    let error = GitCli::with_program(&not_a_program)
        .is_bare(scratch.path())
        .expect_err("cannot run");
    assert!(matches!(error, GitError::Spawn { .. }), "{error:?}");
}

#[cfg(unix)]
#[test]
fn files_never_fetch_a_missing_ignore_file_through_the_repository_config() {
    let scratch = scratch();
    let root = init(scratch.path(), "project");
    write(&root, ".gitignore", "*.log\n");
    commit(&root, "ignore logs");
    // A sparse .gitignore is read from its blob, which is missing, so git would ask the promisor remote.
    let blob = git(&root, &["rev-parse", "HEAD:.gitignore"]);
    git(&root, &["update-index", "--skip-worktree", ".gitignore"]);
    fs::remove_file(root.join(".gitignore")).expect("removed");
    fs::remove_file(root.join(".git/objects").join(&blob[..2]).join(&blob[2..]))
        .expect("blob removed");
    // An untracked file makes git read the ignore rules.
    write(&root, "run.log", "x");
    let marker = promisor_that_runs_a_script(&root);
    cli().files(&root).expect("a listing");
    assert!(!marker.exists(), "the repository's ssh command was run");
}
