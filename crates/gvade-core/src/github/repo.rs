//! The GitHub repo of a workspace: owner and name from `git remote get-url origin`, github.com only (Q-308).

use std::fmt;
use std::path::Path;
use std::process::{Command, Stdio};

/// A repo on github.com.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Repo {
    pub owner: String,
    pub name: String,
}

impl fmt::Display for Repo {
    /// `owner/name`, as `-R` takes it.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.owner, self.name)
    }
}

/// Why a workspace has no GitHub repo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OriginError {
    /// There is no `origin` remote (or no repository to ask).
    NoOrigin,
    /// The remote is on another host.
    OtherHost(String),
    /// The remote is not an address of a repo this reads.
    Unparseable(String),
}

impl fmt::Display for OriginError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoOrigin => write!(f, "this repo has no `origin` remote"),
            Self::OtherHost(host) => write!(f, "`origin` is on {host}, not on github.com"),
            Self::Unparseable(url) => write!(f, "`origin` ({url}) is not a GitHub repo address"),
        }
    }
}

impl std::error::Error for OriginError {}

/// The repo `url` names, in the forms `https://[user@]github.com/o/r[.git]`, `ssh://git@github.com/o/r[.git]` and
/// `git@github.com:o/r[.git]`. A user's password or token in the address is ignored, and never kept.
pub fn parse_remote_url(url: &str) -> Result<Repo, OriginError> {
    let url = url.trim();
    let unparseable = || OriginError::Unparseable(crate::github::redact(&strip_secret(url)));
    if url.is_empty() {
        return Err(OriginError::NoOrigin);
    }
    let (host, path) = if let Some((scheme, rest)) = url.split_once("://") {
        if !matches!(scheme, "https" | "http" | "ssh" | "git") {
            return Err(unparseable());
        }
        let (authority, path) = rest.split_once('/').ok_or_else(unparseable)?;
        let host = authority
            .rsplit_once('@')
            .map_or(authority, |(_, host)| host);
        // A port is not part of the host.
        (host.split(':').next().unwrap_or(host), path)
    } else {
        // `[user@]host:owner/name`; a local path has no such host.
        let (left, path) = url.split_once(':').ok_or_else(unparseable)?;
        let host = left.rsplit_once('@').map_or(left, |(_, host)| host);
        if host.len() < 2 || host.contains('/') || host.contains('\\') || path.starts_with('/') {
            return Err(unparseable());
        }
        (host, path)
    };
    if host.is_empty() {
        return Err(unparseable());
    }
    if !host.eq_ignore_ascii_case("github.com") {
        return Err(OriginError::OtherHost(host.to_ascii_lowercase()));
    }
    let path = path.trim_end_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    let mut parts = path.split('/');
    match (parts.next(), parts.next(), parts.next()) {
        (Some(owner), Some(name), None) if !owner.is_empty() && !name.is_empty() => Ok(Repo {
            owner: owner.to_string(),
            name: name.to_string(),
        }),
        _ => Err(unparseable()),
    }
}

/// The address without what may be a password or token before the `@` of its authority.
fn strip_secret(url: &str) -> String {
    match url.split_once("://") {
        Some((scheme, rest)) => match rest.split_once('/') {
            Some((authority, path)) => {
                let host = authority
                    .rsplit_once('@')
                    .map_or(authority, |(_, host)| host);
                format!("{scheme}://{host}/{path}")
            }
            None => format!("{scheme}://…"),
        },
        None => url.to_string(),
    }
}

/// The repo of the `origin` remote of the repository at `workspace`.
pub fn repo_from_origin(workspace: &Path) -> Result<Repo, OriginError> {
    let output = Command::new("git")
        .arg("-C")
        .arg(workspace)
        .args(["remote", "get-url", "origin"])
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .stdin(Stdio::null())
        .output()
        .map_err(|_| OriginError::NoOrigin)?;
    if !output.status.success() {
        return Err(OriginError::NoOrigin);
    }
    parse_remote_url(&String::from_utf8_lossy(&output.stdout))
}
