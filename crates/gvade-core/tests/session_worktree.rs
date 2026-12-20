//! Done-when 3 and 4 of T7: the worktree, its base, the exclude entry, the notices and the copied files.
#![cfg_attr(not(unix), allow(dead_code, unused_imports))]

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::*;
use gvade_core::git::GitCli;
use gvade_core::session::{NameRefusal, SessionError, SessionNotice, create_session, preview};

fn cli() -> GitCli {
    GitCli::default()
}

fn exclude(root: &Path) -> String {
    fs::read_to_string(root.join(".git/info/exclude")).unwrap_or_default()
}

#[test]
fn the_worktree_is_cut_from_head_and_records_its_base() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let made = create_session(&cli(), &root, "s1").expect("created");
    assert_eq!(made.branch, "agent/s1");
    assert_eq!(
        made.worktree,
        root.join(".claude").join("worktrees").join("s1")
    );
    assert!(made.worktree.join("readme.txt").is_file());
    assert_eq!(made.base_commit, git(&root, &["rev-parse", "HEAD"]));
    assert_eq!(made.base_commit.len(), 40);
    assert_eq!(made.base_branch.as_deref(), Some("main"));
    assert_eq!(
        git(&made.worktree, &["rev-parse", "--abbrev-ref", "HEAD"]),
        "agent/s1"
    );
    assert_eq!(
        git(&made.worktree, &["rev-parse", "HEAD"]),
        made.base_commit
    );
    assert!(made.notices.is_empty(), "{:?}", made.notices);
}

#[test]
fn a_detached_head_records_no_base_branch() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    write(&root, "second.txt", "2");
    commit(&root, "second");
    git(&root, &["checkout", "--quiet", "--detach", "HEAD~1"]);
    let made = create_session(&cli(), &root, "s1").expect("created");
    assert_eq!(made.base_branch, None);
    assert_eq!(made.base_commit, git(&root, &["rev-parse", "HEAD"]));
    assert!(!made.worktree.join("second.txt").exists());
}

#[test]
fn a_repo_without_commits_cannot_start_a_session() {
    let scratch = scratch();
    let root = init(scratch.path(), "p");
    let error = create_session(&cli(), &root, "s1").expect_err("no commit");
    assert!(matches!(error, SessionError::NoCommits), "{error:?}");
    assert!(!root.join(".claude/worktrees/s1").exists());
}

#[test]
fn the_worktrees_folder_is_added_once_to_the_common_exclude_file() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    create_session(&cli(), &root, "s1").expect("first");
    create_session(&cli(), &root, "s2").expect("second");
    let text = exclude(&root);
    assert_eq!(text.matches(".claude/worktrees/").count(), 1, "{text}");
    assert_eq!(git(&root, &["status", "--porcelain"]), "");
}

#[test]
fn an_exclude_file_without_a_final_newline_keeps_its_last_line() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    fs::create_dir_all(root.join(".git/info")).expect("info");
    fs::write(root.join(".git/info/exclude"), "*.tmp").expect("exclude");
    create_session(&cli(), &root, "s1").expect("created");
    let text = exclude(&root);
    assert!(text.starts_with("*.tmp\n"), "{text}");
    assert!(text.contains("/.claude/worktrees/"), "{text}");
}

#[test]
fn nothing_is_written_when_the_folder_is_ignored_already() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    write(&root, ".gitignore", ".claude/worktrees/\n");
    commit(&root, "ignore");
    create_session(&cli(), &root, "s1").expect("created");
    assert!(!exclude(&root).contains("worktrees"), "{}", exclude(&root));
}

#[test]
fn a_tracked_gitignore_is_never_edited() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    write(&root, ".gitignore", "target/\n");
    commit(&root, "ignore");
    create_session(&cli(), &root, "s1").expect("created");
    assert_eq!(
        fs::read_to_string(root.join(".gitignore")).expect("file"),
        "target/\n"
    );
}

#[test]
fn from_a_linked_worktree_the_entry_goes_to_the_common_dir() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let linked = scratch.path().join("linked");
    git(
        &root,
        &[
            "worktree",
            "add",
            "--quiet",
            "-b",
            "other",
            linked.to_str().expect("utf8"),
        ],
    );
    create_session(&cli(), &linked, "s1").expect("created");
    assert!(
        exclude(&root).contains("/.claude/worktrees/"),
        "{}",
        exclude(&root)
    );
    assert!(linked.join(".claude/worktrees/s1/readme.txt").is_file());
}

#[test]
fn a_dirty_workspace_still_creates_the_session_with_a_notice() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    write(&root, "readme.txt", "changed\n");
    let made = create_session(&cli(), &root, "s1").expect("created");
    assert_eq!(
        made.notices,
        vec![SessionNotice::UncommittedChangesNotCarried]
    );
    assert_eq!(
        fs::read_to_string(made.worktree.join("readme.txt")).expect("file"),
        "hello\n"
    );
    assert!(made.notices[0].to_string().contains("uncommitted"));
}

#[test]
fn an_untracked_file_counts_as_a_change_but_an_ignored_one_does_not() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    write(&root, ".gitignore", "*.log\n");
    commit(&root, "ignore");
    write(&root, "x.log", "ignored");
    let clean = create_session(&cli(), &root, "s1").expect("created");
    assert!(clean.notices.is_empty(), "{:?}", clean.notices);
    write(&root, "new.txt", "untracked");
    let dirty = create_session(&cli(), &root, "s2").expect("created");
    assert_eq!(
        dirty.notices,
        vec![SessionNotice::UncommittedChangesNotCarried]
    );
}

#[test]
fn a_refused_name_creates_nothing() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    git(&root, &["branch", "agent/taken"]);
    let error = create_session(&cli(), &root, "taken").expect_err("refused");
    assert!(
        matches!(
            error,
            SessionError::Refused(NameRefusal::BranchTaken { .. })
        ),
        "{error:?}"
    );
    assert!(error.to_string().contains("agent/taken"));
    assert!(!root.join(".claude").exists());
    assert!(!exclude(&root).contains("worktrees"));
}

#[test]
fn a_branch_that_cannot_exist_beside_another_fails_with_git_s_reason() {
    // `agent` is a branch, so `agent/x` cannot be one.
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    git(&root, &["branch", "agent"]);
    let error = create_session(&cli(), &root, "x").expect_err("git refuses");
    assert!(matches!(error, SessionError::Git(_)), "{error:?}");
    assert!(!root.join(".claude/worktrees/x").exists());
}

// Done-when 4.

fn included(root: &Path, patterns: &str) {
    write(root, ".worktreeinclude", patterns);
}

fn files(paths: &[PathBuf]) -> Vec<String> {
    let mut names: Vec<String> = paths
        .iter()
        .map(|p| {
            p.components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/")
        })
        .collect();
    names.sort();
    names
}

#[test]
fn ignored_files_matching_worktreeinclude_are_copied_with_their_paths() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    write(&root, ".gitignore", ".env\n*.local\nsecrets/\nbuild/\n");
    write(&root, ".worktreeinclude", ".env\n*.local\nsecrets/\n");
    commit(&root, "setup");
    write(&root, ".env", "KEY=1");
    write(&root, "conf/app.local", "x");
    write(&root, "secrets/deep/token", "t");
    write(&root, "build/out.bin", "not included");
    let made = create_session(&cli(), &root, "s1").expect("created");
    let at = |p: &str| fs::read_to_string(made.worktree.join(p)).ok();
    assert_eq!(at(".env").as_deref(), Some("KEY=1"));
    assert_eq!(at("conf/app.local").as_deref(), Some("x"));
    assert_eq!(at("secrets/deep/token").as_deref(), Some("t"));
    assert_eq!(at("build/out.bin"), None);
    assert_eq!(
        files(&made.copied),
        [".env", "conf/app.local", "secrets/deep/token"]
    );
    assert!(made.notices.is_empty(), "{:?}", made.notices);
}

#[test]
fn a_matching_file_that_git_does_not_ignore_is_not_copied() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    included(&root, "*.cfg\n");
    commit(&root, "include");
    write(&root, "plain.cfg", "untracked and not ignored");
    let made = create_session(&cli(), &root, "s1").expect("created");
    assert!(!made.worktree.join("plain.cfg").exists());
    assert!(made.copied.is_empty());
}

#[test]
fn tracked_files_are_never_copied_even_when_ignored_and_matched() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    write(&root, ".gitignore", "*.env\n");
    write(&root, "tracked.env", "committed\n");
    included(&root, "*.env\n");
    commit(&root, "force");
    git(&root, &["add", "--force", "tracked.env"]);
    commit(&root, "track it");
    write(&root, "tracked.env", "edited locally\n");
    let made = create_session(&cli(), &root, "s1").expect("created");
    assert_eq!(
        fs::read_to_string(made.worktree.join("tracked.env")).expect("file"),
        "committed\n"
    );
    assert!(made.copied.is_empty(), "{:?}", made.copied);
}

#[test]
fn negations_in_worktreeinclude_leave_a_file_out() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    write(&root, ".gitignore", "*.env\n");
    included(&root, "*.env\n!prod.env\n");
    commit(&root, "setup");
    write(&root, "dev.env", "d");
    write(&root, "prod.env", "p");
    let made = create_session(&cli(), &root, "s1").expect("created");
    assert_eq!(files(&made.copied), ["dev.env"]);
    assert!(!made.worktree.join("prod.env").exists());
}

#[test]
fn a_folder_pattern_and_an_anchored_pattern_follow_gitignore_rules() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    write(&root, ".gitignore", "cache/\n*.key\n");
    included(&root, "/top.key\ncache/\n");
    commit(&root, "setup");
    write(&root, "top.key", "a");
    write(&root, "sub/top.key", "b");
    write(&root, "cache/x/y.dat", "c");
    let made = create_session(&cli(), &root, "s1").expect("created");
    assert_eq!(files(&made.copied), ["cache/x/y.dat", "top.key"]);
}

#[test]
fn no_worktreeinclude_copies_nothing() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    write(&root, ".gitignore", ".env\n");
    commit(&root, "ignore");
    write(&root, ".env", "k");
    let made = create_session(&cli(), &root, "s1").expect("created");
    assert!(made.copied.is_empty());
    assert!(!made.worktree.join(".env").exists());
}

#[test]
fn a_second_session_does_not_copy_files_of_the_first_worktree() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    write(
        &root,
        ".gitignore",
        "*\n!.gitignore\n!.worktreeinclude\n!readme.txt\n",
    );
    included(&root, "*\n");
    commit(&root, "everything is ignored");
    write(&root, ".env", "k");
    create_session(&cli(), &root, "s1").expect("first");
    let second = create_session(&cli(), &root, "s2").expect("second");
    assert_eq!(files(&second.copied), [".env"]);
    assert!(!second.worktree.join(".claude").exists());
}

#[cfg(unix)]
#[test]
fn a_symbolic_link_is_reported_not_copied() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    write(&root, ".gitignore", "link.env\n");
    included(&root, "link.env\n");
    commit(&root, "setup");
    std::os::unix::fs::symlink("readme.txt", root.join("link.env")).expect("link");
    let made = create_session(&cli(), &root, "s1").expect("created");
    assert!(made.copied.is_empty());
    assert!(
        matches!(made.notices.as_slice(), [SessionNotice::CopyFailed { path, .. }] if path == Path::new("link.env")),
        "{:?}",
        made.notices
    );
}

#[test]
fn an_absolute_hooks_path_comes_back_as_a_notice() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let hooks = scratch.path().join("hooks");
    fs::create_dir_all(&hooks).expect("hooks");
    let value = hooks.to_str().expect("utf8").to_owned();
    git(&root, &["config", "core.hooksPath", &value]);
    let made = create_session(&cli(), &root, "s1").expect("created");
    assert_eq!(
        made.notices,
        vec![SessionNotice::AbsoluteHooksPath { value }]
    );
}

#[test]
fn a_hooks_path_rooted_without_a_drive_is_absolute() {
    // Git for Windows reads `/x` and `\\x` as absolute even though `Path::is_absolute` does not.
    for value in ["/elsewhere/hooks", "\\elsewhere\\hooks"] {
        let scratch = scratch();
        let root = repo(scratch.path(), "p");
        git(&root, &["config", "core.hooksPath", value]);
        let made = create_session(&cli(), &root, "s1").expect("created");
        assert_eq!(
            made.notices,
            vec![SessionNotice::AbsoluteHooksPath {
                value: value.to_owned()
            }],
            "{value}"
        );
    }
}

#[test]
fn a_relative_or_missing_hooks_path_has_no_notice() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    // The fixture sets `.git/no-hooks`, a relative path.
    assert!(
        create_session(&cli(), &root, "s1")
            .expect("relative")
            .notices
            .is_empty()
    );
    git(&root, &["config", "--unset", "core.hooksPath"]);
    assert!(
        create_session(&cli(), &root, "s2")
            .expect("unset")
            .notices
            .is_empty()
    );
}

#[cfg(unix)]
fn failing_hook(root: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let hooks = root.join(".git/hooks-fail");
    fs::create_dir_all(&hooks).expect("hooks");
    let hook = hooks.join("post-checkout");
    fs::write(&hook, "#!/bin/sh\nexit 3\n").expect("hook");
    fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).expect("mode");
    git(root, &["config", "core.hooksPath", ".git/hooks-fail"]);
}

#[cfg(unix)]
#[test]
fn a_failing_hook_leaves_no_branch_no_folder_and_no_exclude_line_and_a_retry_works() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    failing_hook(&root);
    let error = create_session(&cli(), &root, "x").expect_err("the hook fails");
    assert!(matches!(error, SessionError::Git(_)), "{error:?}");
    assert_eq!(git(&root, &["branch", "--list", "agent/x"]), "");
    assert!(!root.join(".claude/worktrees").exists());
    assert!(!exclude(&root).contains("worktrees"));
    assert_eq!(
        git(&root, &["worktree", "list", "--porcelain"])
            .matches("worktree ")
            .count(),
        1
    );
    // The same name is free again.
    git(&root, &["config", "core.hooksPath", ".git/no-hooks"]);
    create_session(&cli(), &root, "x").expect("retry");
}

#[test]
fn a_refusal_by_git_leaves_no_exclude_line_and_no_folder() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    git(&root, &["branch", "agent"]);
    create_session(&cli(), &root, "x").expect_err("git refuses");
    assert!(!exclude(&root).contains("worktrees"));
    assert!(!root.join(".claude/worktrees").exists());
}

#[test]
fn a_re_included_folder_is_told_once_and_the_line_is_not_repeated() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    write(&root, ".gitignore", "!/.claude/worktrees/\n");
    commit(&root, "re-include");
    let first = create_session(&cli(), &root, "s1").expect("first");
    assert!(
        matches!(
            first.notices.as_slice(),
            [SessionNotice::ExcludeNotWritten { .. }]
        ),
        "{:?}",
        first.notices
    );
    let second = create_session(&cli(), &root, "s2").expect("second");
    assert!(
        second
            .notices
            .iter()
            .any(|n| matches!(n, SessionNotice::ExcludeNotWritten { .. }))
    );
    assert_eq!(
        exclude(&root).matches("/.claude/worktrees/").count(),
        1,
        "{}",
        exclude(&root)
    );
}

#[test]
fn the_preview_tells_the_base_and_the_notices_creation_will_give() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    // A tag with the branch's name: a short ref would answer `heads/main`.
    git(&root, &["tag", "main"]);
    write(&root, "loose.txt", "not committed");
    git(&root, &["config", "core.hooksPath", "/elsewhere/hooks"]);
    let seen = preview(&cli(), &root);
    assert_eq!(seen.branch.as_deref(), Some("main"));
    assert_eq!(
        seen.hash.as_deref(),
        Some(git(&root, &["rev-parse", "--short=7", "HEAD"]).as_str())
    );
    let made = create_session(&cli(), &root, "s1").expect("created");
    assert_eq!(seen.notices, made.notices);
}
