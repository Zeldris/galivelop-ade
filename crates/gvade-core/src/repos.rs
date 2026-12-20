//! Listing the repositories of a repos folder (Q-90, Q-91). Each listing asks git once per repository (Q-92), so the
//! interface makes it on a thread of its own.

use std::cmp::Reverse;
use std::error::Error;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::git::{Git, GitError, Head};

/// A repository found in a repos folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoEntry {
    /// The root of its working tree as git gives it, the same form as [`crate::workspace::Workspace::root`] and
    /// [`crate::state::RecentEntry::path`]: through a symlinked repos folder or child, the folder it resolves to.
    pub path: PathBuf,
    /// The name of the folder in the repos folder; what is not Unicode in it is replaced.
    pub name: String,
    /// The current branch, or the short sha of a detached `HEAD`.
    pub head: Head,
    /// The time of the commit at `HEAD`; `None` with no commits yet.
    pub last_commit: Option<SystemTime>,
}

/// A child with a `.git` folder that git could not answer for.
#[derive(Debug)]
pub struct BrokenRepo {
    /// The folder, as a child of the repos folder.
    pub path: PathBuf,
    /// The name of the folder.
    pub name: String,
    /// Why there is no entry for it.
    pub error: GitError,
}

/// What a repos folder holds.
#[derive(Debug)]
pub struct RepoListing {
    /// Newest last commit first, those with no commits at the end; equal times by name.
    pub repos: Vec<RepoEntry>,
    /// The repositories that could not be read, by name.
    pub broken: Vec<BrokenRepo>,
}

impl RepoListing {
    /// The repositories whose name contains `text`, whatever the case, in listing order.
    pub fn filtered(&self, text: &str) -> impl Iterator<Item = &RepoEntry> {
        self.repos
            .iter()
            .filter(move |repo| name_matches(&repo.name, text))
    }
}

/// Why a repos folder cannot be listed.
#[derive(Debug)]
pub enum ReposError {
    /// The folder does not exist or cannot be read.
    Folder { path: PathBuf, source: io::Error },
    /// Git could not be run at all.
    Git(GitError),
}

impl fmt::Display for ReposError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Folder { path, source } => {
                write!(f, "could not read `{}`: {source}", path.display())
            }
            Self::Git(error) => error.fmt(f),
        }
    }
}

impl Error for ReposError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Folder { source, .. } => Some(source),
            // Its message is already this one's.
            Self::Git(error) => error.source(),
        }
    }
}

/// Lists the direct children of `folder` whose `.git` is a folder; linked worktrees, whose `.git` is a file, are left
/// out. A repository that cannot be read goes to [`RepoListing::broken`] and the others are still listed.
pub fn list_repos(git: &dyn Git, folder: &Path) -> Result<RepoListing, ReposError> {
    let unreadable = |source| ReposError::Folder {
        path: folder.to_path_buf(),
        source,
    };
    let mut repos = Vec::new();
    let mut broken = Vec::new();
    for child in fs::read_dir(folder).map_err(unreadable)? {
        let path = child.map_err(unreadable)?.path();
        if !path.join(".git").is_dir() {
            continue;
        }
        let name = path
            .file_name()
            .unwrap_or(path.as_os_str())
            .to_string_lossy()
            .into_owned();
        match read_repo(git, &path) {
            Ok((top, head, last_commit)) => repos.push(RepoEntry {
                path: top,
                name,
                head,
                last_commit,
            }),
            // Without a git that runs there is nothing to say about any of them.
            Err(error @ (GitError::Missing { .. } | GitError::Spawn { .. })) => {
                return Err(ReposError::Git(error));
            }
            Err(error) => broken.push(BrokenRepo { path, name, error }),
        }
    }
    repos.sort_by_cached_key(|repo| {
        (
            Reverse(repo.last_commit),
            repo.name.to_lowercase(),
            repo.path.clone(),
        )
    });
    broken.sort_by_cached_key(|repo| (repo.name.to_lowercase(), repo.path.clone()));
    Ok(RepoListing { repos, broken })
}

type RepoFacts = (PathBuf, Head, Option<SystemTime>);

fn read_repo(git: &dyn Git, path: &Path) -> Result<RepoFacts, GitError> {
    let Some(top) = own_top_level(git, path)? else {
        return Err(GitError::NotAWorkTree {
            path: path.to_path_buf(),
        });
    };
    Ok((top.clone(), git.head(&top)?, git.last_commit_time(&top)?))
}

/// Whether `path` is itself the top level of a working tree. Git's answer alone is not enough: from a folder that is
/// not a repository (an empty `.git`, say) it walks up and answers for a parent one.
pub(crate) fn is_top_level(git: &dyn Git, path: &Path) -> Result<bool, GitError> {
    Ok(own_top_level(git, path)?.is_some())
}

/// The top level git gives for `path` when `path` is itself that top level, `None` when it belongs to another one.
fn own_top_level(git: &dyn Git, path: &Path) -> Result<Option<PathBuf>, GitError> {
    let top = git.top_level(path)?;
    let real = |path: &Path| {
        fs::canonicalize(path).map_err(|error| GitError::Failed {
            command: format!("resolving {}", path.display()),
            stderr: error.to_string(),
        })
    };
    Ok((real(&top)? == real(path)?).then_some(top))
}

/// Whether `name` contains `text`, whatever the case; an empty text matches every name.
pub fn name_matches(name: &str, text: &str) -> bool {
    name.to_lowercase().contains(&text.to_lowercase())
}
