//! Branches of a workspace: list, switch, create from `HEAD`, delete merged (T11, Q-265, Q-277).
//!
//! A branch of a session or of another worktree is listed apart and is never switched to or deleted here: the cleanup
//! view owns it. The calls that change it run the repository's hooks: each takes a [`TrustProof`] only the trust gate
//! makes and checks it covers its checkout before any process starts (Q-263).

use crate::git::incoming::{Target, refuse_changed_runs};
use crate::trust::TrustProof;
use std::error::Error;
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::Output;

use crate::git::status::Upstream;
use crate::git::{GitCli, GitError, line, path_from};
use crate::session::branch_prefix;

/// A branch under `refs/heads/`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalBranch {
    pub name: String,
    /// It is the one checked out in the workspace.
    pub current: bool,
    pub upstream: Option<Upstream>,
    /// The worktree it is checked out in, the workspace's included.
    pub worktree: Option<PathBuf>,
}

/// A branch of a remote that no local branch tracks or is named after, as of the last fetch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteBranch {
    pub remote: String,
    /// Without the remote.
    pub name: String,
    /// Its name has the session prefix: it cannot be switched to here.
    pub session: bool,
}

/// The branches of a workspace, each list sorted by ref name. A repository with no commit yet has none.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BranchList {
    /// Local branches that are not in `sessions`.
    pub local: Vec<LocalBranch>,
    /// Local branches with the session prefix, or checked out in a worktree other than the workspace.
    pub sessions: Vec<LocalBranch>,
    pub remote_only: Vec<RemoteBranch>,
}

/// Why a branch operation did not happen.
#[derive(Debug)]
pub enum BranchError {
    /// `git check-ref-format` rejects the name, or it is a shorthand for another one.
    InvalidName { name: String },
    /// The name has the session prefix, which is kept for sessions.
    SessionPrefix { name: String, prefix: String },
    /// The branch is a session's or another worktree's.
    SessionBranch { name: String },
    /// There is no such branch.
    NoSuchBranch { name: String },
    /// A merge waits to be committed or aborted.
    MergeInProgress,
    /// Git refused; its own words.
    Refused { message: String },
    /// Git could not be asked.
    Git(GitError),
}

impl fmt::Display for BranchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidName { name } => write!(f, "`{name}` is not a valid branch name"),
            Self::SessionPrefix { name, prefix } => write!(
                f,
                "`{name}` starts with `{prefix}`, which is kept for session branches"
            ),
            Self::SessionBranch { name } => write!(
                f,
                "`{name}` belongs to a session or worktree: the cleanup view handles it"
            ),
            Self::NoSuchBranch { name } => write!(f, "there is no branch `{name}`"),
            Self::MergeInProgress => {
                f.write_str("a merge is in progress: commit it or abort it first")
            }
            Self::Refused { message } => f.write_str(message),
            Self::Git(error) => error.fmt(f),
        }
    }
}

impl Error for BranchError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Git(error) => Some(error),
            _ => None,
        }
    }
}

impl From<GitError> for BranchError {
    fn from(error: GitError) -> Self {
        Self::Git(error)
    }
}

/// The branches of the workspace at `root`.
pub fn list_branches(git: &GitCli, root: &Path) -> Result<BranchList, GitError> {
    let prefix = branch_prefix(root);
    let remotes = git.read(root, &["remote"])?;
    let remotes: Vec<String> = String::from_utf8_lossy(&remotes)
        .lines()
        .map(str::to_owned)
        .collect();
    // Each ref gives these fields, each ended by a NUL, then a newline.
    let format = "--format=%(refname)%00%(upstream)%00%(upstream:track,nobracket)%00%(HEAD)%00\
                  %(worktreepath)%00%(symref)%00";
    let output = git.read(
        root,
        &["for-each-ref", format, "refs/heads", "refs/remotes"],
    )?;
    let mut list = BranchList::default();
    let mut tracked = Vec::new();
    let mut remote_refs = Vec::new();
    let fields: Vec<&[u8]> = output.split(|byte| *byte == 0).collect();
    for entry in fields.as_chunks::<6>().0 {
        let text = |field: &[u8]| String::from_utf8_lossy(field).into_owned();
        let refname = text(entry[0].strip_prefix(b"\n").unwrap_or(entry[0]));
        // `origin/HEAD` and the like only point at another branch.
        if !entry[5].is_empty() {
            continue;
        }
        let Some(name) = refname.strip_prefix("refs/heads/") else {
            remote_refs.push(refname);
            continue;
        };
        let upstream = (!entry[1].is_empty()).then(|| {
            let full = text(entry[1]);
            tracked.push(full.clone());
            upstream_of(&full, &text(entry[2]))
        });
        let current = entry[3] == b"*";
        let worktree = (!entry[4].is_empty()).then(|| path_from(entry[4]));
        let elsewhere = worktree.is_some() && !current;
        let branch = LocalBranch {
            name: name.to_owned(),
            current,
            upstream,
            worktree,
        };
        if elsewhere || branch.name.starts_with(&prefix) {
            list.sessions.push(branch);
        } else {
            list.local.push(branch);
        }
    }
    for refname in remote_refs {
        if tracked.contains(&refname) {
            continue;
        }
        let Some(short) = refname.strip_prefix("refs/remotes/") else {
            continue;
        };
        // A remote's name may hold slashes: the longest that fits.
        let Some((remote, name)) = remotes
            .iter()
            .filter_map(|remote| {
                let name = short.strip_prefix(remote.as_str())?.strip_prefix('/')?;
                Some((remote, name))
            })
            .max_by_key(|(remote, _)| remote.len())
        else {
            continue;
        };
        if list
            .local
            .iter()
            .chain(&list.sessions)
            .any(|branch| branch.name == name)
        {
            continue;
        }
        list.remote_only.push(RemoteBranch {
            remote: remote.clone(),
            name: name.to_owned(),
            session: name.starts_with(&prefix),
        });
    }
    Ok(list)
}

/// The upstream `full` (a ref name) and what `%(upstream:track,nobracket)` says: `ahead 1, behind 2`, `gone` or
/// nothing.
fn upstream_of(full: &str, track: &str) -> Upstream {
    let name = full
        .strip_prefix("refs/remotes/")
        .or_else(|| full.strip_prefix("refs/heads/"))
        .unwrap_or(full);
    let count = |word: &str| {
        track
            .split(", ")
            .find_map(|part| part.strip_prefix(word)?.trim().parse().ok())
            .unwrap_or(0)
    };
    Upstream {
        name: name.to_owned(),
        gone: track == "gone",
        ahead: count("ahead"),
        behind: count("behind"),
    }
}

/// The local branch called exactly `name`, when it may be switched to or deleted.
fn own_branch(git: &GitCli, root: &Path, name: &str) -> Result<LocalBranch, BranchError> {
    let list = list_branches(git, root)?;
    let session = || BranchError::SessionBranch {
        name: name.to_owned(),
    };
    if list.sessions.iter().any(|branch| branch.name == name) {
        return Err(session());
    }
    list.local
        .into_iter()
        .find(|branch| branch.name == name)
        .ok_or_else(|| BranchError::NoSuchBranch {
            name: name.to_owned(),
        })
}

/// Runs a call that changes the repository, with its hooks and the person's environment.
fn change(git: &GitCli, root: &Path, args: &[&str]) -> Result<(), BranchError> {
    let output: Output = git.run_with_hooks(root, args, b"")?;
    if output.status.success() {
        Ok(())
    } else {
        Err(BranchError::Refused {
            message: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        })
    }
}

/// `git switch` to the local branch `name`; git refuses what would lose changes.
pub fn switch_branch(
    git: &GitCli,
    trust: TrustProof,
    root: &Path,
    name: &str,
) -> Result<(), BranchError> {
    trust.allows(root)?;
    own_branch(git, root, name)?;
    let target = format!("refs/heads/{name}");
    let sha = commit_of(git, root, &target)?;
    refuse_changed_runs(git, root, "switch", Target::Commit(&sha))?;
    still_at(git, root, &target, &sha)?;
    change(git, root, &["switch", "--no-guess", name])
}

/// The commit `reference` points at.
fn commit_of(git: &GitCli, root: &Path, reference: &str) -> Result<String, BranchError> {
    let peeled = format!("{reference}^{{commit}}");
    let sha = git.read(
        root,
        &["rev-parse", "--verify", "--end-of-options", &peeled],
    )?;
    Ok(String::from_utf8_lossy(line(&sha)).into_owned())
}

/// Refuses when `reference` moved away from the `sha` that was checked: what is switched to is what was checked.
fn still_at(git: &GitCli, root: &Path, reference: &str, sha: &str) -> Result<(), BranchError> {
    if commit_of(git, root, reference)? == sha {
        Ok(())
    } else {
        Err(BranchError::Refused {
            message: format!("`{reference}` moved while it was checked; try again"),
        })
    }
}

/// Creates the local branch tracking `remote`'s `name` and switches to it.
pub fn switch_remote_branch(
    git: &GitCli,
    trust: TrustProof,
    root: &Path,
    remote: &str,
    name: &str,
) -> Result<(), BranchError> {
    trust.allows(root)?;
    let list = list_branches(git, root)?;
    let Some(found) = list
        .remote_only
        .iter()
        .find(|branch| branch.remote == remote && branch.name == name)
    else {
        return Err(BranchError::NoSuchBranch {
            name: format!("{remote}/{name}"),
        });
    };
    if found.session {
        return Err(BranchError::SessionBranch {
            name: name.to_owned(),
        });
    }
    let start = format!("refs/remotes/{remote}/{name}");
    let sha = commit_of(git, root, &start)?;
    refuse_changed_runs(git, root, "switch", Target::Commit(&sha))?;
    still_at(git, root, &start, &sha)?;
    change(git, root, &["switch", "--create", name, "--track", &start])
}

/// With a merge in progress only its abort and its commit are allowed (Q-268); git itself refuses to switch, not to
/// create or delete.
fn refuse_merging(git: &GitCli, root: &Path) -> Result<(), BranchError> {
    if git.git_path(root, "MERGE_HEAD")?.exists() {
        Err(BranchError::MergeInProgress)
    } else {
        Ok(())
    }
}

/// Creates the branch `name` at `HEAD`, without switching to it.
pub fn create_branch(
    git: &GitCli,
    trust: TrustProof,
    root: &Path,
    name: &str,
) -> Result<(), BranchError> {
    trust.allows(root)?;
    refuse_merging(git, root)?;
    let args = ["check-ref-format", "--branch", name];
    let checked = git.run(root, &args)?;
    let invalid = || BranchError::InvalidName {
        name: name.to_owned(),
    };
    match checked.status.code() {
        // `@{-1}` passes, answered with the branch it stands for.
        Some(0) if line(&checked.stdout) == name.as_bytes() => {}
        Some(0) => return Err(invalid()),
        _ if String::from_utf8_lossy(&checked.stderr).contains("not a valid branch name") => {
            return Err(invalid());
        }
        _ => return Err(GitCli::rejected(root, &args, &checked).into()),
    }
    let prefix = branch_prefix(root);
    if name.starts_with(&prefix) {
        return Err(BranchError::SessionPrefix {
            name: name.to_owned(),
            prefix,
        });
    }
    change(git, root, &["branch", "--no-track", name, "HEAD"])
}

/// `git branch -d`: git deletes the branch only when it is merged (into its upstream, else into `HEAD`).
pub fn delete_branch(
    git: &GitCli,
    trust: TrustProof,
    root: &Path,
    name: &str,
) -> Result<(), BranchError> {
    trust.allows(root)?;
    refuse_merging(git, root)?;
    own_branch(git, root, name)?;
    change(git, root, &["branch", "-d", "--", name])
}
