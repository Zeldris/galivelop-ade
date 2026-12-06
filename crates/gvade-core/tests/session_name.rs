//! Done-when 2 of T7: the name and the branch of a session, and why a name is refused.

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::*;
use gvade_core::git::GitCli;
use gvade_core::session::{NameRefusal, SessionError, branch_for, check_name, suggested_name};

fn cli() -> GitCli {
    GitCli::default()
}

fn refused(root: &Path, name: &str) -> NameRefusal {
    match check_name(&cli(), root, name) {
        Err(SessionError::Refused(refusal)) => refusal,
        other => panic!("{name}: {other:?}"),
    }
}

fn workflow_repo(parent: &Path, task: &str, agent: &str) -> PathBuf {
    let root = repo(parent, "wf");
    write(
        &root,
        ".claude/gw.json",
        &format!("{{\"branchPrefixes\": {{\"agent\": {agent}}}}}"),
    );
    write(
        &root,
        "docs/handoff.md",
        &format!(
            "# Log\n\n## Current state\n\n| Field | Value |\n|---|---|\n| **Task** | {task} |\n"
        ),
    );
    root
}

#[test]
fn outside_a_workflow_repo_the_name_is_s1_and_the_branch_agent_slash_name() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    assert_eq!(suggested_name(&cli(), &root), "s1");
    assert_eq!(branch_for(&root, "s1"), "agent/s1");
    assert_eq!(check_name(&cli(), &root, "s1").expect("free"), "agent/s1");
}

#[test]
fn the_suggested_number_is_the_lowest_unused_by_branch_or_folder() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    git(&root, &["branch", "agent/s1"]);
    fs::create_dir_all(root.join(".claude/worktrees/s2")).expect("folder");
    assert_eq!(suggested_name(&cli(), &root), "s3");
}

#[test]
fn a_workflow_repo_prefills_the_task_id_and_uses_its_agent_prefix() {
    let scratch = scratch();
    let root = workflow_repo(
        scratch.path(),
        "`0.1`. T7 (sessions) in design",
        r#"["worktree-agent-*", "agent/*"]"#,
    );
    assert_eq!(suggested_name(&cli(), &root), "T7-");
    assert_eq!(branch_for(&root, "T7-core"), "agent/T7-core");
}

#[test]
fn another_agent_prefix_is_read_from_the_settings() {
    let scratch = scratch();
    let root = workflow_repo(scratch.path(), "F0", r#"["bot/*"]"#);
    assert_eq!(suggested_name(&cli(), &root), "F0-");
    assert_eq!(branch_for(&root, "F0-x"), "bot/F0-x");
}

#[test]
fn a_workflow_repo_without_a_task_id_falls_back_to_s_n() {
    let scratch = scratch();
    let root = workflow_repo(scratch.path(), "nothing yet", r#"["agent/*"]"#);
    assert_eq!(suggested_name(&cli(), &root), "s1");
}

#[test]
fn the_branch_task_id_wins_when_the_log_names_it() {
    let scratch = scratch();
    let root = workflow_repo(scratch.path(), "T6 done, T37 next", r#"["agent/*"]"#);
    git(
        &root,
        &["checkout", "--quiet", "-b", "t37-answer-questions"],
    );
    assert_eq!(suggested_name(&cli(), &root), "T37-");
}

#[test]
fn the_log_wins_when_it_does_not_name_the_branch_id() {
    let scratch = scratch();
    let root = workflow_repo(scratch.path(), "T7 in design", r#"["agent/*"]"#);
    git(&root, &["checkout", "--quiet", "-b", "f0-ddd"]);
    assert_eq!(suggested_name(&cli(), &root), "T7-");
    // A longer id is not the same word.
    git(&root, &["checkout", "--quiet", "-b", "t7-x"]);
    assert_eq!(suggested_name(&cli(), &root), "T7-");
    git(&root, &["checkout", "--quiet", "-b", "t77-x"]);
    assert_eq!(suggested_name(&cli(), &root), "T7-");
}

#[test]
fn a_branch_id_without_any_id_in_the_log_gives_s_n() {
    let scratch = scratch();
    let root = workflow_repo(scratch.path(), "nothing yet", r#"["agent/*"]"#);
    git(&root, &["checkout", "--quiet", "-b", "t7-x"]);
    assert_eq!(suggested_name(&cli(), &root), "s1");
}

#[test]
fn windows_reserved_names_are_refused_with_the_reason() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    for bad in ["CON", "nul", "Aux.txt", "com1", "LPT9", "prn.x.y"] {
        let found = refused(&root, bad);
        assert!(matches!(found, NameRefusal::NotAFolderName { .. }), "{bad}");
        assert!(found.to_string().contains("Windows"), "{found}");
    }
    for fine in ["com0", "com10", "console", "lpt"] {
        assert!(check_name(&cli(), &root, fine).is_ok(), "{fine}");
    }
}

#[test]
fn git_failing_to_run_is_a_git_error_not_a_refusal() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let nogit = GitCli::with_program(scratch.path().join("no-such-git"));
    let error = check_name(&nogit, &root, "ok").expect_err("git is missing");
    assert!(matches!(error, SessionError::Git(_)), "{error:?}");
}

#[test]
fn a_branch_without_an_id_falls_back_to_the_log() {
    let scratch = scratch();
    let root = workflow_repo(scratch.path(), "T6 done", r#"["agent/*"]"#);
    for branch in ["main", "develop", "version/0.1.0"] {
        git(&root, &["checkout", "--quiet", "-B", branch]);
        assert_eq!(suggested_name(&cli(), &root), "T6-", "{branch}");
    }
}

#[test]
fn a_detached_head_falls_back_to_the_log() {
    let scratch = scratch();
    let root = workflow_repo(scratch.path(), "T6 done", r#"["agent/*"]"#);
    git(&root, &["checkout", "--quiet", "--detach"]);
    assert_eq!(suggested_name(&cli(), &root), "T6-");
}

#[test]
fn a_broken_settings_file_gives_the_default_prefix() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    write(&root, ".claude/gw.json", "{ not json");
    assert_eq!(branch_for(&root, "x"), "agent/x");
}

#[test]
fn a_name_is_refused_with_its_reason() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let refusal = |name: &str| refused(&root, name);
    assert_eq!(refusal("   "), NameRefusal::Empty);
    for bad in ["a/b", "..", "a:b", "end.", "a\\b", "a?b"] {
        let found = refusal(bad);
        assert!(
            matches!(found, NameRefusal::NotAFolderName { .. }),
            "{bad}: {found:?}"
        );
    }
    for bad in [
        "a b", "a..b", "x.lock", "a~b", "a^b", "a[b", "a@{b", ".hidden",
    ] {
        let found = refusal(bad);
        assert!(
            matches!(found, NameRefusal::InvalidBranch { .. }),
            "{bad}: {found:?}"
        );
    }
    let spaced = refusal("a b").to_string();
    assert!(spaced.contains("space"), "{spaced}");
    let dots = refusal("a..b").to_string();
    assert!(dots.contains("`..`"), "{dots}");
}

#[test]
fn a_taken_branch_is_refused_naming_it() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    git(&root, &["branch", "agent/taken"]);
    let found = refused(&root, "taken");
    assert_eq!(
        found,
        NameRefusal::BranchTaken {
            branch: "agent/taken".into()
        }
    );
    assert!(found.to_string().contains("agent/taken"));
}

#[test]
fn a_taken_folder_is_refused_naming_it() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    fs::create_dir_all(root.join(".claude/worktrees/there")).expect("folder");
    let found = refused(&root, "there");
    assert!(
        matches!(found, NameRefusal::FolderTaken { .. }),
        "{found:?}"
    );
    assert!(found.to_string().contains("there"));
}
