//! Push and "push as WIP", as jobs (T11, Q-262, Q-264, Q-275, Q-276): to the upstream, else to `origin` under the
//! branch's own name; in a workflow repo, a push to `origin` under that name goes through `push.sh` (ADR 0007).
//!
//! Nothing here forces or skips a hook, and a workflow repo's protected branch is never a destination. The remote and
//! the refspec are always explicit, and the person's settings that could widen them are overridden. Each push takes
//! a [`TrustProof`] only the trust gate makes and checks it covers its checkout before any process starts (Q-263).

use crate::trust::TrustProof;
use std::error::Error;
use std::ffi::OsStr;
use std::fmt;
use std::path::Path;
use std::process::Command;

use crate::git::{Git, GitCli, GitError, Head, REDIRECTING_VARIABLES, line};
use crate::interpreters::{Lookup, MissingInterpreter};
use crate::job::{Job, JobError, JobEvent, Jobs};
use crate::workflow::{Notice, is_workflow_repo, protected_branch};

/// Relative to the workspace root, with the slashes that bash reads on every platform.
const PUSH_SCRIPT: &str = ".claude/gw/scripts/push.sh";

/// Why a push did not start.
#[derive(Debug)]
pub enum PushError {
    /// A merge waits to be committed or aborted.
    MergeInProgress,
    /// `HEAD` is on no branch.
    Detached,
    /// The branch is the protected one of a workflow repo.
    Protected { branch: String },
    /// The branch tracks no remote branch and there is no `origin`.
    NoRemote { branch: String },
    /// The upstream is not a branch of its remote.
    UnsupportedUpstream { merge: String },
    /// `push.sh` or git would read the branch's name as something else: an option, a forced refspec, another ref.
    UnsafeName { branch: String },
    /// `remote.origin.push` is set: it would send the branch `push.sh` names somewhere else.
    PushRefspecs,
    /// Only a workflow repo pushes work in progress.
    NotAWorkflowRepo,
    /// The head commit's subject does not start with `WIP:`.
    NotWip { subject: String },
    /// A workflow repo whose settings cannot say which branch is the protected one.
    Settings(Notice),
    /// The workflow's script cannot run.
    Interpreter(MissingInterpreter),
    /// The job did not start.
    Job(JobError),
    /// Git could not be asked.
    Git(GitError),
}

impl fmt::Display for PushError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MergeInProgress => {
                f.write_str("a merge is in progress: commit it or abort it first")
            }
            Self::Detached => f.write_str("HEAD is detached: switch to a branch first"),
            Self::Protected { branch } => write!(
                f,
                "`{branch}` is the protected branch: it changes by pull request, T12"
            ),
            Self::NoRemote { branch } => {
                write!(f, "`{branch}` has no upstream and there is no `origin`")
            }
            Self::UnsupportedUpstream { merge } => {
                write!(
                    f,
                    "the upstream `{merge}` is not a branch that can be pushed"
                )
            }
            Self::UnsafeName { branch } => write!(
                f,
                "`{branch}` cannot be pushed under that name: rename the branch"
            ),
            Self::PushRefspecs => f.write_str(
                "`remote.origin.push` is set and would change where the branch goes: unset it, or push from a \
                 terminal",
            ),
            Self::NotAWorkflowRepo => f.write_str("this repository does not use the workflow"),
            Self::NotWip { subject } => write!(
                f,
                "only a head commit starting with `WIP:` is pushed as WIP, not `{subject}`"
            ),
            Self::Settings(notice) => notice.fmt(f),
            Self::Interpreter(error) => error.fmt(f),
            Self::Job(error) => error.fmt(f),
            Self::Git(error) => error.fmt(f),
        }
    }
}

impl Error for PushError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Interpreter(error) => Some(error),
            Self::Job(error) => Some(error),
            Self::Git(error) => Some(error),
            _ => None,
        }
    }
}

impl From<GitError> for PushError {
    fn from(error: GitError) -> Self {
        Self::Git(error)
    }
}

impl From<JobError> for PushError {
    fn from(error: JobError) -> Self {
        Self::Job(error)
    }
}

impl From<MissingInterpreter> for PushError {
    fn from(error: MissingInterpreter) -> Self {
        Self::Interpreter(error)
    }
}

/// Where the current branch tracks: the remote and the ref on it.
struct Tracked {
    remote: String,
    merge: String,
}

/// Pushes the current branch as the job of `root`: to its upstream, else to `origin` under its own name, setting the
/// upstream. Outside a workflow repo, an upstream named differently counts as none. In a workflow repo, a push to
/// `origin` under the branch's name runs `push.sh`, and a branch that tracks the protected one goes there too instead
/// of to its upstream. A rejection is in the job's result;
/// [`auth_failure`](crate::git::network::auth_failure) reads an authentication failure from it.
pub fn push(
    git: &GitCli,
    trust: TrustProof,
    jobs: &Jobs,
    root: &Path,
    lookup: &Lookup,
    handler: impl FnMut(JobEvent) + Send + 'static,
) -> Result<Job, PushError> {
    trust.allows(root)?;
    let (branch, protected) = pushable_branch(git, root)?;
    let mut tracked = tracked_upstream(git, root, &branch)?;
    if let (Some(upstream), Some(protected)) = (&tracked, &protected) {
        // Compared without case: a remote on a case-insensitive disk takes `Main` for `main`.
        let target = upstream.merge.strip_prefix("refs/heads/");
        if target.is_some_and(|name| name.eq_ignore_ascii_case(protected)) {
            tracked = None;
        }
    }
    // Outside the workflow a branch cut from `origin/main` tracks it: pushing there is nobody's intent (Q-288).
    if protected.is_none()
        && tracked.as_ref().is_some_and(|upstream| {
            let name = upstream.merge.strip_prefix("refs/heads/");
            name.is_some_and(|name| name != branch)
        })
    {
        tracked = None;
    }
    if let Some(upstream) = &tracked {
        if !upstream.merge.starts_with("refs/heads/") {
            return Err(PushError::UnsupportedUpstream {
                merge: upstream.merge.clone(),
            });
        }
        let own = upstream.remote == "origin" && upstream.merge == format!("refs/heads/{branch}");
        if !own || protected.is_none() {
            let refspec = format!("refs/heads/{branch}:{}", upstream.merge);
            let args = ["push", "--", &upstream.remote, &refspec];
            return start_git(git, jobs, root, &upstream.remote, &args, handler);
        }
    } else if !has_origin(git, root)? {
        return Err(PushError::NoRemote { branch });
    }
    if protected.is_none() {
        let refspec = format!("refs/heads/{branch}:refs/heads/{branch}");
        let args = ["push", "--set-upstream", "--", "origin", &refspec];
        return start_git(git, jobs, root, "origin", &args, handler);
    }
    // `push.sh` names the branch alone, which `remote.origin.push` maps to wherever it says.
    if !values(git, root, "remote.origin.push")?.is_empty() {
        return Err(PushError::PushRefspecs);
    }
    start_script(git, jobs, root, lookup, &[], &branch, handler)
}

/// `push.sh --wip` of the current branch as the job of `root`: only in a workflow repo, for a head commit whose
/// subject starts with `WIP:`, and never on the protected branch.
pub fn push_wip(
    git: &GitCli,
    trust: TrustProof,
    jobs: &Jobs,
    root: &Path,
    lookup: &Lookup,
    handler: impl FnMut(JobEvent) + Send + 'static,
) -> Result<Job, PushError> {
    trust.allows(root)?;
    if !is_workflow_repo(root) {
        return Err(PushError::NotAWorkflowRepo);
    }
    let (branch, _) = pushable_branch(git, root)?;
    let head = format!("refs/heads/{branch}");
    let subject = git.read(
        root,
        &[
            "log",
            "-1",
            "--no-show-signature",
            "--format=%s",
            &head,
            "--",
        ],
    )?;
    let subject = String::from_utf8_lossy(line(&subject)).into_owned();
    if !subject.starts_with("WIP:") {
        return Err(PushError::NotWip { subject });
    }
    if !has_origin(git, root)? {
        return Err(PushError::NoRemote { branch });
    }
    start_script(git, jobs, root, lookup, &["--wip"], &branch, handler)
}

/// The current branch, which may be pushed, and in a workflow repo the protected branch's name.
fn pushable_branch(git: &GitCli, root: &Path) -> Result<(String, Option<String>), PushError> {
    if git.git_path(root, "MERGE_HEAD")?.exists() {
        return Err(PushError::MergeInProgress);
    }
    let Head::Branch(branch) = git.head(root)? else {
        return Err(PushError::Detached);
    };
    if !is_workflow_repo(root) {
        return Ok((branch, None));
    }
    let protected = protected_branch(root).map_err(PushError::Settings)?;
    if branch.eq_ignore_ascii_case(&protected) {
        return Err(PushError::Protected { branch });
    }
    Ok((branch, Some(protected)))
}

/// The remote branch `branch` tracks; `None` when it tracks none or a local one.
fn tracked_upstream(git: &GitCli, root: &Path, branch: &str) -> Result<Option<Tracked>, GitError> {
    let remote = values(git, root, &format!("branch.{branch}.remote"))?;
    let merge = values(git, root, &format!("branch.{branch}.merge"))?;
    // The last remote and the first ref, as `@{u}` reads them.
    Ok(
        match (remote.into_iter().last(), merge.into_iter().next()) {
            (Some(remote), Some(merge)) if remote != "." => Some(Tracked { remote, merge }),
            _ => None,
        },
    )
}

/// Every value of the configuration variable `key`.
fn values(git: &GitCli, root: &Path, key: &str) -> Result<Vec<String>, GitError> {
    let args = ["config", "--get-all", key];
    let output = git.run(root, &args)?;
    match output.status.code() {
        Some(0) => Ok(String::from_utf8_lossy(&output.stdout)
            .lines()
            .map(str::to_owned)
            .collect()),
        // 1: the variable is not set.
        Some(1) => Ok(Vec::new()),
        _ => Err(GitCli::rejected(root, &args, &output)),
    }
}

fn has_origin(git: &GitCli, root: &Path) -> Result<bool, GitError> {
    let remotes = git.read(root, &["remote"])?;
    Ok(String::from_utf8_lossy(&remotes)
        .lines()
        .any(|remote| remote == "origin"))
}

fn start_git(
    git: &GitCli,
    jobs: &Jobs,
    root: &Path,
    remote: &str,
    args: &[&str],
    handler: impl FnMut(JobEvent) + Send + 'static,
) -> Result<Job, PushError> {
    let mut command = git.network_command(root, args)?;
    narrow(&mut command, remote);
    // A workflow repo's hook would skip the check on a stray value.
    command.env_remove("GW_PUSH_WIP");
    Ok(jobs.start(root, "push", command, handler)?)
}

fn start_script(
    git: &GitCli,
    jobs: &Jobs,
    root: &Path,
    lookup: &Lookup,
    flags: &[&str],
    branch: &str,
    handler: impl FnMut(JobEvent) + Send + 'static,
) -> Result<Job, PushError> {
    // The script hands the name alone to git: `+x` forces, `-x` is an option, `heads/main` is another branch.
    if ["-", "+", "refs/", "heads/"]
        .iter()
        .any(|start| branch.starts_with(start))
    {
        return Err(PushError::UnsafeName {
            branch: branch.to_owned(),
        });
    }
    let mut command = lookup.bash()?.command();
    // The script calls `python3` by name: `python` or `py -3` alone would let it start and die as "invalid config".
    lookup.python3()?;
    command
        .arg(PUSH_SCRIPT)
        .args(flags)
        .arg(branch)
        .current_dir(root);
    for name in REDIRECTING_VARIABLES {
        command.env_remove(name);
    }
    git.set_network_env(root, &mut command)?;
    narrow(&mut command, "origin");
    Ok(jobs.start(root, "push", command, handler)?)
}

/// Overrides the settings that make a push to `remote` send more than it names, force it or push elsewhere. Through
/// the environment, which reaches the git calls of a script and takes any remote name.
fn narrow(command: &mut Command, remote: &str) {
    let inherited = std::env::var_os("GIT_CONFIG_COUNT");
    let mirror = format!("remote.{remote}.mirror");
    let settings = [
        // A name without a destination keeps it, whatever the upstream is.
        ("push.default", "current"),
        ("push.followTags", "false"),
        ("push.recurseSubmodules", "no"),
        (mirror.as_str(), "false"),
        // `push.sh` and the hooks read subjects with `git log`, which would put gpg's report first.
        ("log.showSignature", "false"),
    ];
    // `git -c` settings inherited from whoever started the ADE would win over these.
    command.env_remove("GIT_CONFIG_PARAMETERS");
    command.envs(config_env(inherited.as_deref(), &settings));
}

/// The `GIT_CONFIG_*` variables that add `settings` after the `inherited` ones.
fn config_env(inherited: Option<&OsStr>, settings: &[(&str, &str)]) -> Vec<(String, String)> {
    let first: usize = inherited
        .and_then(OsStr::to_str)
        .and_then(|count| count.parse().ok())
        .unwrap_or(0);
    let mut env = Vec::new();
    for (index, (key, value)) in (first..).zip(settings) {
        env.push((format!("GIT_CONFIG_KEY_{index}"), (*key).to_owned()));
        env.push((format!("GIT_CONFIG_VALUE_{index}"), (*value).to_owned()));
    }
    env.push((
        "GIT_CONFIG_COUNT".to_owned(),
        (first + settings.len()).to_string(),
    ));
    env
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_are_added_after_the_inherited_ones() {
        let env = config_env(Some(OsStr::new("2")), &[("a.b", "c")]);
        let expected = [
            ("GIT_CONFIG_KEY_2", "a.b"),
            ("GIT_CONFIG_VALUE_2", "c"),
            ("GIT_CONFIG_COUNT", "3"),
        ]
        .map(|(name, value)| (name.to_owned(), value.to_owned()));
        assert_eq!(env, expected);
    }
}
