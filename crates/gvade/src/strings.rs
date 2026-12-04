//! Every interface string, in English, in this module alone (Q-89), ready for translation. What git, the system or
//! the core's state file say about a failure goes through as they say it.

use std::path::Path;

use gvade_core::content::ReadError;
use gvade_core::git::GitError;
use gvade_core::repos::{BrokenRepo, ReposError};
use gvade_core::state::{SetAside, StateError};
use gvade_core::workspace::OpenError;

/// Start of the notice of a state file that was renamed.
pub const STATE_SET_ASIDE: &str = "The saved state could not be used";
/// Start of the notice of a state file that could not be loaded nor renamed.
pub const STATE_NOT_LOADED: &str = "The saved state could not be loaded";
/// Start of the notice of a failed save.
pub const STATE_NOT_SAVED: &str = "Your changes could not be saved";
/// The system names no folder for the state file.
pub const NO_CONFIG_FOLDER: &str =
    "No config folder was found: what you open will not be remembered.";

/// The notice of a state file that was renamed.
pub fn state_set_aside(report: &SetAside) -> String {
    format!(
        "{STATE_SET_ASIDE} ({}). The file was kept as {}.",
        report.reason,
        report.moved_to.display()
    )
}

/// The notice of a state file that could not be loaded.
pub fn state_not_loaded(error: &StateError) -> String {
    format!("{STATE_NOT_LOADED}: {}", state_error(error))
}

/// The notice of a failed save.
pub fn state_not_saved(error: &StateError) -> String {
    format!("{STATE_NOT_SAVED}: {}", state_error(error))
}

fn state_error(error: &StateError) -> String {
    match error {
        StateError::SetAside {
            path,
            reason,
            source,
        } => format!(
            "{} could not be used ({reason}) and could not be renamed to keep it: {source}",
            path.display()
        ),
        StateError::Write {
            path,
            source,
            set_aside,
        } => {
            let failed = format!("{} could not be written: {source}", path.display());
            match set_aside {
                Some(report) => format!("{failed}. {}", state_set_aside(report)),
                None => failed,
            }
        }
    }
}

/// Opening a path where there is nothing.
pub fn path_not_found(path: &Path) -> String {
    format!("{} does not exist.", path.display())
}

/// Opening a path outside git.
pub fn not_a_repository(path: &Path) -> String {
    format!("{} is not inside a git repository.", path.display())
}

/// Opening a bare repository.
pub fn bare_repository(path: &Path) -> String {
    format!(
        "{} belongs to a bare repository, which has no files to show.",
        path.display()
    )
}

/// Opening a known repository that is no longer there.
pub fn repository_missing(path: &Path) -> String {
    format!(
        "{} is missing: it is gone or is no longer a git repository.",
        path.display()
    )
}

/// Opening a known repository that git or the filesystem could not answer for.
pub fn repository_unverified(path: &Path, reason: &str) -> String {
    format!("{} could not be checked: {reason}", path.display())
}

/// There is no git to run.
pub fn git_missing(program: &Path) -> String {
    format!(
        "git was not found (tried to run {}). Install git or check the PATH.",
        program.display()
    )
}

/// Why git gave no answer.
pub fn git_error(error: &GitError) -> String {
    match error {
        GitError::Missing { program } => git_missing(program),
        GitError::Spawn { program, source } => {
            format!("{} could not be run: {source}", program.display())
        }
        GitError::NotAWorkTree { path } => not_a_repository(path),
        GitError::Bare { path } => bare_repository(path),
        GitError::Failed { command, stderr } => format!("{command} failed: {stderr}"),
    }
}

/// Why a path was not opened.
pub fn open_error(error: &OpenError) -> String {
    match error {
        OpenError::PathNotFound { path } => path_not_found(path),
        OpenError::NotARepository { path } => not_a_repository(path),
        OpenError::BareRepository { path } => bare_repository(path),
        OpenError::Git(error) => git_error(error),
    }
}

/// Reading a file that is gone.
pub fn file_not_found(path: &Path) -> String {
    format!("{} no longer exists.", path.display())
}

/// Why a file is not shown.
pub fn read_error(error: &ReadError) -> String {
    match error {
        ReadError::NotFound { path } => file_not_found(path),
        ReadError::IsFolder { path } => format!("{} is a folder.", path.display()),
        ReadError::NotARegularFile { path } => {
            format!("{} is not a regular file.", path.display())
        }
        ReadError::OutsideWorkspace { path } => format!(
            "{} points outside the workspace and is not read.",
            path.display()
        ),
        ReadError::Unreadable { path, source } => {
            format!("{} could not be read: {source}", path.display())
        }
    }
}

/// A repos folder that cannot be read.
pub fn folder_unreadable(folder: &Path, reason: &str) -> String {
    format!("{} could not be read: {reason}", folder.display())
}

/// Why a repos folder has no listing.
pub fn repos_error(error: &ReposError) -> String {
    match error {
        ReposError::Folder { path, source } => folder_unreadable(path, &source.to_string()),
        ReposError::Git(error) => git_error(error),
    }
}

/// A repository of a repos folder that git could not answer for.
pub fn broken_repo(repo: &BrokenRepo) -> String {
    format!(
        "{} could not be read: {}",
        repo.name,
        git_error(&repo.error)
    )
}

/// The workspaces sidebar.
pub const SIDEBAR: &str = "Workspaces";
/// The workspace header.
pub const HEADER: &str = "Workspace";
/// The tree pane.
pub const TREE: &str = "Files";
/// The file view.
pub const FILE_VIEW: &str = "File";
/// The handle that resizes the tree pane.
pub const RESIZE_TREE: &str = "Resize the file tree";
