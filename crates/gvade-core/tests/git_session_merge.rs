//! Merging an ended agent session into its base branch (T11, done-when 9).
#![cfg_attr(not(unix), allow(dead_code, unused_imports))]

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::SystemTime;

use common::{commit, git, repo, scratch, try_git, write};
use gvade_core::git::merge::{abort_merge, undoable_merge};
use gvade_core::git::session_merge::{
    Left, SessionMergeError, merge_message, merge_session, mergeable, settle_merged_session,
};
use gvade_core::git::{GitCli, GitError, Trust};
use gvade_core::interpreters::{Interpreter, Lookup, MissingInterpreter};
use gvade_core::job::{JobError, JobResult, Jobs};
use gvade_core::session::{SessionRecord, SessionState, create_session};
use gvade_core::state::AppState;

/// An ended session of `root` with one commit of its own, which writes `file`.
fn session(root: &Path, file: &str) -> SessionRecord {
    let made = create_session(&GitCli::default(), root, "s1").expect("a session");
    write(&made.worktree, file, "session\n");
    commit(&made.worktree, "session work");
    SessionRecord {
        id: "id-1".to_owned(),
        name: made.name,
        agent: "claude".to_owned(),
        workspace_root: root.to_owned(),
        worktree: made.worktree,
        branch: made.branch,
        base_commit: made.base_commit,
        base_branch: made.base_branch,
        created: SystemTime::UNIX_EPOCH,
        ended: Some(SystemTime::UNIX_EPOCH),
        state: Some(SessionState::Ended),
        agent_session_id: None,
    }
}

fn plain(parent: &Path) -> (PathBuf, SessionRecord) {
    let root = repo(parent, "work");
    let record = session(&root, "session.txt");
    (root, record)
}

fn head(root: &Path) -> String {
    git(root, &["rev-parse", "HEAD"])
}

fn start(
    record: &SessionRecord,
    jobs: &Jobs,
    message: &str,
    lookup: &Lookup,
) -> Result<JobResult, SessionMergeError> {
    merge_session(
        &GitCli::default(),
        common::trusted(&record.workspace_root),
        jobs,
        record,
        lookup,
        message,
        |_| {},
    )
    .map(|job| job.wait())
}

fn merge(record: &SessionRecord, jobs: &Jobs, message: &str) -> JobResult {
    start(record, jobs, message, &Lookup::from_env()).expect("a job")
}

/// The reason `record` is not merged, the same from the question and from the call; nothing moved.
fn refused(record: &SessionRecord) -> SessionMergeError {
    let root = &record.workspace_root;
    let before = head(root);
    let jobs = Jobs::new();
    let error = start(record, &jobs, "Merge it", &Lookup::from_env()).expect_err("refused");
    let asked = mergeable(&GitCli::default(), record, Trust::Trusted).expect_err("refused");
    assert_eq!(error.to_string(), asked.to_string());
    assert_eq!(head(root), before);
    assert_eq!(jobs.running(root), None);
    error
}

fn settle(record: &SessionRecord) -> (Left, bool) {
    let mut app = AppState::default();
    app.add_session(record.clone());
    let left = settle_merged_session(&GitCli::default(), &mut app, record).expect("settled");
    (left, app.session(&record.id).is_some())
}

const BOTH: Left = Left {
    worktree: true,
    branch: true,
};

#[test]
fn an_ended_session_is_merged_with_a_merge_commit_and_its_worktree_stays() {
    let dir = scratch();
    let (root, record) = plain(dir.path());
    let before = head(&root);
    mergeable(&GitCli::default(), &record, Trust::Trusted).expect("mergeable");
    let jobs = Jobs::new();
    let result = merge(&record, &jobs, "Merge it\n\nbody");
    assert!(result.success(), "{:?}", result.last_lines);
    assert_eq!(
        git(&root, &["log", "-1", "--format=%B"]),
        "Merge it\n\nbody"
    );
    assert_eq!(git(&root, &["rev-parse", "HEAD^1"]), before);
    assert_eq!(
        git(&root, &["rev-parse", "HEAD^2"]),
        git(&root, &["rev-parse", &record.branch])
    );
    assert_eq!(settle(&record), (BOTH, true));
    assert!(record.worktree.join("session.txt").exists());
    assert_eq!(
        undoable_merge(&GitCli::default(), &jobs, &root).unwrap(),
        head(&root)
    );
}

#[test]
fn a_session_that_has_not_ended_is_refused() {
    let dir = scratch();
    let (_, mut record) = plain(dir.path());
    record.ended = None;
    record.state = Some(SessionState::Working);
    let error = refused(&record);
    assert!(matches!(error, SessionMergeError::NotEnded), "{error}");
}

#[test]
fn a_session_without_a_base_branch_is_refused() {
    let dir = scratch();
    let (_, mut record) = plain(dir.path());
    record.base_branch = None;
    let error = refused(&record);
    assert!(matches!(error, SessionMergeError::NoBaseBranch), "{error}");
}

#[test]
fn a_checkout_off_the_base_branch_is_refused() {
    let dir = scratch();
    let (root, record) = plain(dir.path());
    git(&root, &["switch", "--quiet", "-c", "other"]);
    let error = refused(&record);
    assert!(
        matches!(&error, SessionMergeError::OtherBranch { base, current } if base == "main" && current == "other"),
        "{error}"
    );
    git(&root, &["switch", "--quiet", "--detach"]);
    let error = refused(&record);
    assert!(
        matches!(error, SessionMergeError::Detached { .. }),
        "{error}"
    );
}

#[test]
fn a_dirty_checkout_is_refused() {
    for file in ["readme.txt", "untracked.txt"] {
        let dir = scratch();
        let (root, record) = plain(dir.path());
        write(&root, file, "dirty\n");
        let error = refused(&record);
        assert!(
            matches!(error, SessionMergeError::Dirty { files: 1 }),
            "{file}: {error}"
        );
    }
}

#[test]
fn a_merge_in_progress_is_refused() {
    let dir = scratch();
    let (root, record) = plain(dir.path());
    git(&root, &["switch", "--quiet", "-c", "side"]);
    write(&root, "readme.txt", "side\n");
    commit(&root, "side");
    git(&root, &["switch", "--quiet", "main"]);
    write(&root, "readme.txt", "main\n");
    commit(&root, "main");
    assert!(!try_git(&root, &["merge", "side"]).status.success());
    let error = refused(&record);
    assert!(
        matches!(error, SessionMergeError::MergeInProgress),
        "{error}"
    );
}

#[test]
fn a_branch_that_is_gone_is_refused_and_the_record_forgotten_with_its_worktree() {
    let dir = scratch();
    let (root, record) = plain(dir.path());
    let path = record.worktree.to_str().unwrap().to_owned();
    git(&root, &["worktree", "remove", &path]);
    assert_eq!(
        settle(&record),
        (
            Left {
                worktree: false,
                branch: true
            },
            true
        )
    );
    git(&root, &["branch", "--quiet", "-D", &record.branch]);
    let error = refused(&record);
    assert!(
        matches!(error, SessionMergeError::BranchGone { .. }),
        "{error}"
    );
    assert_eq!(
        settle(&record),
        (
            Left {
                worktree: false,
                branch: false
            },
            false
        )
    );
}

#[test]
fn a_session_whose_worktree_is_gone_is_still_merged() {
    let dir = scratch();
    let (root, record) = plain(dir.path());
    let path = record.worktree.to_str().unwrap().to_owned();
    git(&root, &["worktree", "remove", &path]);
    let result = merge(&record, &Jobs::new(), "Merge it");
    assert!(result.success(), "{:?}", result.last_lines);
    assert!(root.join("session.txt").exists());
}

#[test]
fn a_branch_with_nothing_to_merge_is_refused() {
    let dir = scratch();
    let (root, record) = plain(dir.path());
    git(&root, &["merge", "--quiet", "--no-edit", &record.branch]);
    let error = refused(&record);
    assert!(
        matches!(error, SessionMergeError::NothingToMerge { .. }),
        "{error}"
    );
}

#[test]
fn a_blank_message_is_refused() {
    let dir = scratch();
    let (root, record) = plain(dir.path());
    let error = start(&record, &Jobs::new(), " \n", &Lookup::from_env()).expect_err("refused");
    assert!(matches!(error, SessionMergeError::EmptyMessage), "{error}");
    assert!(!root.join(".git/MERGE_HEAD").exists());
}

#[test]
fn a_conflict_leaves_the_merge_in_progress_and_abort_works() {
    let dir = scratch();
    let root = repo(dir.path(), "work");
    let record = session(&root, "readme.txt");
    write(&root, "readme.txt", "main\n");
    commit(&root, "main");
    let before = head(&root);
    let jobs = Jobs::new();
    let result = merge(&record, &jobs, "Merge it");
    assert!(!result.success());
    assert!(
        result
            .last_lines
            .iter()
            .any(|line| line.contains("CONFLICT")),
        "{:?}",
        result.last_lines
    );
    assert!(root.join(".git/MERGE_HEAD").exists());
    assert_eq!(settle(&record), (BOTH, true));
    let aborted = abort_merge(
        &GitCli::default(),
        common::trusted(&root),
        &jobs,
        &root,
        |_| {},
    )
    .expect("a job")
    .wait();
    assert!(aborted.success(), "{:?}", aborted.last_lines);
    assert_eq!(head(&root), before);
}

#[test]
fn the_merge_options_of_the_base_branch_do_not_apply() {
    let dir = scratch();
    let (root, record) = plain(dir.path());
    git(&root, &["config", "branch.main.mergeoptions", "--squash"]);
    let result = merge(&record, &Jobs::new(), "Merge it");
    assert!(result.success(), "{:?}", result.last_lines);
    assert_eq!(git(&root, &["log", "-1", "--format=%s"]), "Merge it");
}

#[test]
fn a_session_that_changes_what_git_runs_is_refused() {
    let dir = scratch();
    let root = repo(dir.path(), "work");
    write(&root, ".githooks/post-merge", "#!/bin/sh\n");
    commit(&root, "hooks");
    git(&root, &["config", "core.hooksPath", ".githooks"]);
    let record = session(&root, ".githooks/pre-merge-commit");
    let before = head(&root);
    let error = start(&record, &Jobs::new(), "Merge it", &Lookup::from_env()).expect_err("refused");
    assert!(
        matches!(&error, SessionMergeError::Git(GitError::RunsChanged { files, .. }) if files == &[".githooks/pre-merge-commit"]),
        "{error}"
    );
    assert_eq!(head(&root), before);
}

#[test]
fn the_message_of_a_plain_repository_is_the_branch() {
    let dir = scratch();
    let root = repo(dir.path(), "work");
    assert_eq!(merge_message(&root, "agent/s1"), "Merge agent/s1");
}

#[test]
fn the_message_asks_for_the_next_step_when_commit_next_does() {
    let dir = scratch();
    let root = repo(dir.path(), "work");
    for (settings, message) in [
        ("{}", "Merge agent/s1"),
        (r#"{"commitNext": false}"#, "Merge agent/s1"),
        (r#"{"commitNext": true}"#, "Merge agent/s1\n\nNext: "),
        (
            r#"{"commitNext": true, "languages": {"docs": {"primary": "es"}}}"#,
            "Merge agent/s1\n\nSiguiente: ",
        ),
    ] {
        write(&root, ".claude/gw.json", settings);
        assert_eq!(merge_message(&root, "agent/s1"), message, "{settings}");
    }
}

#[test]
fn a_workflow_repository_without_bash_or_python_is_not_merged_with_plain_git() {
    let dir = scratch();
    let root = repo(dir.path(), "work");
    write(&root, ".claude/gw.json", "{}\n");
    commit(&root, "workflow");
    let record = session(&root, "session.txt");
    let before = head(&root);
    let error = start(&record, &Jobs::new(), "Merge it", &Lookup::default()).expect_err("refused");
    assert!(
        matches!(
            error,
            SessionMergeError::Interpreter(MissingInterpreter(Interpreter::Bash))
        ),
        "{error}"
    );
    assert_eq!(head(&root), before);
}

#[test]
fn another_job_of_the_workspace_refuses_the_merge() {
    let dir = scratch();
    let (root, record) = plain(dir.path());
    let before = head(&root);
    let jobs = Jobs::new();
    let mut hold = Command::new("git");
    hold.args(["-c", "alias.hold=!sleep 30", "hold"])
        .current_dir(&root);
    let held = jobs.start(&root, "check", hold, |_| {}).expect("a job");
    let error = start(&record, &jobs, "Merge it", &Lookup::from_env()).expect_err("refused");
    held.cancel();
    held.wait();
    assert!(
        matches!(&error, SessionMergeError::Job(JobError::Busy { running }) if running == "check"),
        "{error}"
    );
    assert_eq!(head(&root), before);
}

/// The real `merge-branch.sh`, whose python is `python3`, which Windows may not have.
#[cfg(unix)]
mod script {
    use std::fs;
    use std::sync::mpsc;
    use std::time::Duration;

    use gvade_core::git::merge::MergeError;
    use gvade_core::job::JobEvent;

    use super::*;
    use gvade_core::git::session_merge::commit_ledger;

    fn ours() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    fn copy(from: &Path, to: &Path) {
        fs::create_dir_all(to).expect("a folder");
        for entry in fs::read_dir(from).expect("the workflow's folder") {
            let entry = entry.expect("an entry");
            if entry.file_type().expect("a type").is_file() {
                fs::copy(entry.path(), to.join(entry.file_name())).expect("a copy");
            }
        }
    }

    /// A workflow repo whose check is `check`, with an ended session.
    fn project(parent: &Path, check: &str) -> (PathBuf, SessionRecord) {
        let root = repo(parent, "work");
        for folder in [".claude/gw/scripts", ".claude/gw/schema"] {
            copy(&ours().join(folder), &root.join(folder));
        }
        let text = fs::read_to_string(ours().join(".claude/gw.json")).expect("settings");
        let mut settings: serde_json::Value = serde_json::from_str(&text).expect("JSON");
        settings["check"] = serde_json::json!([check]);
        settings["checkWrapper"] = serde_json::json!("");
        settings["relatedTests"] = serde_json::json!({});
        write(&root, ".claude/gw.json", &settings.to_string());
        write(&root, ".gitignore", "__pycache__/\n");
        commit(&root, "workflow");
        let record = session(&root, "session.txt");
        (root, record)
    }

    fn message(root: &Path, record: &SessionRecord) -> String {
        let prefilled = merge_message(root, &record.branch);
        assert!(prefilled.ends_with("\n\nNext: "), "{prefilled}");
        format!("{prefilled}A4b")
    }

    #[test]
    fn the_script_merges_checks_and_removes_the_session() {
        let dir = scratch();
        let (root, record) = project(dir.path(), "echo checked");
        let jobs = Jobs::new();
        let result = merge(&record, &jobs, &message(&root, &record));
        assert!(result.success(), "{:?}", result.last_lines);
        // The branch is gone: an undo would leave the session's commits on no ref.
        let undo = undoable_merge(&GitCli::default(), &jobs, &root);
        assert!(matches!(undo, Err(MergeError::NoMergeToUndo)), "{undo:?}");
        assert!(
            result
                .last_lines
                .iter()
                .any(|line| line.contains("check OK")),
            "{:?}",
            result.last_lines
        );
        assert!(root.join("session.txt").exists());
        let gone = Left {
            worktree: false,
            branch: false,
        };
        assert_eq!(settle(&record), (gone, false));
    }

    #[test]
    fn a_failed_check_keeps_the_session_and_the_merge_can_be_undone() {
        let dir = scratch();
        let (root, record) = project(dir.path(), "false");
        let jobs = Jobs::new();
        let result = merge(&record, &jobs, &message(&root, &record));
        assert!(!result.success());
        assert!(
            result
                .last_lines
                .iter()
                .any(|line| line.contains("the check did not pass")),
            "{:?}",
            result.last_lines
        );
        assert_eq!(settle(&record), (BOTH, true));
        assert_eq!(
            undoable_merge(&GitCli::default(), &jobs, &root).unwrap(),
            head(&root)
        );
    }

    #[test]
    fn a_ledger_commit_passes_the_commit_hook_and_the_merge_then_runs() {
        let dir = scratch();
        let (root, record) = project(dir.path(), "echo checked");
        write(&root, ".githooks/commit-msg", "");
        fs::copy(
            ours().join(".githooks/commit-msg"),
            root.join(".githooks/commit-msg"),
        )
        .expect("the hook");
        fs::set_permissions(
            root.join(".githooks/commit-msg"),
            std::os::unix::fs::PermissionsExt::from_mode(0o755),
        )
        .expect("runnable");
        write(&root, "docs/metrics/ledger.jsonl", "{}\n");
        commit(&root, "hooks and ledger");
        git(&root, &["config", "core.hooksPath", ".githooks"]);
        write(&root, "docs/metrics/ledger.jsonl", "{}\n{}\n");
        let jobs = Jobs::new();
        commit_ledger(&GitCli::default(), common::trusted(&root), &jobs, &record)
            .expect("committed");
        let result = merge(&record, &jobs, &message(&root, &record));
        assert!(result.success(), "{:?}", result.last_lines);
    }

    #[test]
    fn a_deleted_ledger_is_not_offered_for_a_commit() {
        let dir = scratch();
        let (root, record) = project(dir.path(), "echo checked");
        write(&root, "docs/metrics/ledger.jsonl", "{}\n");
        commit(&root, "ledger");
        fs::remove_file(root.join("docs/metrics/ledger.jsonl")).expect("removed");
        let error = commit_ledger(
            &GitCli::default(),
            common::trusted(&root),
            &Jobs::new(),
            &record,
        )
        .expect_err("refused");
        assert!(
            matches!(error, SessionMergeError::Dirty { files: 1 }),
            "{error}"
        );
    }

    #[test]
    fn a_cancelled_merge_keeps_the_session() {
        let dir = scratch();
        let (root, record) = project(dir.path(), "echo started >&2; touch ../held; sleep 60");
        let (said, done) = mpsc::channel();
        let job = merge_session(
            &GitCli::default(),
            common::trusted(&root),
            &Jobs::new(),
            &record,
            &Lookup::from_env(),
            &message(&root, &record),
            move |event| {
                if matches!(event, JobEvent::Done(_)) {
                    let _ = said.send(());
                }
            },
        )
        .expect("a job");
        // `../held` is beside the workspace. Up to 180 s: on a loaded machine the merge script took over 60 to get here.
        let held = dir.path().join("held");
        for _ in 0..1800 {
            if held.exists() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        assert!(held.exists(), "the check did not start");
        job.cancel();
        done.recv_timeout(Duration::from_secs(60)).expect("done");
        assert!(job.wait().cancelled);
        assert_eq!(settle(&record), (BOTH, true));
    }

    #[test]
    fn a_message_without_the_next_step_is_refused_by_the_script() {
        let dir = scratch();
        let (root, record) = project(dir.path(), "true");
        let before = head(&root);
        let result = merge(&record, &Jobs::new(), &merge_message(&root, &record.branch));
        assert!(!result.success());
        assert!(
            result
                .last_lines
                .iter()
                .any(|line| line.contains("has no `Next:` trailer")),
            "{:?}",
            result.last_lines
        );
        assert_eq!(head(&root), before);
        assert_eq!(settle(&record), (BOTH, true));
    }
}
