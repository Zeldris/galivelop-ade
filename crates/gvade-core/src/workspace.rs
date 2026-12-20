//! Opening a working tree as a workspace (Q-79, Q-88).

use std::error::Error;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::git::{Git, GitError, Head};

/// A git working tree opened in the ADE.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Workspace {
    /// The top level of the working tree.
    pub root: PathBuf,
    /// The name of the root folder.
    pub name: String,
    /// The current branch, or the short sha of a detached `HEAD`.
    pub head: Head,
    /// Whether the repository uses Galivelop-workflow: `.claude/gw.json` exists.
    pub uses_workflow: bool,
}

/// Why a path cannot be opened as a workspace.
#[derive(Debug)]
pub enum OpenError {
    /// Nothing exists at the path.
    PathNotFound { path: PathBuf },
    /// The path is not inside a git working tree.
    NotARepository { path: PathBuf },
    /// The path belongs to a bare repository, which has no working tree.
    BareRepository { path: PathBuf },
    /// Git could not answer.
    Git(GitError),
}

impl fmt::Display for OpenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PathNotFound { path } => write!(f, "`{}` does not exist", path.display()),
            Self::NotARepository { path } => {
                write!(f, "`{}` is not inside a git working tree", path.display())
            }
            Self::BareRepository { path } => write!(
                f,
                "`{}` belongs to a bare repository, which has no working tree",
                path.display()
            ),
            Self::Git(error) => error.fmt(f),
        }
    }
}

impl Error for OpenError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            // Its message is already this one's.
            Self::Git(error) => error.source(),
            _ => None,
        }
    }
}

impl From<GitError> for OpenError {
    fn from(error: GitError) -> Self {
        match error {
            GitError::NotAWorkTree { path } => Self::NotARepository { path },
            GitError::Bare { path } => Self::BareRepository { path },
            other => Self::Git(other),
        }
    }
}

impl Workspace {
    /// Opens the working tree holding `path`, a folder or a file. A linked worktree opens as itself.
    pub fn open(git: &dyn Git, path: &Path) -> Result<Self, OpenError> {
        if let Err(error) = fs::metadata(path)
            && matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
            )
        {
            return Err(OpenError::PathNotFound {
                path: path.to_path_buf(),
            });
        }
        let root = git.top_level(path)?;
        let head = git.head(&root)?;
        let name = folder_name(&root);
        let uses_workflow = root.join(".claude").join("gw.json").exists();
        Ok(Self {
            root,
            name,
            head,
            uses_workflow,
        })
    }
}

/// The name of a workspace at `root`: its folder's.
pub(crate) fn folder_name(root: &Path) -> String {
    // Only a repository at the root of a filesystem has no folder name.
    root.file_name()
        .unwrap_or(root.as_os_str())
        .to_string_lossy()
        .into_owned()
}

/// The initials of a workspace name, for the folded sidebar: the first character of its first two words, in upper
/// case. Words are separated by spaces, `-`, `_` or `.`; a name made only of separators gives its first one.
pub fn initials(name: &str) -> String {
    let words = name
        .split(|c: char| c.is_whitespace() || matches!(c, '-' | '_' | '.'))
        .filter(|word| !word.is_empty());
    let found: String = words
        .take(2)
        .filter_map(|word| word.chars().next())
        // One character each, also for those whose upper case is longer (`ß`).
        .filter_map(|first| first.to_uppercase().next())
        .collect();
    if found.is_empty() {
        name.trim().chars().take(1).collect()
    } else {
        found
    }
}
