//! The merge state (T11, Q-268, Q-279, Q-283): aborting a merge in progress, and undoing the merge commit that the
//! ADE's last merge job made, both as jobs.
//!
//! A merge job is one started through `start_merge`. Which commit it made is remembered by [`Jobs`], so for as long
//! as the ADE runs; without that memory nothing is undone. Abort and undo
//! take a [`TrustProof`] only the trust gate makes and check it covers their checkout before any process (Q-263).

use crate::git::incoming::{Target, refuse_changed_runs};
use crate::trust::TrustProof;
use std::error::Error;
use std::fmt;
use std::path::Path;
use std::process::Command;

use crate::git::{Git, GitCli, GitError, Head, line};
use crate::job::{Job, JobError, JobEvent, Jobs, Next};

/// A merge commit and the branch it was made on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MergeCommit {
    branch: String,
    sha: String,
}

/// Why a merge was neither aborted nor undone.
#[derive(Debug)]
pub enum MergeError {
    /// There is no merge to abort.
    NotMerging,
    /// A merge waits to be committed or aborted.
    MergeInProgress,
    /// `HEAD` is on no branch.
    Detached,
    /// The ADE's last merge job made no merge commit.
    NoMergeToUndo,
    /// `HEAD` is no longer that commit on its branch.
    Moved { merge: String },
    /// A remote branch or the upstream already holds the merge commit.
    Pushed { merge: String, on: String },
    /// The job did not start.
    Job(JobError),
    /// Git could not be asked.
    Git(GitError),
}

impl fmt::Display for MergeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotMerging => f.write_str("no merge is in progress"),
            Self::MergeInProgress => {
                f.write_str("a merge is in progress: commit it or abort it first")
            }
            Self::Detached => f.write_str("HEAD is detached: switch to a branch first"),
            Self::NoMergeToUndo => {
                f.write_str("the last merge job of the ADE made no merge commit to undo")
            }
            Self::Moved { merge } => write!(
                f,
                "HEAD is no longer the merge commit {merge:.7} that the ADE made"
            ),
            Self::Pushed { merge, on } => write!(
                f,
                "the merge commit {merge:.7} is already on {on}: it is not undone"
            ),
            Self::Job(error) => error.fmt(f),
            Self::Git(error) => error.fmt(f),
        }
    }
}

impl Error for MergeError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Job(error) => Some(error),
            Self::Git(error) => Some(error),
            _ => None,
        }
    }
}

impl From<GitError> for MergeError {
    fn from(error: GitError) -> Self {
        Self::Git(error)
    }
}

impl From<JobError> for MergeError {
    fn from(error: JobError) -> Self {
        Self::Job(error)
    }
}

/// `git merge --abort` as the job of `root`.
pub fn abort_merge(
    git: &GitCli,
    trust: TrustProof,
    jobs: &Jobs,
    root: &Path,
    handler: impl FnMut(JobEvent) + Send + 'static,
) -> Result<Job, MergeError> {
    trust.allows(root)?;
    if !merging(git, root)? {
        return Err(MergeError::NotMerging);
    }
    refuse_changed_runs(git, root, "merge abort", Target::Head)?;
    let command = git.network_command(root, &["merge", "--abort"])?;
    Ok(jobs.start(root, "abort merge", command, handler)?)
}

/// Whether [`undo_merge`] would start: the full sha of the merge commit it would undo, or why not.
pub fn undoable_merge(git: &GitCli, jobs: &Jobs, root: &Path) -> Result<String, MergeError> {
    if merging(git, root)? {
        return Err(MergeError::MergeInProgress);
    }
    let Head::Branch(branch) = git.head(root)? else {
        return Err(MergeError::Detached);
    };
    let made = jobs.merges.get(root).ok_or(MergeError::NoMergeToUndo)?;
    if made.branch != branch || head_commit(git, root)?.as_deref() != Some(made.sha.as_str()) {
        return Err(MergeError::Moved { merge: made.sha });
    }
    if let Some(on) = remote_holding(git, root, &made.sha)? {
        return Err(MergeError::Pushed {
            merge: made.sha,
            on,
        });
    }
    // An upstream may be a local branch. It fails with another code when there is none, or it is gone.
    let args = ["merge-base", "--is-ancestor", &made.sha, "@{u}"];
    if git.run(root, &args)?.status.success() {
        return Err(MergeError::Pushed {
            merge: made.sha,
            on: "its upstream".to_owned(),
        });
    }
    Ok(made.sha)
}

/// `git reset --keep HEAD^1` as the job of `root`, only while `HEAD` is the merge commit of the ADE's last merge job
/// and it was not pushed. Git's refusal to lose local changes is in the job's result.
pub fn undo_merge(
    git: &GitCli,
    trust: TrustProof,
    jobs: &Jobs,
    root: &Path,
    mut handler: impl FnMut(JobEvent) + Send + 'static,
) -> Result<Job, MergeError> {
    trust.allows(root)?;
    undoable_merge(git, jobs, root)?;
    refuse_changed_runs(git, root, "merge undo", Target::Commit("HEAD^1"))?;
    let command = git.network_command(root, &["reset", "--keep", "HEAD^1"])?;
    let (merges, workspace) = (jobs.merges.clone(), root.to_path_buf());
    let job = jobs.start(root, "undo merge", command, move |event| {
        if matches!(&event, JobEvent::Done(result) if result.success()) {
            merges.set(&workspace, None);
        }
        handler(event);
    })?;
    Ok(job)
}

/// Starts `command`, which may merge, as the job of `root`, and remembers the merge commit it made, if any, before
/// the handler hears that it is done. The outer error is git's, before the start; the inner one is the job's.
pub(crate) fn start_merge(
    git: &GitCli,
    jobs: &Jobs,
    root: &Path,
    name: &str,
    command: Command,
    next: Option<Next>,
    mut handler: impl FnMut(JobEvent) + Send + 'static,
) -> Result<Result<Job, JobError>, GitError> {
    let before = Before::read(git, root)?;
    let (git, merges, workspace) = (git.clone(), jobs.merges.clone(), root.to_path_buf());
    Ok(jobs.start_steps(root, name, command, next, move |event| {
        if matches!(event, JobEvent::Done(_)) {
            // When git cannot say, nothing is offered to undo.
            merges.set(
                &workspace,
                before.merge_made(&git, &workspace).ok().flatten(),
            );
        }
        handler(event);
    }))
}

/// What a checkout had before a merge job.
struct Before {
    head: Option<String>,
    /// The commits its local and remote branches were on, each as `^<sha>`.
    tips: String,
}

impl Before {
    fn read(git: &GitCli, root: &Path) -> Result<Self, GitError> {
        let args = [
            "for-each-ref",
            "--format=^%(objectname)",
            "refs/heads",
            "refs/remotes",
        ];
        let tips = git.read(root, &args)?;
        Ok(Self {
            head: head_commit(git, root)?,
            tips: String::from_utf8_lossy(&tips).into_owned(),
        })
    }

    /// The merge commit at `HEAD`, when it is new: made on top of what the branch had, not one that came in.
    fn merge_made(&self, git: &GitCli, root: &Path) -> Result<Option<MergeCommit>, GitError> {
        let (Some(before), Some(sha)) = (&self.head, head_commit(git, root)?) else {
            return Ok(None);
        };
        let Head::Branch(branch) = git.head(root)? else {
            return Ok(None);
        };
        let second = format!("{sha}^2");
        let args = ["rev-parse", "--quiet", "--verify", &second];
        if sha == *before || !git.run(root, &args)?.status.success() {
            return Ok(None);
        }
        let first = format!("{sha}^1");
        let args = ["merge-base", "--is-ancestor", before, &first];
        if !git.run(root, &args)?.status.success() {
            return Ok(None);
        }
        // A fast-forward to a merge commit that a branch already had, or that the job fetched.
        let input = format!("{sha}\n^{before}\n{}", self.tips);
        let args = ["rev-list", "--max-count=1", "--ignore-missing", "--stdin"];
        let new = git.read_with(root, &args, &[], input.as_bytes())?;
        if line(&new) != sha.as_bytes() || remote_holding(git, root, &sha)?.is_some() {
            return Ok(None);
        }
        Ok(Some(MergeCommit { branch, sha }))
    }
}

fn merging(git: &GitCli, root: &Path) -> Result<bool, GitError> {
    Ok(git.git_path(root, "MERGE_HEAD")?.exists())
}

/// The full sha of `HEAD`; `None` before the first commit.
fn head_commit(git: &GitCli, root: &Path) -> Result<Option<String>, GitError> {
    let args = ["rev-parse", "--quiet", "--verify", "HEAD"];
    let output = git.run(root, &args)?;
    match output.status.code() {
        Some(0) => Ok(Some(
            String::from_utf8_lossy(line(&output.stdout)).into_owned(),
        )),
        Some(1) => Ok(None),
        _ => Err(GitCli::rejected(root, &args, &output)),
    }
}

/// A remote branch that holds `commit`, by what was last fetched or pushed.
fn remote_holding(git: &GitCli, root: &Path, commit: &str) -> Result<Option<String>, GitError> {
    // `<remote>/HEAD` only points at one of them, and its short name would be the remote's.
    let args = [
        "for-each-ref",
        "--format=%(if)%(symref)%(then)%(else)%(refname:lstrip=2)%(end)",
        "--contains",
        commit,
        "refs/remotes",
    ];
    let output = git.read(root, &args)?;
    let name = String::from_utf8_lossy(&output)
        .lines()
        .find(|name| !name.is_empty())
        .map(str::to_owned);
    Ok(name)
}
