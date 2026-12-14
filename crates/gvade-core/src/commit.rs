//! Committing what is accepted in a session's worktree (T9, Q-254), and the message the commit box starts with.
//!
//! The commit is a plain `git commit` through [`GitCli`], never with `--no-verify`: the repo's own hooks run, so it
//! takes a [`TrustProof`] only the trust gate makes and checks it covers the worktree before git starts (Q-263). Only the index is committed, so pending hunks stay in
//! the worktree.

use crate::trust::TrustProof;
use std::error::Error;
use std::fmt;
use std::path::Path;

use crate::git::{GitCli, GitError, line};
use crate::workflow;

/// Why a commit was not made.
#[derive(Debug)]
pub enum CommitError {
    /// The index holds nothing that differs from `HEAD` and no merge is in progress; git was not run.
    NothingAccepted,
    /// `git commit` ran and failed, a refusing hook among the reasons; `output` is what it printed, standard output
    /// then standard error, so the hook's own words are there.
    Refused { output: String },
    /// Git could not be asked.
    Git(GitError),
}

impl fmt::Display for CommitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NothingAccepted => {
                write!(f, "nothing is accepted: accept a file or hunk to commit it")
            }
            Self::Refused { output } => write!(f, "the commit was refused: {output}"),
            Self::Git(error) => write!(f, "{error}"),
        }
    }
}

impl Error for CommitError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Git(error) => Some(error),
            _ => None,
        }
    }
}

impl From<GitError> for CommitError {
    fn from(error: GitError) -> Self {
        Self::Git(error)
    }
}

/// Commits what is accepted (the index) in the worktree at `root` with `message`, and gives the new commit's full
/// sha. Nothing accepted is refused before git runs, unless a merge is in progress: git then concludes it even when
/// its content equals `HEAD`, and refuses it while paths are unmerged. A hook's refusal comes back with its output. The hooks run
/// with the person's environment, not the query-only settings of the other git calls, and the message goes through
/// standard input, so its length is not bound by the command line.
pub fn commit(
    git: &GitCli,
    trust: TrustProof,
    root: &Path,
    message: &str,
) -> Result<String, CommitError> {
    trust.allows(root)?;
    if !has_accepted(git, root)? && !merging(git, root)? {
        return Err(CommitError::NothingAccepted);
    }
    let output = git.run_with_hooks(root, &["commit", "--quiet", "-F", "-"], message.as_bytes())?;
    if !output.status.success() {
        let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
        text.push_str(&String::from_utf8_lossy(&output.stderr));
        return Err(CommitError::Refused {
            output: text.trim().to_owned(),
        });
    }
    let sha = git.read(root, &["rev-parse", "--verify", "HEAD"])?;
    Ok(String::from_utf8_lossy(line(&sha)).into_owned())
}

/// How many files a commit made now would hold: those whose index differs from `HEAD`, a rename counted once.
pub fn accepted_files(git: &GitCli, root: &Path) -> Result<usize, GitError> {
    let names = git.read(
        root,
        &[
            "diff",
            "--cached",
            "--name-only",
            "-z",
            "-M",
            "--no-ext-diff",
            "--no-textconv",
            "--ignore-submodules=none",
        ],
    )?;
    Ok(names
        .split(|byte| *byte == 0)
        .filter(|name| !name.is_empty())
        .count())
}

/// Whether a commit made now would conclude a merge: one is in progress and no path is unmerged.
pub fn concludes_merge(git: &GitCli, root: &Path) -> Result<bool, GitError> {
    Ok(merging(git, root)?
        && git
            .read(root, &["ls-files", "--unmerged", "-z"])?
            .is_empty())
}

fn merging(git: &GitCli, root: &Path) -> Result<bool, GitError> {
    Ok(git.git_path(root, "MERGE_HEAD")?.exists())
}

/// Whether the index differs from `HEAD` (from the empty tree on a branch without commits).
fn has_accepted(git: &GitCli, root: &Path) -> Result<bool, CommitError> {
    let args = [
        "diff",
        "--cached",
        "--quiet",
        "--no-ext-diff",
        "--no-textconv",
        "--ignore-submodules=none",
    ];
    let output = git.run(root, &args)?;
    match output.status.code() {
        Some(0) => Ok(false),
        Some(1) => Ok(true),
        _ => Err(GitCli::rejected(root, &args, &output).into()),
    }
}

/// The message the commit box starts with for the worktree at `root`: `<task id>: ` when it is a workflow repo whose
/// log names a task in progress, `type(<task id>): ` when `gw.json` also sets `commitFormat` to `conventional`, empty
/// elsewhere.
pub fn prefilled_message(root: &Path) -> String {
    let Some(task) = workflow::log_task(root) else {
        return String::new();
    };
    match task.id {
        Some(id) if task.conventional => format!("type({id}): "),
        Some(id) => format!("{id}: "),
        None => String::new(),
    }
}
