//! Environment of fetch and push, and reading their authentication failures.
//!
//! [`GitCli::network_command`] gives the command that a job runs; [`auth_failure`] reads what it printed.

use std::error::Error;
use std::ffi::OsStr;
use std::fmt;
use std::path::Path;
use std::process::Command;

use super::{GitCli, GitError};
use crate::job::JobResult;

/// The ssh that git uses when the person chose none: it fails instead of asking for a password or a host key.
const BATCH_SSH: &str = "ssh -o BatchMode=yes";

/// What git and ssh say when the remote did not let them in.
const AUTH_FAILURES: [&str; 4] = [
    "Authentication failed",
    "could not read Username",
    "could not read Password",
    "Permission denied (publickey",
];

/// The variables a fetch or push runs with; `ssh_command` and `ssh` are the inherited `GIT_SSH_COMMAND` and
/// `GIT_SSH`, `ssh_configured` whether `core.sshCommand` is set.
pub fn network_env(
    ssh_command: Option<&OsStr>,
    ssh: Option<&OsStr>,
    ssh_configured: bool,
) -> Vec<(&'static str, &'static str)> {
    let mut env = vec![
        ("GIT_TERMINAL_PROMPT", "0"),
        // English messages, which `auth_failure` reads. The repository's hooks and the workflow's scripts inherit it,
        // so their translated messages come out in English too; the locale and encoding stay the person's.
        ("LANGUAGE", "en"),
    ];
    // Git prefers `GIT_SSH_COMMAND`, then `core.sshCommand`, then `GIT_SSH`: ours would replace any of the last two.
    if ssh_command.is_none() && ssh.is_none_or(OsStr::is_empty) && !ssh_configured {
        env.push(("GIT_SSH_COMMAND", BATCH_SSH));
    }
    env
}

impl GitCli {
    /// `git <args>` in `dir`, for an operation that talks to a remote, to run as a job: it never prompts on a
    /// terminal and uses the configured credential helpers. The repository's hooks run with the person's environment
    /// plus the variables of [`network_env`], `LANGUAGE=en` among them.
    pub fn network_command(&self, dir: &Path, args: &[&str]) -> Result<Command, GitError> {
        let mut command = self.bare_command();
        command.arg("-C").arg(dir).args(args);
        self.set_network_env(dir, &mut command)?;
        Ok(command)
    }

    /// Adds the variables of [`network_env`] for the workspace at `dir` to `command`.
    pub(crate) fn set_network_env(
        &self,
        dir: &Path,
        command: &mut Command,
    ) -> Result<(), GitError> {
        let ssh_command = std::env::var_os("GIT_SSH_COMMAND");
        let ssh = std::env::var_os("GIT_SSH");
        command.envs(network_env(
            ssh_command.as_deref(),
            ssh.as_deref(),
            self.has_ssh_command(dir)?,
        ));
        Ok(())
    }

    fn has_ssh_command(&self, dir: &Path) -> Result<bool, GitError> {
        let args = ["config", "--get", "core.sshCommand"];
        let output = self.run(dir, &args)?;
        match output.status.code() {
            Some(0) => Ok(true),
            // 1: the variable is not set.
            Some(1) => Ok(false),
            _ => Err(Self::rejected(dir, &args, &output)),
        }
    }
}

/// The remote refused the credentials, or there were none to give it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthFailed {
    /// The line of output that says so.
    pub line: String,
}

impl fmt::Display for AuthFailed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "authentication with the remote failed; run `gh auth login` and try again ({})",
            self.line
        )
    }
}

impl Error for AuthFailed {}

/// The authentication failure of a fetch or push job; `None` when it succeeded, was cancelled or failed otherwise.
pub fn auth_failure(result: &JobResult) -> Option<AuthFailed> {
    if result.cancelled || result.success() {
        return None;
    }
    result
        .last_lines
        .iter()
        .find(|line| AUTH_FAILURES.iter().any(|failure| line.contains(failure)))
        .map(|line| AuthFailed {
            line: line.trim().to_owned(),
        })
}
