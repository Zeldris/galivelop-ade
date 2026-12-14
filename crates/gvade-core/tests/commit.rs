//! Committing what is accepted in a session's worktree, and the prefilled message, on real repositories.
#![cfg_attr(not(unix), allow(dead_code, unused_imports))]

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::*;
use gvade_core::commit::{self, CommitError};
use gvade_core::git::GitCli;

fn cli() -> GitCli {
    GitCli::default()
}

/// Writes an executable hook `name` where the fixtures point `core.hooksPath`.
fn hook(root: &Path, name: &str, script: &str) -> PathBuf {
    let path = root.join(".git/no-hooks").join(name);
    fs::create_dir_all(path.parent().expect("the hooks folder")).expect("the hooks folder");
    fs::write(&path, script).expect("the hook");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).expect("an executable hook");
        exec_ready(&path);
    }
    path
}

const TEN_LINES: &str = "1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n";

#[test]
fn only_the_accepted_hunks_are_committed_and_the_pending_ones_stay() {
    let temp = scratch();
    let root = init(temp.path(), "repo");
    write(&root, "lines.txt", TEN_LINES);
    commit(&root, "first");
    // The first hunk accepted, then a second, far enough to be its own hunk, left pending.
    write(&root, "lines.txt", &TEN_LINES.replace("1\n", "one\n"));
    git(&root, &["add", "lines.txt"]);
    write(
        &root,
        "lines.txt",
        &TEN_LINES.replace("1\n", "one\n").replace("10\n", "ten\n"),
    );
    write(&root, "new.txt", "untracked\n");

    let sha =
        commit::commit(&cli(), common::trusted(&root), &root, "T9: first line").expect("a commit");

    assert_eq!(sha, git(&root, &["rev-parse", "HEAD"]));
    assert_eq!(git(&root, &["log", "-1", "--format=%s"]), "T9: first line");
    assert_eq!(
        git(&root, &["show", "HEAD:lines.txt"]),
        TEN_LINES.replace("1\n", "one\n").trim_end()
    );
    assert_eq!(git(&root, &["diff", "--cached", "--name-only"]), "");
    let pending = git(&root, &["diff", "-U0", "lines.txt"]);
    assert!(pending.contains("-10\n+ten"), "{pending}");
    assert!(!pending.contains("+one"), "{pending}");
    assert_eq!(
        git(&root, &["status", "--porcelain", "--", "new.txt"]),
        "?? new.txt"
    );
}

#[test]
fn nothing_accepted_is_refused_before_git_runs() {
    let temp = scratch();
    let root = repo(temp.path(), "repo");
    write(&root, "readme.txt", "changed but pending\n");
    write(&root, "new.txt", "untracked\n");
    let marker = root.join(".git/hook-ran");
    hook(&root, "pre-commit", "#!/bin/sh\ntouch .git/hook-ran\n");
    let head = git(&root, &["rev-parse", "HEAD"]);

    let error =
        commit::commit(&cli(), common::trusted(&root), &root, "T9: nothing").expect_err("refused");

    assert!(matches!(error, CommitError::NothingAccepted), "{error:?}");
    assert!(error.to_string().contains("nothing is accepted"), "{error}");
    assert!(!marker.exists(), "git commit ran its hook");
    assert_eq!(git(&root, &["rev-parse", "HEAD"]), head);
}

#[test]
fn a_refusing_commit_msg_hook_comes_back_with_its_output() {
    let temp = scratch();
    let root = repo(temp.path(), "repo");
    hook(
        &root,
        "commit-msg",
        "#!/bin/sh\necho 'hook says: no task id'\necho 'hook error: refused by policy' >&2\nexit 1\n",
    );
    write(&root, "readme.txt", "accepted\n");
    git(&root, &["add", "readme.txt"]);
    let head = git(&root, &["rev-parse", "HEAD"]);

    let error = commit::commit(&cli(), common::trusted(&root), &root, "no id")
        .expect_err("refused by the hook");

    let CommitError::Refused { output } = &error else {
        panic!("{error:?}");
    };
    assert!(output.contains("hook says: no task id"), "{output}");
    assert!(output.contains("hook error: refused by policy"), "{output}");
    assert_eq!(git(&root, &["rev-parse", "HEAD"]), head);
    assert_eq!(
        git(&root, &["diff", "--cached", "--name-only"]),
        "readme.txt"
    );
}

#[test]
fn the_first_commit_of_a_branch_without_commits_is_made() {
    let temp = scratch();
    let root = init(temp.path(), "repo");
    write(&root, "a.txt", "a\n");
    write(&root, "b.txt", "b\n");
    git(&root, &["add", "a.txt"]);

    commit::commit(&cli(), common::trusted(&root), &root, "first").expect("a commit");

    assert_eq!(git(&root, &["ls-tree", "--name-only", "HEAD"]), "a.txt");
}

#[test]
fn nothing_accepted_on_a_branch_without_commits_is_refused() {
    let temp = scratch();
    let root = init(temp.path(), "repo");
    write(&root, "a.txt", "a\n");

    let error =
        commit::commit(&cli(), common::trusted(&root), &root, "first").expect_err("refused");

    assert!(matches!(error, CommitError::NothingAccepted), "{error:?}");
}

/// Starts a merge of `side` into the checkout at `root` that stops on a conflict in `readme.txt`.
fn conflicted_merge(root: &Path) {
    git(root, &["switch", "--quiet", "-c", "side"]);
    write(root, "readme.txt", "theirs\n");
    commit(root, "theirs");
    git(root, &["switch", "--quiet", "-"]);
    write(root, "readme.txt", "ours\n");
    commit(root, "ours");
    let status = std::process::Command::new("git")
        .current_dir(root)
        .args(["merge", "--quiet", "side"])
        .output()
        .expect("git runs")
        .status;
    assert!(!status.success(), "the merge must conflict");
}

#[test]
fn a_merge_resolved_to_head_is_concluded() {
    let temp = scratch();
    let root = repo(temp.path(), "repo");
    conflicted_merge(&root);
    write(&root, "readme.txt", "ours\n");
    git(&root, &["add", "readme.txt"]);
    let theirs = git(&root, &["rev-parse", "side"]);

    commit::commit(&cli(), common::trusted(&root), &root, "Merge side").expect("a commit");

    assert_eq!(git(&root, &["rev-parse", "HEAD^2"]), theirs);
    assert_eq!(git(&root, &["diff", "HEAD^1", "HEAD"]), "");
    assert!(!root.join(".git/MERGE_HEAD").exists());
}

#[test]
fn a_merge_resolved_to_head_is_concluded_in_a_linked_worktree() {
    let temp = scratch();
    let main = repo(temp.path(), "repo");
    let root = temp.path().join("linked");
    let path = root.to_str().expect("a path");
    git(&main, &["worktree", "add", "--quiet", "-b", "work", path]);
    conflicted_merge(&root);
    write(&root, "readme.txt", "ours\n");
    git(&root, &["add", "readme.txt"]);
    let theirs = git(&root, &["rev-parse", "side"]);

    commit::commit(&cli(), common::trusted(&root), &root, "Merge side").expect("a commit");

    assert_eq!(git(&root, &["rev-parse", "HEAD^2"]), theirs);
}

#[test]
fn a_merge_with_unresolved_conflicts_is_refused_by_git() {
    let temp = scratch();
    let root = repo(temp.path(), "repo");
    conflicted_merge(&root);
    let head = git(&root, &["rev-parse", "HEAD"]);

    let error =
        commit::commit(&cli(), common::trusted(&root), &root, "Merge side").expect_err("refused");

    let CommitError::Refused { output } = error else {
        panic!("{error:?}");
    };
    // The line git lists each unmerged path with; its message is in the language of the person.
    assert!(output.contains("U\treadme.txt"), "{output}");
    assert_eq!(git(&root, &["rev-parse", "HEAD"]), head);
    assert!(root.join(".git/MERGE_HEAD").exists());
}

fn log_with_task(task: &str) -> String {
    format!(
        "# Log\n\n## Current state\n\n| Field | Value |\n|---|---|\n| **Branch** | `t9` |\n| **Phase / task** | {task} |\n"
    )
}

#[test]
fn a_plain_repo_gets_an_empty_message() {
    let temp = scratch();
    let root = repo(temp.path(), "repo");

    assert_eq!(commit::prefilled_message(&root), "");
}

#[test]
fn a_workflow_repo_gets_the_task_in_progress() {
    let temp = scratch();
    let root = repo(temp.path(), "repo");
    write(&root, ".claude/gw.json", "{\"log\": \"docs/handoff.md\"}\n");
    write(
        &root,
        "docs/handoff.md",
        &log_with_task("`0.1`. T4 and T5 done. In progress: **T9** (diff view)"),
    );

    assert_eq!(commit::prefilled_message(&root), "T9: ");
}

#[test]
fn a_conventional_workflow_repo_gets_a_type_and_the_task() {
    let temp = scratch();
    let root = repo(temp.path(), "repo");
    write(
        &root,
        ".claude/gw.json",
        "{\"commitFormat\": \"conventional\"}\n",
    );
    write(&root, "docs/handoff.md", &log_with_task("T12 — the log"));

    assert_eq!(commit::prefilled_message(&root), "type(T12): ");
}

#[test]
fn a_workflow_log_without_a_task_id_gets_an_empty_message() {
    let temp = scratch();
    let root = repo(temp.path(), "repo");
    write(&root, ".claude/gw.json", "{}\n");
    write(&root, "docs/handoff.md", &log_with_task("setting up"));

    assert_eq!(commit::prefilled_message(&root), "");
}

#[test]
fn a_repo_without_gw_json_gets_an_empty_message_even_with_a_log() {
    let temp = scratch();
    let root = repo(temp.path(), "repo");
    write(&root, "docs/handoff.md", &log_with_task("In progress: T9"));

    assert_eq!(commit::prefilled_message(&root), "");
}

#[test]
fn hooks_run_without_the_query_only_settings() {
    let temp = scratch();
    let root = repo(temp.path(), "repo");
    hook(
        &root,
        "pre-commit",
        "#!/bin/sh\n{ echo \"protocol=[${GIT_ALLOW_PROTOCOL-unset}]\"; echo \"lazy=[${GIT_NO_LAZY_FETCH-unset}]\"; echo \"config=[${GIT_CONFIG_PARAMETERS-}]\"; } > .git/hook-env.txt\n",
    );
    write(&root, "readme.txt", "accepted\n");
    git(&root, &["add", "readme.txt"]);

    commit::commit(&cli(), common::trusted(&root), &root, "T9: env").expect("a commit");

    let env = fs::read_to_string(root.join(".git/hook-env.txt")).expect("the hook ran");
    assert!(env.contains("protocol=[unset]"), "{env}");
    assert!(env.contains("lazy=[unset]"), "{env}");
    // `core.fsmonitor` stays off for the hooks' own git calls: a config file in the tree can name a program there.
    assert!(
        env.contains("core.fsmonitor") && env.contains("false"),
        "{env}"
    );
}

#[cfg(unix)]
#[test]
fn a_hook_that_clones_over_file_transport_lets_the_commit_through() {
    let temp = scratch();
    let root = repo(temp.path(), "repo");
    let source = repo(temp.path(), "source");
    hook(
        &root,
        "pre-commit",
        &format!(
            "#!/bin/sh\nunset GIT_INDEX_FILE GIT_DIR GIT_WORK_TREE\ngit clone --quiet \"file://{}\" .git/cloned || exit 1\n",
            source.display()
        ),
    );
    write(&root, "readme.txt", "accepted\n");
    git(&root, &["add", "readme.txt"]);

    commit::commit(&cli(), common::trusted(&root), &root, "T9: clone").expect("a commit");

    assert!(root.join(".git/cloned/readme.txt").is_file());
}

#[test]
fn a_message_longer_than_a_command_line_argument_is_kept_whole() {
    let temp = scratch();
    let root = repo(temp.path(), "repo");
    write(&root, "readme.txt", "accepted\n");
    git(&root, &["add", "readme.txt"]);
    // Past Linux's 128 KiB limit for one argument and Windows' 32 KiB command line.
    let body = "a line of the body\n".repeat(10_000);
    let message = format!("T9: long\n\n{body}");

    commit::commit(&cli(), common::trusted(&root), &root, &message).expect("a commit");

    assert_eq!(
        git(&root, &["log", "-1", "--format=%B"]),
        message.trim_end()
    );
}
