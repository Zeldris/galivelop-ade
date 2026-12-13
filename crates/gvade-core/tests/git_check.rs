//! The check of a workflow repo as a job (T11, done-when 10).
#![cfg_attr(not(unix), allow(dead_code, unused_imports))]

mod common;

use std::path::{Path, PathBuf};

use common::{commit, git, repo, scratch, try_git, write};
use gvade_core::git::GitCli;
use gvade_core::git::check::{CheckError, run_check};
use gvade_core::interpreters::{Interpreter, Lookup, MissingInterpreter};
use gvade_core::job::Jobs;

fn refused(root: &Path, lookup: &Lookup) -> CheckError {
    let jobs = Jobs::new();
    let error = run_check(
        &GitCli::default(),
        common::trusted(root),
        &jobs,
        root,
        lookup,
        |_| {},
    )
    .err()
    .expect("refused");
    assert_eq!(jobs.running(root), None);
    error
}

fn marked(parent: &Path) -> PathBuf {
    let root = repo(parent, "work");
    write(&root, ".claude/gw.json", "{}\n");
    commit(&root, "workflow");
    root
}

#[test]
fn a_repository_without_the_workflow_has_no_check() {
    let dir = scratch();
    let root = repo(dir.path(), "work");
    let error = refused(&root, &Lookup::from_env());
    assert!(matches!(error, CheckError::NotAWorkflowRepo), "{error}");
}

#[test]
fn a_merge_in_progress_refuses_the_check() {
    let dir = scratch();
    let root = marked(dir.path());
    git(&root, &["switch", "--quiet", "-c", "side"]);
    write(&root, "readme.txt", "side\n");
    commit(&root, "side");
    git(&root, &["switch", "--quiet", "main"]);
    write(&root, "readme.txt", "main\n");
    commit(&root, "main");
    assert!(!try_git(&root, &["merge", "side"]).status.success());
    let error = refused(&root, &Lookup::from_env());
    assert!(matches!(error, CheckError::MergeInProgress), "{error}");
}

#[test]
fn a_missing_interpreter_is_named() {
    let dir = scratch();
    let root = marked(dir.path());
    let error = refused(&root, &Lookup::default());
    assert!(
        matches!(
            error,
            CheckError::Interpreter(MissingInterpreter(Interpreter::Bash))
        ),
        "{error}"
    );
    assert!(error.to_string().contains("bash was not found"), "{error}");
}

/// The real `check.sh`, whose python is `python3`, which Windows may not have.
#[cfg(unix)]
mod script {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::sync::mpsc;
    use std::time::Duration;

    use gvade_core::git::check::{CheckReport, another_check};
    use gvade_core::job::{Job, JobError, JobEvent, JobResult};

    use super::*;

    const WAIT: Duration = Duration::from_secs(60);

    /// A workflow repo whose check is `command`.
    fn project(parent: &Path, command: &str) -> PathBuf {
        let root = repo(parent, "work");
        for file in [
            ".claude/gw/scripts/check.sh",
            ".claude/gw/scripts/check-green.sh",
            ".claude/gw/scripts/config.py",
            ".claude/gw/schema/gw.schema.json",
        ] {
            write(&root, file, &ours(file));
        }
        write(&root, ".gitignore", "__pycache__/\n");
        set_check(&root, command);
        root
    }

    fn ours(file: &str) -> String {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(file);
        fs::read_to_string(path).expect("the workflow's file")
    }

    fn set_check(root: &Path, command: &str) {
        let mut settings: serde_json::Value =
            serde_json::from_str(&ours(".claude/gw.json")).expect("JSON");
        settings["check"] = serde_json::json!([command]);
        settings["checkWrapper"] = serde_json::json!("");
        write(root, ".claude/gw.json", &settings.to_string());
        commit(root, "workflow");
    }

    fn checked(root: &Path, jobs: &Jobs) -> JobResult {
        let git = GitCli::default();
        run_check(
            &git,
            common::trusted(root),
            jobs,
            root,
            &Lookup::from_env(),
            |_| {},
        )
        .expect("a job")
        .wait()
    }

    /// A check that is running its command, which must print `started`.
    fn running(root: &Path, jobs: &Jobs) -> Job {
        let (said, lines) = mpsc::channel();
        let git = GitCli::default();
        let job = run_check(
            &git,
            common::trusted(root),
            jobs,
            root,
            &Lookup::from_env(),
            move |event| {
                if let JobEvent::Line(line) = event {
                    let _ = said.send(line);
                }
            },
        )
        .expect("a job");
        while lines.recv_timeout(WAIT).expect("started") != "started" {}
        job
    }

    fn short_head(root: &Path) -> String {
        git(root, &["rev-parse", "--short=12", "HEAD"])
    }

    #[test]
    fn the_closing_line_is_kept_with_its_commit() {
        let dir = scratch();
        // What a command prints of the same form does not count.
        let root = project(dir.path(), "echo 'CHECK FAILED: not the last'");
        let jobs = Jobs::new();
        let ran_on = short_head(&root);
        let (done, seen) = mpsc::channel();
        let (held, at) = (jobs.clone(), root.clone());
        let git_cli = GitCli::default();
        let job = run_check(
            &git_cli,
            common::trusted(&root),
            &jobs,
            &root,
            &Lookup::from_env(),
            move |event| {
                if matches!(event, JobEvent::Done(_)) {
                    let _ = done.send(held.last_check(&at));
                }
            },
        )
        .expect("a job");
        let result = job.wait();
        assert!(result.success(), "{:?}", result.last_lines);
        assert_eq!(another_check(&result), None);
        let passed = CheckReport {
            commit: ran_on,
            line: "CHECK ok: nothing failed".to_owned(),
            passed: true,
        };
        // Already there when the handler hears of the end.
        assert_eq!(seen.recv_timeout(WAIT).unwrap(), Some(passed));

        set_check(&root, "echo 'CHECK ok: not this' && false");
        git(&root, &["switch", "--quiet", "--detach"]);
        let result = checked(&root, &jobs);
        assert!(!result.success());
        let report = jobs.last_check(&root).expect("a report");
        assert!(!report.passed);
        assert!(report.line.starts_with("CHECK FAILED: echo"), "{report:?}");
        assert_eq!(report.commit, short_head(&root));
    }

    #[test]
    fn a_check_on_uncommitted_changes_is_not_one_of_the_commit() {
        let dir = scratch();
        let root = project(dir.path(), "true");
        let jobs = Jobs::new();
        let ran_on = |jobs: &Jobs| {
            assert!(checked(&root, jobs).success());
            jobs.last_check(&root).expect("a report").commit
        };
        let head = short_head(&root);
        // The ledger that hooks write on their own, which `checkCacheIgnore` has by default.
        write(&root, "docs/metrics/ledger.jsonl", "{}\n");
        assert_eq!(ran_on(&jobs), head);

        write(&root, "untracked.txt", "new\n");
        assert_eq!(ran_on(&jobs), format!("{head}-dirty"));
    }

    #[test]
    fn another_check_holding_the_lock_is_named_and_keeps_the_last_report() {
        let dir = scratch();
        let root = project(dir.path(), "true");
        let theirs = Jobs::new();
        assert!(checked(&root, &theirs).success());
        let before = theirs.last_check(&root);
        assert!(before.is_some());

        set_check(&root, "echo started; sleep 60");
        let commit = short_head(&root);
        let first = running(&root, &Jobs::new());
        let result = checked(&root, &theirs);
        let other = another_check(&result).expect("a refusal");
        assert_eq!(other.commit, commit);
        let pid = other.pid.expect("a pid");
        assert_eq!(
            other.to_string(),
            format!("another check is running (pid {pid}, commit {commit})")
        );
        assert_eq!(theirs.last_check(&root), before);
        first.cancel();
        first.wait();
    }

    #[test]
    fn a_check_replacing_a_stale_lock_is_named_as_another_check() {
        let dir = scratch();
        let root = project(dir.path(), "true");
        set_check(&root, "true");
        let mut result = checked(&root, &Jobs::new());
        result.last_lines = vec![
            "CHECK FAILED: not run, another check is replacing a stale lock (owner unknown); run this again in a moment."
                .to_owned(),
        ];
        result.status = Some(std::os::unix::process::ExitStatusExt::from_raw(3 << 8));
        let other = another_check(&result).expect("a refusal");
        assert_eq!(other.pid, None);
        assert_eq!(other.to_string(), "another check is replacing a stale lock");
    }

    #[test]
    fn a_cancelled_check_reports_nothing_and_frees_the_lock() {
        let dir = scratch();
        let root = project(dir.path(), "echo started; sleep 60");
        let jobs = Jobs::new();
        let job = running(&root, &jobs);
        let git = GitCli::default();
        let error = run_check(
            &git,
            common::trusted(&root),
            &jobs,
            &root,
            &Lookup::from_env(),
            |_| {},
        )
        .err()
        .expect("refused");
        assert!(
            matches!(&error, CheckError::Job(JobError::Busy { running }) if running == "check"),
            "{error}"
        );
        job.cancel();
        let result = job.wait();
        assert!(result.cancelled);
        assert_eq!(jobs.last_check(&root), None);

        set_check(&root, "true");
        let result = checked(&root, &jobs);
        assert!(result.success(), "{:?}", result.last_lines);
    }

    #[test]
    fn python_alone_is_not_enough_for_the_script() {
        let dir = scratch();
        let root = project(dir.path(), "true");
        let bin = dir.path().join("bin");
        fs::create_dir_all(&bin).unwrap();
        for name in ["bash", "python"] {
            let path = bin.join(name);
            fs::write(&path, "#!/bin/sh\nexit 1\n").unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        }
        let lookup = Lookup {
            windows: false,
            path: vec![bin],
            git_bash_variable: None,
        };
        let error = refused(&root, &lookup);
        assert!(
            matches!(
                error,
                CheckError::Interpreter(MissingInterpreter(Interpreter::Python3))
            ),
            "{error}"
        );
    }
}
