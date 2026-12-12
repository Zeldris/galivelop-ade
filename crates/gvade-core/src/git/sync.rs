//! Fetch and bringing in, as jobs (T11, Q-266): the upstream with plain git, a workflow repo's protected branch
//! through `merge-main.py` (ADR 0007).
//!
//! Each public function is the whole operation: it takes a [`TrustProof`] only the trust gate makes and checks it
//! covers its checkout ahead of every process it starts (Q-263). With a merge in progress all are refused.

use crate::git::incoming::{Target, refuse_changed_runs};
use crate::trust::TrustProof;
use std::error::Error;
use std::fmt;
use std::path::Path;
use std::process::Command;

use crate::git::branches::list_branches;
use crate::git::merge::start_merge;
use crate::git::status::Upstream;
use crate::git::{Git, GitCli, GitError, Head, REDIRECTING_VARIABLES, line};
use crate::interpreters::{Lookup, MissingInterpreter};
use crate::job::{Job, JobError, JobEvent, Jobs, Next};
use crate::workflow::{Notice, is_workflow_repo, protected_branch};

/// Relative to the workspace root.
const MERGE_MAIN: &str = ".claude/gw/scripts/merge-main.py";

/// An environment variable that is always empty, for `--config-env` to read.
pub(crate) const EMPTY_VARIABLE: &str = "GVADE_EMPTY";

/// Why a fetch or a bring in did not start.
#[derive(Debug)]
pub enum SyncError {
    /// A merge waits to be committed or aborted.
    MergeInProgress,
    /// `HEAD` is on no branch.
    Detached,
    /// The branch tracks nothing, or has no commit yet.
    NoUpstream { branch: String },
    /// The upstream's ref does not exist.
    UpstreamGone { upstream: String },
    /// The branch names no remote and there is no `origin`.
    NoRemote,
    /// The workspace does not use the workflow: it has no protected branch to bring in.
    NotAWorkflowRepo,
    /// A workflow repo whose settings cannot say which branch is the protected one.
    Settings(Notice),
    /// The workflow's script cannot run.
    Interpreter(MissingInterpreter),
    /// The job did not start.
    Job(JobError),
    /// A confirmed merge was agreed for another branch or another upstream commit than the current ones.
    Moved,
    /// Git could not be asked.
    Git(GitError),
}

impl fmt::Display for SyncError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MergeInProgress => {
                f.write_str("a merge is in progress: commit it or abort it first")
            }
            Self::Detached => f.write_str("HEAD is detached: switch to a branch first"),
            Self::NoUpstream { branch } => write!(f, "`{branch}` has no upstream to bring in"),
            Self::UpstreamGone { upstream } => {
                write!(f, "the upstream `{upstream}` is gone")
            }
            Self::NoRemote => {
                f.write_str("there is nothing to fetch: no upstream remote and no `origin`")
            }
            Self::NotAWorkflowRepo => f.write_str("this repository does not use the workflow"),
            Self::Settings(notice) => notice.fmt(f),
            Self::Interpreter(error) => error.fmt(f),
            Self::Job(error) => error.fmt(f),
            Self::Moved => f.write_str(
                "the branch or its upstream moved since the merge was asked: bring in again",
            ),
            Self::Git(error) => error.fmt(f),
        }
    }
}

impl Error for SyncError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Interpreter(error) => Some(error),
            Self::Job(error) => Some(error),
            Self::Git(error) => Some(error),
            _ => None,
        }
    }
}

impl From<GitError> for SyncError {
    fn from(error: GitError) -> Self {
        Self::Git(error)
    }
}

impl From<JobError> for SyncError {
    fn from(error: JobError) -> Self {
        Self::Job(error)
    }
}

impl From<MissingInterpreter> for SyncError {
    fn from(error: MissingInterpreter) -> Self {
        Self::Interpreter(error)
    }
}

/// What the person has agreed to when bringing in the upstream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Confirmation {
    /// Nothing: only a fast-forward.
    None,
    /// A merge commit, after hearing that the branches diverged. It is bound to what was heard: the merge is refused
    /// ([`SyncError::Moved`]) unless the current branch and the commit `@{u}` points at are still these.
    Merge {
        /// The current branch.
        branch: String,
        /// The commit of the upstream, as [`BringIn::Diverged`] gave it.
        upstream: String,
    },
}

/// What bringing in the upstream did.
pub enum BringIn {
    /// Both sides have commits of their own and no merge was confirmed: nothing ran.
    Diverged {
        ahead: usize,
        behind: usize,
        /// The current branch.
        branch: String,
        /// The commit `@{u}` points at, for [`Confirmation::Merge`].
        upstream: String,
    },
    /// The merge runs as this job; git's refusal or conflict is in its result.
    Started(Job),
}

/// `git fetch` of the remote of the current branch, else `origin`, without pruning, as the job of `root`.
/// [`auth_failure`](crate::git::network::auth_failure) reads an authentication failure from its result.
pub fn fetch(
    git: &GitCli,
    trust: TrustProof,
    jobs: &Jobs,
    root: &Path,
    handler: impl FnMut(JobEvent) + Send + 'static,
) -> Result<Job, SyncError> {
    trust.allows(root)?;
    refuse_merging(git, root)?;
    let remote = remote_to_fetch(git, root)?;
    // The flag wins over `fetch.prune` and `remote.<name>.prune`.
    let command = git.network_command(root, &["fetch", "--no-prune", "--", &remote])?;
    Ok(jobs.start(root, "fetch", command, handler)?)
}

/// `git merge --ff-only @{u}` as the job of `root`; once `confirmed` says so, `git merge --no-edit @{u}`. It merges
/// what was last fetched. In a workflow repo, another branch whose upstream is the protected branch on `origin` goes
/// through [`bring_in_protected`] instead, which asks for no confirmation.
pub fn bring_in_upstream(
    git: &GitCli,
    trust: TrustProof,
    jobs: &Jobs,
    root: &Path,
    lookup: &Lookup,
    confirmed: Confirmation,
    handler: impl FnMut(JobEvent) + Send + 'static,
) -> Result<BringIn, SyncError> {
    trust.allows(root)?;
    refuse_merging(git, root)?;
    let (branch, upstream) = upstream(git, root)?;
    if is_workflow_repo(root) {
        let protected = protected_branch(root).map_err(SyncError::Settings)?;
        if branch != protected && upstream.name == format!("origin/{protected}") {
            let job = bring_in_protected(git, trust, jobs, root, lookup, handler)?;
            return Ok(BringIn::Started(job));
        }
    }
    // `@{u}` is resolved once: what is checked is what is merged, whatever moves the ref meanwhile.
    let (full, sha) = resolve_upstream(git, root)?;
    let kind = if full.starts_with("refs/remotes/") {
        "remote-tracking branch"
    } else {
        "branch"
    };
    // The message git would write for `@{u}`.
    let message = format!("Merge {kind} '{}'", upstream.name);
    // The flags win over the person's `merge.autostash`, which can leave conflicts behind a successful exit.
    let args: &[&str] = match &confirmed {
        Confirmation::None if upstream.ahead > 0 && upstream.behind > 0 => {
            return Ok(BringIn::Diverged {
                ahead: upstream.ahead,
                behind: upstream.behind,
                branch,
                upstream: sha,
            });
        }
        Confirmation::None => &["merge", "--ff-only", "--no-autostash", "--no-squash", &sha],
        // `--ff` wins over `merge.ff=only`, which would refuse what the person confirmed.
        Confirmation::Merge {
            branch: agreed,
            upstream: agreed_sha,
        } => {
            if *agreed != branch || *agreed_sha != sha {
                return Err(SyncError::Moved);
            }
            &[
                "merge",
                "--ff",
                "--no-edit",
                "--no-autostash",
                "--no-squash",
                "--commit",
                "-m",
                &message,
                &sha,
            ]
        }
    };
    refuse_changed_runs(git, root, "merge", Target::Merge(&sha))?;
    // The network variables: a hook, or the lazy fetch of a partial clone, may reach a remote.
    // `branch.<name>.mergeoptions` is emptied: it can leave `HEAD` where it was, or pick a strategy that drops what
    // the upstream brings. Unlike `-c`, `--config-env` splits at the last `=`, and a branch name may hold one.
    let option = format!("--config-env=branch.{branch}.mergeoptions={EMPTY_VARIABLE}");
    let args: Vec<&str> = std::iter::once(option.as_str())
        .chain(args.iter().copied())
        .collect();
    let mut command = git.network_command(root, &args)?;
    command.env(EMPTY_VARIABLE, "");
    let job = start_merge(git, jobs, root, "bring in", command, None, handler)??;
    Ok(BringIn::Started(job))
}

/// The full name of `@{u}` and the commit it points at.
fn resolve_upstream(git: &GitCli, root: &Path) -> Result<(String, String), GitError> {
    let full = git.read(root, &["rev-parse", "--symbolic-full-name", "@{u}"])?;
    let full = String::from_utf8_lossy(line(&full)).into_owned();
    let sha = git.read(
        root,
        &[
            "rev-parse",
            "--verify",
            "--end-of-options",
            &format!("{full}^{{commit}}"),
        ],
    )?;
    Ok((full, String::from_utf8_lossy(line(&sha)).into_owned()))
}

/// Brings the protected branch into the current one through the workflow's `merge-main.py`, as the job of `root`; its
/// refusals are in the job's result. Without python it is refused, never done with plain git.
///
/// With an `origin`, the job's first step fetches the protected branch as the script does, and the script runs only
/// when merging what was fetched would not change what git or the workflow runs (Q-289); a failed fetch, an
/// authentication failure among them, or that refusal ends the job before the script starts. The script fetches
/// again, and `merge-main.py` is the repository's own: a commit pushed to the protected branch between the check and
/// that fetch is merged unchecked, so the check reads `origin/<protected>` right before the script starts. Without an
/// `origin` the script's fetch fails before it merges anything, so it runs alone.
pub fn bring_in_protected(
    git: &GitCli,
    trust: TrustProof,
    jobs: &Jobs,
    root: &Path,
    lookup: &Lookup,
    handler: impl FnMut(JobEvent) + Send + 'static,
) -> Result<Job, SyncError> {
    trust.allows(root)?;
    if !is_workflow_repo(root) {
        return Err(SyncError::NotAWorkflowRepo);
    }
    refuse_merging(git, root)?;
    current_branch(git, root)?;
    let protected = protected_branch(root).map_err(SyncError::Settings)?;
    // The script's commit and merge start hooks that call `python3` by name.
    let mut command: Command = lookup.python3()?.command();
    command
        .args([MERGE_MAIN, "--root", "."])
        .current_dir(root)
        // So that its lines and git's arrive in the order they happen.
        .env("PYTHONUNBUFFERED", "1")
        // Before Python 3.15 (PEP 686) its pipes on Windows use the ANSI code page, which cannot hold every path.
        .env("PYTHONUTF8", "1");
    for name in REDIRECTING_VARIABLES {
        command.env_remove(name);
    }
    git.set_network_env(root, &mut command)?;
    let remotes = git.read(root, &["remote"])?;
    if !String::from_utf8_lossy(&remotes)
        .lines()
        .any(|remote| remote == "origin")
    {
        return Ok(start_merge(
            git, jobs, root, "bring in", command, None, handler,
        )??);
    }
    let refspec = format!("+refs/heads/{protected}:refs/remotes/origin/{protected}");
    let fetch = git.network_command(root, &["fetch", "--no-prune", "--", "origin", &refspec])?;
    let (checker, workspace) = (git.clone(), root.to_path_buf());
    let next: Next = Box::new(move || {
        let fetched = format!("refs/remotes/origin/{protected}^{{commit}}");
        let sha = checker
            .read(
                &workspace,
                &["rev-parse", "--verify", "--end-of-options", &fetched],
            )
            .map_err(|error| error.to_string())?;
        let sha = String::from_utf8_lossy(line(&sha)).into_owned();
        refuse_changed_runs(&checker, &workspace, "merge", Target::Merge(&sha))
            .map_err(|error| error.to_string())?;
        Ok(command)
    });
    Ok(start_merge(
        git,
        jobs,
        root,
        "bring in",
        fetch,
        Some(next),
        handler,
    )??)
}

fn refuse_merging(git: &GitCli, root: &Path) -> Result<(), SyncError> {
    if git.git_path(root, "MERGE_HEAD")?.exists() {
        Err(SyncError::MergeInProgress)
    } else {
        Ok(())
    }
}

fn current_branch(git: &GitCli, root: &Path) -> Result<String, SyncError> {
    match git.head(root)? {
        Head::Branch(name) => Ok(name),
        Head::Detached(_) => Err(SyncError::Detached),
    }
}

/// The current branch and its upstream, which exists.
fn upstream(git: &GitCli, root: &Path) -> Result<(String, Upstream), SyncError> {
    let branch = current_branch(git, root)?;
    let list = list_branches(git, root)?;
    let upstream = list
        .local
        .into_iter()
        .chain(list.sessions)
        .find(|local| local.current)
        .and_then(|local| local.upstream)
        .ok_or_else(|| SyncError::NoUpstream {
            branch: branch.clone(),
        })?;
    if upstream.gone {
        return Err(SyncError::UpstreamGone {
            upstream: upstream.name,
        });
    }
    Ok((branch, upstream))
}

/// The remote of the current branch, else `origin`.
fn remote_to_fetch(git: &GitCli, root: &Path) -> Result<String, SyncError> {
    if let Head::Branch(branch) = git.head(root)? {
        let key = format!("branch.{branch}.remote");
        let args = ["config", "--get", &key];
        let output = git.run(root, &args)?;
        match output.status.code() {
            Some(0) => {
                let remote = String::from_utf8_lossy(line(&output.stdout)).into_owned();
                // `.` is this repository: the upstream is a local branch.
                if remote != "." {
                    return Ok(remote);
                }
            }
            // 1: the variable is not set.
            Some(1) => {}
            _ => return Err(GitCli::rejected(root, &args, &output).into()),
        }
    }
    let remotes = git.read(root, &["remote"])?;
    String::from_utf8_lossy(&remotes)
        .lines()
        .find(|remote| *remote == "origin")
        .map(str::to_owned)
        .ok_or(SyncError::NoRemote)
}
