//! A checkout whose only change is the metrics ledger: refused naming it, and the ledger committed alone before a
//! session is merged (T11, done-when 9, Q-290).
#![cfg_attr(not(unix), allow(dead_code, unused_imports))]

mod common;

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use common::{commit, git, repo, scratch, try_git, write};
use gvade_core::git::session_merge::{SessionMergeError, commit_ledger, merge_session, mergeable};
use gvade_core::git::{GitCli, GitError, Trust};
use gvade_core::interpreters::Lookup;
use gvade_core::job::{JobError, Jobs};
use gvade_core::session::{SessionRecord, SessionState, create_session};

const LEDGER: &str = "docs/metrics/ledger.jsonl";

/// A repo whose `main` holds the settings (none when `None`) and the ledger at `ledger`, with the ledger changed
/// since, and an ended session cut from `branch` with a commit of its own.
fn project(
    parent: &Path,
    settings: Option<&str>,
    ledger: &str,
    branch: &str,
) -> (PathBuf, SessionRecord) {
    let root = repo(parent, "work");
    if let Some(settings) = settings {
        write(&root, ".claude/gw.json", settings);
    }
    write(&root, ledger, "one\n");
    commit(&root, "settings and ledger\n\nRefs: T7, T8");
    if branch != "main" {
        git(&root, &["switch", "--quiet", "-c", branch]);
    }
    let made = create_session(&GitCli::default(), &root, "s1").expect("a session");
    write(&made.worktree, "session.txt", "session\n");
    commit(&made.worktree, "session work");
    let record = SessionRecord {
        id: "id-1".to_owned(),
        name: made.name,
        agent: "claude".to_owned(),
        workspace_root: root.clone(),
        worktree: made.worktree,
        branch: made.branch,
        base_commit: made.base_commit,
        base_branch: made.base_branch,
        created: SystemTime::UNIX_EPOCH,
        ended: Some(SystemTime::UNIX_EPOCH),
        state: Some(SessionState::Ended),
        agent_session_id: None,
    };
    write(&root, ledger, "one\ntwo\n");
    (root, record)
}

fn head(root: &Path) -> String {
    git(root, &["rev-parse", "HEAD"])
}

fn status(root: &Path) -> String {
    git(root, &["status", "--porcelain", "--untracked-files=all"])
}

fn run(record: &SessionRecord, jobs: &Jobs) -> Result<String, SessionMergeError> {
    let root = &record.workspace_root;
    commit_ledger(&GitCli::default(), common::trusted(root), jobs, record)
}

/// The reason the ledger is not committed; nothing moved.
fn refused(record: &SessionRecord) -> SessionMergeError {
    let root = &record.workspace_root;
    let before = (head(root), status(root));
    let error = run(record, &Jobs::new()).expect_err("refused");
    assert_eq!((head(root), status(root)), before);
    error
}

fn asked(record: &SessionRecord) -> SessionMergeError {
    mergeable(&GitCli::default(), record, Trust::Trusted).expect_err("refused")
}

#[test]
fn a_ledger_only_change_is_refused_naming_the_ledger() {
    let dir = scratch();
    let (root, record) = project(dir.path(), Some("{}"), LEDGER, "main");
    let error = asked(&record);
    assert!(
        matches!(&error, SessionMergeError::DirtyLedger { path } if path == LEDGER),
        "{error}"
    );
    assert!(error.to_string().contains(LEDGER), "{error}");
    let merged = merge_session(
        &GitCli::default(),
        common::trusted(&root),
        &Jobs::new(),
        &record,
        &Lookup::from_env(),
        "Merge it",
        |_| {},
    )
    .map(|job| job.wait())
    .expect_err("refused");
    assert_eq!(merged.to_string(), error.to_string());
}

#[test]
fn the_ledger_alone_is_committed_with_the_workflows_message() {
    for (settings, ledger, message) in [
        (
            "{}",
            LEDGER,
            "chore(T7): commit the metrics ledger before merging agent/s1\n\nRefs: T7, T8\nNext: Merge agent/s1",
        ),
        (
            r#"{"languages": {"docs": {"primary": "es"}}, "metrics": {"ledger": "./log//l.jsonl"}}"#,
            "log/l.jsonl",
            "chore(T7): commitea el ledger de métricas antes de fusionar agent/s1\n\nRefs: T7, T8\nSiguiente: Fusionar agent/s1",
        ),
    ] {
        let dir = scratch();
        let (root, record) = project(dir.path(), Some(settings), ledger, "main");
        let before = head(&root);
        let sha = run(&record, &Jobs::new()).expect("committed");
        assert_eq!(sha, head(&root));
        assert_eq!(git(&root, &["rev-parse", "HEAD^"]), before);
        assert_eq!(git(&root, &["log", "-1", "--format=%B"]), message);
        assert_eq!(
            git(&root, &["show", "--name-only", "--format=", "HEAD"]),
            ledger
        );
        assert_eq!(status(&root), "");
        mergeable(&GitCli::default(), &record, Trust::Trusted).expect("mergeable");
    }
}

#[test]
fn the_ledger_is_an_ordinary_change_without_the_workflow_or_commit_ledger() {
    for settings in [None, Some(r#"{"metrics": {"commitLedger": false}}"#)] {
        let dir = scratch();
        let (_, record) = project(dir.path(), settings, LEDGER, "main");
        let error = asked(&record);
        assert!(
            matches!(error, SessionMergeError::Dirty { files: 1 }),
            "{settings:?}: {error}"
        );
        let error = refused(&record);
        assert!(
            matches!(error, SessionMergeError::Dirty { files: 1 }),
            "{settings:?}: {error}"
        );
    }
}

#[test]
fn another_change_beside_the_ledger_refuses_the_commit() {
    for staged in [false, true] {
        let dir = scratch();
        let (root, record) = project(dir.path(), Some("{}"), LEDGER, "main");
        write(&root, "readme.txt", "changed\n");
        if staged {
            git(&root, &["add", "readme.txt"]);
        }
        let error = refused(&record);
        assert!(
            matches!(error, SessionMergeError::Dirty { files: 2 }),
            "{error}"
        );
    }
}

#[test]
fn nothing_is_committed_when_the_checkout_cannot_be_merged_into() {
    let dir = scratch();
    let (root, record) = project(dir.path(), Some("{}"), LEDGER, "main");

    let jobs = Jobs::new();
    let mut hold = std::process::Command::new("git");
    hold.args(["-c", "alias.hold=!sleep 30", "hold"])
        .current_dir(&root);
    let held = jobs.start(&root, "check", hold, |_| {}).expect("a job");
    let before = head(&root);
    let error = run(&record, &jobs).expect_err("refused");
    held.cancel();
    held.wait();
    assert!(
        matches!(&error, SessionMergeError::Job(JobError::Busy { running }) if running == "check"),
        "{error}"
    );
    assert_eq!(head(&root), before);

    let error = commit_ledger(
        &GitCli::default(),
        common::trusted(&record.worktree),
        &Jobs::new(),
        &record,
    )
    .expect_err("refused");
    assert!(
        matches!(&error, SessionMergeError::Git(GitError::Untrusted { reason, .. }) if reason.contains("not for this checkout")),
        "{error}"
    );
    assert_eq!(head(&root), before);

    git(&root, &["checkout", "--", LEDGER]);
    let error = refused(&record);
    assert!(
        matches!(error, SessionMergeError::NoLedgerChange),
        "{error}"
    );

    git(&root, &["switch", "--quiet", "-c", "side"]);
    write(&root, "readme.txt", "side\n");
    commit(&root, "side");
    git(&root, &["switch", "--quiet", "main"]);
    write(&root, "readme.txt", "main\n");
    commit(&root, "main");
    assert!(!try_git(&root, &["merge", "side"]).status.success());
    write(&root, LEDGER, "three\n");
    let error = refused(&record);
    assert!(
        matches!(error, SessionMergeError::MergeInProgress),
        "{error}"
    );
}

#[test]
fn a_ledger_without_a_task_id_is_not_committed_when_refs_are_required() {
    let dir = scratch();
    let (root, record) = project(dir.path(), Some(r#"{"commitRefs": true}"#), LEDGER, "main");
    // The only `Refs:` is taken out of the history.
    git(
        &root,
        &["commit", "--quiet", "--amend", "--only", "-m", "no ids"],
    );
    let error = refused(&record);
    assert!(
        matches!(&error, SessionMergeError::LedgerNeedsRefs { path } if path == LEDGER),
        "{error}"
    );
    assert!(error.to_string().contains("Refs:"), "{error}");
}

#[test]
fn a_spike_branch_commits_the_ledger_without_ids() {
    let dir = scratch();
    let (root, record) = project(
        dir.path(),
        Some(r#"{"commitRefs": true}"#),
        LEDGER,
        "spike/x",
    );
    run(&record, &Jobs::new()).expect("committed");
    assert_eq!(
        git(&root, &["log", "-1", "--format=%B"]),
        "chore: commit the metrics ledger before merging agent/s1\n\nNext: Merge agent/s1"
    );
}

#[cfg(unix)]
#[test]
fn a_hooks_refusal_comes_back_with_its_words() {
    use std::os::unix::fs::PermissionsExt;

    let dir = scratch();
    let (root, record) = project(dir.path(), Some("{}"), LEDGER, "main");
    write(
        &root,
        ".git/no-hooks/commit-msg",
        "#!/bin/sh\necho 'hook says no' >&2\nexit 1\n",
    );
    std::fs::set_permissions(
        root.join(".git/no-hooks/commit-msg"),
        std::fs::Permissions::from_mode(0o755),
    )
    .expect("runnable");
    let before = head(&root);
    let error = run(&record, &Jobs::new()).expect_err("refused");
    assert!(
        matches!(&error, SessionMergeError::CommitRefused { output } if output.contains("hook says no")),
        "{error}"
    );
    assert_eq!(head(&root), before);
}
