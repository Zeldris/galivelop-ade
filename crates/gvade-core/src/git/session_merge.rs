//! Merging an ended agent session into its base branch (T11, done-when 9, Q-269): through `merge-branch.sh` in a
//! workflow repo (ADR 0007), with `git merge --no-ff` elsewhere.
//!
//! The merge goes into the workspace's checkout, so it needs the session ended, that checkout on the session's base
//! branch and clean. It takes a [`TrustProof`] only the trust gate makes and checks it covers the workspace before
//! any process (Q-263). A branch that would change what git or the workflow runs is refused (Q-289).

use std::error::Error;
use std::fmt;
use std::path::Path;
use std::process::Command;

use crate::git::incoming::{Target, refuse_changed_runs};
use crate::git::merge::start_merge;
use crate::git::status::status;
use crate::git::sync::EMPTY_VARIABLE;
use crate::git::{GitCli, GitError, Head, REDIRECTING_VARIABLES, Trust, line};
use crate::interpreters::{Lookup, MissingInterpreter};
use crate::job::{Job, JobError, JobEvent, Jobs};
use crate::session::SessionRecord;
use crate::state::AppState;
use crate::trust::TrustProof;
use crate::workflow::{is_workflow_repo, next_step_label};

/// Relative to the workspace root, with the slashes that bash reads on every platform.
const MERGE_BRANCH: &str = ".claude/gw/scripts/merge-branch.sh";

/// Why a session was not merged.
#[derive(Debug)]
pub enum SessionMergeError {
    /// The session has not ended.
    NotEnded,
    /// The session was cut from a detached `HEAD`: it has no base branch.
    NoBaseBranch,
    /// The workspace's `HEAD` is on no branch.
    Detached { base: String },
    /// The workspace is on another branch than the session's base.
    OtherBranch { base: String, current: String },
    /// A merge waits to be committed or aborted.
    MergeInProgress,
    /// The workspace has changed or untracked paths.
    Dirty { files: usize },
    /// The session's branch does not exist.
    BranchGone { branch: String },
    /// The base branch holds every commit of the session's branch.
    NothingToMerge { branch: String },
    /// The merge message is blank.
    EmptyMessage,
    /// The workflow's script cannot run.
    Interpreter(MissingInterpreter),
    /// The job did not start.
    Job(JobError),
    /// Git could not be asked.
    Git(GitError),
}

impl fmt::Display for SessionMergeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotEnded => f.write_str("the session has not ended yet"),
            Self::NoBaseBranch => {
                f.write_str("the session was started on a detached HEAD: it has no base branch")
            }
            Self::Detached { base } => {
                write!(f, "HEAD is detached: switch to `{base}` first")
            }
            Self::OtherBranch { base, current } => write!(
                f,
                "the workspace is on `{current}`, not on the session's base `{base}`"
            ),
            Self::MergeInProgress => {
                f.write_str("a merge is in progress: commit it or abort it first")
            }
            Self::Dirty { files } => write!(
                f,
                "the workspace has {files} uncommitted path(s): commit or reject them first"
            ),
            Self::BranchGone { branch } => write!(f, "the branch `{branch}` does not exist"),
            Self::NothingToMerge { branch } => {
                write!(f, "there is nothing to merge: `{branch}` is already in")
            }
            Self::EmptyMessage => f.write_str("the merge message is empty"),
            Self::Interpreter(error) => error.fmt(f),
            Self::Job(error) => error.fmt(f),
            Self::Git(error) => error.fmt(f),
        }
    }
}

impl Error for SessionMergeError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Interpreter(error) => Some(error),
            Self::Job(error) => Some(error),
            Self::Git(error) => Some(error),
            _ => None,
        }
    }
}

impl From<GitError> for SessionMergeError {
    fn from(error: GitError) -> Self {
        Self::Git(error)
    }
}

impl From<JobError> for SessionMergeError {
    fn from(error: JobError) -> Self {
        Self::Job(error)
    }
}

impl From<MissingInterpreter> for SessionMergeError {
    fn from(error: MissingInterpreter) -> Self {
        Self::Interpreter(error)
    }
}

/// The message the merge box starts with: `Merge <branch>`, and the next-step trailer, left for the person to fill,
/// when the workflow's `commitNext` asks for it.
pub fn merge_message(root: &Path, branch: &str) -> String {
    match next_step_label(root) {
        Some(label) => format!("Merge {branch}\n\n{label}: "),
        None => format!("Merge {branch}"),
    }
}

/// Whether [`merge_session`] would start, or why not. `trust` says whether reading the status may run the
/// repository's filters.
pub fn mergeable(
    git: &GitCli,
    record: &SessionRecord,
    trust: Trust,
) -> Result<(), SessionMergeError> {
    to_merge(git, record, trust).map(|_| ())
}

/// The current branch and the full sha of the session's branch, once every condition holds.
fn to_merge(
    git: &GitCli,
    record: &SessionRecord,
    trust: Trust,
) -> Result<(String, String), SessionMergeError> {
    if record.ended.is_none() {
        return Err(SessionMergeError::NotEnded);
    }
    let Some(base) = record.base_branch.clone() else {
        return Err(SessionMergeError::NoBaseBranch);
    };
    let root = &record.workspace_root;
    let status = status(git, root, trust)?;
    if status.merging {
        return Err(SessionMergeError::MergeInProgress);
    }
    match status.head {
        Head::Detached(_) => return Err(SessionMergeError::Detached { base }),
        Head::Branch(current) if current != base => {
            return Err(SessionMergeError::OtherBranch { base, current });
        }
        Head::Branch(_) => {}
    }
    if !status.changes.is_empty() {
        return Err(SessionMergeError::Dirty {
            files: status.changes.len(),
        });
    }
    let branch = record.branch.clone();
    let Some(sha) = branch_tip(git, root, &branch)? else {
        return Err(SessionMergeError::BranchGone { branch });
    };
    let args = ["merge-base", "--is-ancestor", &sha, "HEAD"];
    let output = git.run(root, &args)?;
    match output.status.code() {
        Some(0) => Err(SessionMergeError::NothingToMerge { branch }),
        Some(1) => Ok((base, sha)),
        _ => Err(GitCli::rejected(root, &args, &output).into()),
    }
}

fn branch_tip(git: &GitCli, root: &Path, branch: &str) -> Result<Option<String>, GitError> {
    let spec = format!("refs/heads/{branch}^{{commit}}");
    let args = ["rev-parse", "--quiet", "--verify", &spec];
    let output = git.run(root, &args)?;
    match output.status.code() {
        Some(0) => Ok(Some(
            String::from_utf8_lossy(line(&output.stdout)).into_owned(),
        )),
        Some(1) => Ok(None),
        _ => Err(GitCli::rejected(root, &args, &output)),
    }
}

/// Merges the session of `record` into the workspace's checkout with `message`, as the job of its workspace. A
/// conflict leaves the merge in progress; the script's refusals and a failed check are in the job's result. Once the
/// job is done, however it ended, [`settle_merged_session`] updates the record.
///
/// In a workflow repo `merge-branch.sh` merges, runs the check and removes the worktree and branch; without bash or
/// python it is refused, never done with plain git. Elsewhere the worktree and branch stay.
pub fn merge_session(
    git: &GitCli,
    trust: TrustProof,
    jobs: &Jobs,
    record: &SessionRecord,
    lookup: &Lookup,
    message: &str,
    mut handler: impl FnMut(JobEvent) + Send + 'static,
) -> Result<Job, SessionMergeError> {
    let root = record.workspace_root.as_path();
    trust.allows(root)?;
    if message.trim().is_empty() {
        return Err(SessionMergeError::EmptyMessage);
    }
    // Asked first: a running job may have the checkout half changed, which would be given as the reason.
    if let Some(running) = jobs.running(root) {
        return Err(JobError::Busy { running }.into());
    }
    let (base, sha) = to_merge(git, record, Trust::Trusted)?;
    refuse_changed_runs(git, root, "merge", Target::Merge(&sha))?;
    let command = if is_workflow_repo(root) {
        script(git, root, lookup, &record.branch, message)?
    } else {
        // As bringing in the upstream does: `mergeoptions` and `merge.autostash` of the person's configuration
        // could leave `HEAD` where it was, drop what comes in or hide a conflict.
        let option = format!("--config-env=branch.{base}.mergeoptions={EMPTY_VARIABLE}");
        let args = [
            option.as_str(),
            "merge",
            "--no-ff",
            "--no-autostash",
            "--no-squash",
            "--commit",
            "-m",
            message,
            &sha,
        ];
        let mut command = git.network_command(root, &args)?;
        command.env(EMPTY_VARIABLE, "");
        command
    };
    // The script removes the branch it merged: undoing that merge would leave the session's commits on no ref, so
    // it is only offered while the branch is there.
    let merges = jobs.merges.clone();
    let (repo, checkout, branch) = (git.clone(), root.to_path_buf(), record.branch.clone());
    let done = move |event: JobEvent| {
        if matches!(event, JobEvent::Done(_))
            && !matches!(branch_tip(&repo, &checkout, &branch), Ok(Some(_)))
        {
            merges.set(&checkout, None);
        }
        handler(event);
    };
    let job = start_merge(git, jobs, root, "merge session", command, None, done)??;
    Ok(job)
}

/// `bash merge-branch.sh <branch> <message>`.
fn script(
    git: &GitCli,
    root: &Path,
    lookup: &Lookup,
    branch: &str,
    message: &str,
) -> Result<Command, SessionMergeError> {
    let mut command = lookup.bash()?.command();
    // The script and its check call `python3` by name.
    lookup.python3()?;
    command
        .args([MERGE_BRANCH, branch, message])
        .current_dir(root)
        // So that the lines arrive as they are written.
        .env("PYTHONUNBUFFERED", "1");
    for name in REDIRECTING_VARIABLES {
        command.env_remove(name);
    }
    git.set_network_env(root, &mut command)?;
    Ok(command)
}

/// What a session still has after a merge job.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Left {
    /// The worktree folder is there, or cannot be told.
    pub worktree: bool,
    pub branch: bool,
}

/// Updates the record of a session from what a merge job left, however it ended: with its worktree and branch both
/// gone the record is forgotten; otherwise it stays, for the cleanup view.
pub fn settle_merged_session(
    git: &GitCli,
    app: &mut AppState,
    record: &SessionRecord,
) -> Result<Left, GitError> {
    let left = Left {
        worktree: !matches!(record.worktree.try_exists(), Ok(false)),
        branch: branch_tip(git, &record.workspace_root, &record.branch)?.is_some(),
    };
    if !left.worktree && !left.branch {
        app.forget_missing_session(&record.id);
    }
    Ok(left)
}
