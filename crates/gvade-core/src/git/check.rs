//! The check of a workflow repo as a job (T11, Q-273): `check.sh`, whose closing `CHECK ok|FAILED:` line is kept with
//! the commit it ran on.
//!
//! It takes a [`TrustProof`] only the trust gate makes and checks it covers its checkout before any process (Q-263). With a merge in progress it
//! is refused (Q-279).

use crate::trust::TrustProof;
use std::error::Error;
use std::fmt;
use std::path::Path;
use std::process::Command;

use crate::git::{GitCli, GitError, REDIRECTING_VARIABLES, line};
use crate::interpreters::{Lookup, MissingInterpreter};
use crate::job::{Job, JobError, JobEvent, JobResult, Jobs};
use crate::workflow::is_workflow_repo;

/// The workflow's reader of its settings, which has the defaults.
const CONFIG_SCRIPT: &str = ".claude/gw/scripts/config.py";

/// Relative to the workspace root, with the slashes that bash reads on every platform.
const CHECK_SCRIPT: &str = ".claude/gw/scripts/check.sh";

/// How `check-green.sh` starts to say that it found a stale lock and another check is replacing it.
const REPLACING_STALE: &str = "CHECK FAILED: not run, another check is replacing a stale lock";
/// How `check-green.sh` starts to say that it did not take the lock, before `<pid>, sha <sha>); …`.
const ANOTHER_RUNS: &str = "CHECK FAILED: not run, another check is running (pid ";

/// The exit code of `check.sh` when the lock is taken.
const LOCKED: i32 = 3;

/// The result of a check that ran to its end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckReport {
    /// The short sha of `HEAD` when it started, `nohead` before the first commit, plus `-dirty` when the work tree
    /// had changes outside `checkCacheIgnore`: as `check.sh` names it.
    pub commit: String,
    /// The closing line: `CHECK ok: …` or `CHECK FAILED: …`.
    pub line: String,
    pub passed: bool,
}

/// `check.sh` did not run: another check holds the repository's lock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnotherCheck {
    /// The pid of that check; `None` when it is only replacing a stale lock and no owner is named.
    pub pid: Option<u32>,
    /// The commit that check runs on, or `unknown`.
    pub commit: String,
}

impl fmt::Display for AnotherCheck {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.pid {
            Some(pid) => write!(
                f,
                "another check is running (pid {pid}, commit {})",
                self.commit
            ),
            None => f.write_str("another check is replacing a stale lock"),
        }
    }
}

impl Error for AnotherCheck {}

/// Why a check did not start.
#[derive(Debug)]
pub enum CheckError {
    /// The workspace does not use the workflow: it has no `check.sh`.
    NotAWorkflowRepo,
    /// A merge waits to be committed or aborted.
    MergeInProgress,
    /// The workflow's script cannot run.
    Interpreter(MissingInterpreter),
    /// The job did not start.
    Job(JobError),
    /// Git could not be asked.
    Git(GitError),
}

impl fmt::Display for CheckError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotAWorkflowRepo => f.write_str("this repository does not use the workflow"),
            Self::MergeInProgress => {
                f.write_str("a merge is in progress: commit it or abort it first")
            }
            Self::Interpreter(error) => error.fmt(f),
            Self::Job(error) => error.fmt(f),
            Self::Git(error) => error.fmt(f),
        }
    }
}

impl Error for CheckError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Interpreter(error) => Some(error),
            Self::Job(error) => Some(error),
            Self::Git(error) => Some(error),
            _ => None,
        }
    }
}

impl From<GitError> for CheckError {
    fn from(error: GitError) -> Self {
        Self::Git(error)
    }
}

impl From<JobError> for CheckError {
    fn from(error: JobError) -> Self {
        Self::Job(error)
    }
}

impl From<MissingInterpreter> for CheckError {
    fn from(error: MissingInterpreter) -> Self {
        Self::Interpreter(error)
    }
}

impl Jobs {
    /// The last check of `workspace` that said how it went; a cancelled or refused one does not replace it. It is
    /// there before the check's handler has [`JobEvent::Done`].
    pub fn last_check(&self, workspace: &Path) -> Option<CheckReport> {
        self.checks.get(workspace)
    }
}

/// `bash check.sh` as the job of `root`. What it says is in [`Jobs::last_check`]; a lock refusal is read from the
/// job's result by [`another_check`].
pub fn run_check(
    git: &GitCli,
    trust: TrustProof,
    jobs: &Jobs,
    root: &Path,
    lookup: &Lookup,
    mut handler: impl FnMut(JobEvent) + Send + 'static,
) -> Result<Job, CheckError> {
    trust.allows(root)?;
    if !is_workflow_repo(root) {
        return Err(CheckError::NotAWorkflowRepo);
    }
    if git.git_path(root, "MERGE_HEAD")?.exists() {
        return Err(CheckError::MergeInProgress);
    }
    let mut command = lookup.bash()?.command();
    // The script calls `python3` by name.
    let mut config = lookup.python3()?.command();
    config.arg(CONFIG_SCRIPT);
    config.args(["--root", ".", "get", "checkCacheIgnore"]);
    command
        .arg(CHECK_SCRIPT)
        // So that the lines of the check arrive as they are written.
        .env("PYTHONUNBUFFERED", "1");
    for command in [&mut command, &mut config] {
        command.current_dir(root);
        for name in REDIRECTING_VARIABLES {
            command.env_remove(name);
        }
    }
    let mut commit = commit(git, root)?;
    if dirty(git, root, config)? {
        commit.push_str("-dirty");
    }
    let (checks, workspace) = (jobs.checks.clone(), root.to_path_buf());
    let job = jobs.start(root, "check", command, move |event| {
        if let JobEvent::Done(result) = &event
            && let Some(report) = report(result, &commit)
        {
            checks.set(&workspace, Some(report));
        }
        handler(event);
    })?;
    Ok(job)
}

/// The other check that kept this one from running; `None` when it ran, was cancelled or failed otherwise.
pub fn another_check(result: &JobResult) -> Option<AnotherCheck> {
    if result.cancelled || result.status?.code() != Some(LOCKED) {
        return None;
    }
    result.last_lines.iter().rev().find_map(|line| {
        if line.starts_with(REPLACING_STALE) {
            return Some(AnotherCheck {
                pid: None,
                commit: "unknown".to_owned(),
            });
        }
        let (pid, rest) = line.strip_prefix(ANOTHER_RUNS)?.split_once(", sha ")?;
        let (commit, _) = rest.split_once(')')?;
        Some(AnotherCheck {
            pid: Some(pid.parse().ok()?),
            commit: commit.to_owned(),
        })
    })
}

/// The closing line of a check that ran. The commands of the check may print such lines too, so only the last one
/// that agrees with the exit code counts.
fn report(result: &JobResult, commit: &str) -> Option<CheckReport> {
    if result.cancelled {
        return None;
    }
    let (passed, start) = match result.status?.code()? {
        0 => (true, "CHECK ok:"),
        1 => (false, "CHECK FAILED:"),
        _ => return None,
    };
    let line = result
        .last_lines
        .iter()
        .rev()
        .find(|line| line.starts_with(start))?;
    Some(CheckReport {
        commit: commit.to_owned(),
        line: line.clone(),
        passed,
    })
}

/// The short sha of `HEAD`, as long as `check.sh` gives it.
fn commit(git: &GitCli, root: &Path) -> Result<String, GitError> {
    let args = ["rev-parse", "--quiet", "--verify", "--short=12", "HEAD"];
    let output = git.run(root, &args)?;
    match output.status.code() {
        Some(0) => Ok(String::from_utf8_lossy(line(&output.stdout)).into_owned()),
        Some(1) => Ok("nohead".to_owned()),
        _ => Err(GitCli::rejected(root, &args, &output)),
    }
}

/// Whether the work tree has changes that `check.sh` counts: any outside the files of `checkCacheIgnore`, which hooks
/// write on their own. As there, a list that cannot be read leaves none out.
fn dirty(git: &GitCli, root: &Path, mut config: Command) -> Result<bool, GitError> {
    let ignored = match config.output() {
        Ok(output) if output.status.success() => {
            String::from_utf8_lossy(&output.stdout).into_owned()
        }
        _ => String::new(),
    };
    let status = git.read(root, &["status", "--porcelain", "--untracked-files=all"])?;
    let changed = String::from_utf8_lossy(&status).lines().any(|line| {
        line.get(3..)
            .is_some_and(|path| !ignored.lines().any(|i| i == path))
    });
    Ok(changed)
}
