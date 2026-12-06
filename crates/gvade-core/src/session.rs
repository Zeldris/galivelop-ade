//! Creating an agent session: its name and branch, its worktree under `<repo>/.claude/worktrees`, and its
//! preparation (T7, Q-176, Q-181 to Q-185). Everything here returns data, notices included; showing it is the UI's.

use std::collections::HashSet;
use std::error::Error;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::git::{Git, GitCli, GitError, Head, line, path_from};
use crate::workflow;

/// What an ended session leaves behind, and removing it.
pub mod cleanup;
pub mod closing;
/// The lock of a running session's worktree and the stale locks.
pub mod lock;
mod record;
pub mod states;
pub mod transcript;

pub use closing::{CloseReport, LiveSession, OpenSessions};
pub use record::{SessionRecord, SessionState};
pub use states::StateTracker;
pub use transcript::Transcript;

/// Where the worktrees of sessions go, relative to the workspace root.
const WORKTREES: [&str; 2] = [".claude", "worktrees"];
/// The branch prefix outside a workflow repo, and the fallback inside one.
const DEFAULT_PREFIX: &str = "agent/";
/// The file naming the ignored files a new worktree gets a copy of.
const INCLUDE_FILE: &str = ".worktreeinclude";
/// What the exclude file gets: the worktrees folder, from the repo root.
const EXCLUDE_LINE: &str = "/.claude/worktrees/";

/// Why a session name is refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NameRefusal {
    /// Nothing, or only spaces.
    Empty,
    /// The name is the folder of the worktree, and this cannot be one.
    NotAFolderName { reason: String },
    /// `git check-ref-format` rejects the branch the name gives.
    InvalidBranch { branch: String, reason: String },
    /// The branch exists already.
    BranchTaken { branch: String },
    /// The folder exists already.
    FolderTaken { path: PathBuf },
}

impl fmt::Display for NameRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => write!(f, "the name is empty"),
            Self::NotAFolderName { reason } => {
                write!(f, "the name cannot be a folder name: {reason}")
            }
            Self::InvalidBranch { branch, reason } => {
                write!(f, "`{branch}` is not a valid branch name: {reason}")
            }
            Self::BranchTaken { branch } => write!(f, "the branch `{branch}` already exists"),
            Self::FolderTaken { path } => {
                write!(f, "the folder `{}` already exists", path.display())
            }
        }
    }
}

/// Something the person should know about a session that was created.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionNotice {
    /// The workspace has uncommitted changes (tracked or untracked); the session is cut from `HEAD` and has none.
    UncommittedChangesNotCarried,
    /// `core.hooksPath` is absolute: every worktree runs the main checkout's hooks.
    AbsoluteHooksPath { value: String },
    /// `.claude/worktrees/` could not be added to the exclude file, so git may show the worktrees as untracked.
    ExcludeNotWritten { reason: String },
    /// One file the `.worktreeinclude` matches was not copied.
    CopyFailed { path: PathBuf, reason: String },
}

impl fmt::Display for SessionNotice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UncommittedChangesNotCarried => write!(
                f,
                "the workspace has uncommitted changes; the session starts from the last commit and does not see them"
            ),
            Self::AbsoluteHooksPath { value } => write!(
                f,
                "core.hooksPath is the absolute path `{value}`: the session runs the hooks of the main checkout"
            ),
            Self::ExcludeNotWritten { reason } => write!(
                f,
                "could not add .claude/worktrees/ to .git/info/exclude: {reason}"
            ),
            Self::CopyFailed { path, reason } => {
                write!(f, "could not copy `{}`: {reason}", path.display())
            }
        }
    }
}

/// Why a session was not created.
#[derive(Debug)]
pub enum SessionError {
    /// The name was refused.
    Refused(NameRefusal),
    /// The workspace has no commit to cut the session from.
    NoCommits,
    /// Git failed.
    Git(GitError),
    /// A folder could not be made.
    Io(io::Error),
}

impl fmt::Display for SessionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Refused(refusal) => refusal.fmt(f),
            Self::NoCommits => write!(f, "the workspace has no commit yet to start a session from"),
            Self::Git(error) => error.fmt(f),
            Self::Io(error) => write!(f, "could not prepare the worktree folder: {error}"),
        }
    }
}

impl Error for SessionError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Git(error) => Some(error),
            Self::Io(error) => Some(error),
            Self::Refused(_) | Self::NoCommits => None,
        }
    }
}

impl From<GitError> for SessionError {
    fn from(error: GitError) -> Self {
        Self::Git(error)
    }
}

/// A worktree and branch that were just created.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreatedSession {
    /// The name, which is also the worktree's folder.
    pub name: String,
    /// The branch cut for the session.
    pub branch: String,
    /// The worktree: `<workspace root>/.claude/worktrees/<name>`.
    pub worktree: PathBuf,
    /// The commit `HEAD` pointed at, in full: the session's base.
    pub base_commit: String,
    /// The branch `HEAD` was on; `None` when it was detached.
    pub base_branch: Option<String>,
    /// The ignored files copied from the workspace, relative to its root.
    pub copied: Vec<PathBuf>,
    /// What the person should be told.
    pub notices: Vec<SessionNotice>,
}

/// The folder holding the worktrees of the workspace at `root`.
pub fn worktrees_dir(root: &Path) -> PathBuf {
    WORKTREES
        .iter()
        .fold(root.to_path_buf(), |dir, part| dir.join(part))
}

/// Whether `root` has the workflow's settings file, which makes it a workflow repo.
fn is_workflow_repo(root: &Path) -> bool {
    root.join(".claude").join("gw.json").is_file()
}

/// The branch prefix of sessions in the workspace at `root`: `branchPrefixes.agent` of a workflow repo (the first
/// pattern of the form `<prefix>/*`, else the first pattern without its star), else `agent/`.
pub fn branch_prefix(root: &Path) -> String {
    let patterns: Vec<String> = fs::read_to_string(root.join(".claude").join("gw.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .and_then(|value| {
            let list = value
                .get("branchPrefixes")?
                .get("agent")?
                .as_array()?
                .clone();
            Some(
                list.iter()
                    .filter_map(|item| item.as_str().map(str::to_owned))
                    .collect(),
            )
        })
        .unwrap_or_default();
    let stripped = |pattern: &String| pattern.strip_suffix('*').map(str::to_owned);
    patterns
        .iter()
        .filter(|pattern| pattern.ends_with("/*"))
        .find_map(stripped)
        .or_else(|| patterns.first().and_then(stripped))
        .filter(|prefix| !prefix.is_empty() && !prefix.contains('*'))
        .unwrap_or_else(|| DEFAULT_PREFIX.to_owned())
}

/// The branch a session called `name` gets in the workspace at `root`.
pub fn branch_for(root: &Path, name: &str) -> String {
    format!("{}{name}", branch_prefix(root))
}

/// The first task id of the log's task row, such as `T7`: a capital letter and digits, as a whole word.
fn task_id(text: &str) -> Option<String> {
    text.split(|c: char| !c.is_ascii_alphanumeric())
        .find_map(|word| {
            let mut chars = word.chars();
            let first = chars.next()?;
            let rest = chars.as_str();
            (first.is_ascii_uppercase()
                && !rest.is_empty()
                && rest.chars().all(|c| c.is_ascii_digit()))
            .then(|| word.to_owned())
        })
}

/// The task id a branch name starts with: a letter, digits and a dash (`t7-sessions` gives `T7`).
fn branch_task_id(branch: &str) -> Option<String> {
    let (id, _) = branch.split_once('-')?;
    let mut chars = id.chars();
    let first = chars.next()?;
    let rest = chars.as_str();
    (first.is_ascii_alphabetic() && !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()))
        .then(|| id.to_ascii_uppercase())
}

/// The name the new-session dialog starts with: `<log task id>-` in a workflow repo whose log names a task, else the
/// lowest unused `s<n>`.
pub fn suggested_name(git: &GitCli, root: &Path) -> String {
    if is_workflow_repo(root) {
        let card = workflow::read_card(root, None);
        if let Some(text) = card.task.as_deref() {
            // The workspace's branch (`t7-sessions`) picks among the log's ids only when the log names it.
            let from_branch = match git.head(root) {
                Ok(Head::Branch(branch)) => branch_task_id(&branch),
                _ => None,
            };
            if let Some(id) = from_branch.filter(|id| has_word(text, id)) {
                return format!("{id}-");
            }
            if let Some(id) = task_id(text) {
                return format!("{id}-");
            }
        }
    }
    (1u32..)
        .map(|n| format!("s{n}"))
        .find(|name| check_name(git, root, name).is_ok())
        .expect("a free name among four billion")
}

/// Whether `word` is one of the words of `text`, a word being a run of letters and digits.
fn has_word(text: &str, word: &str) -> bool {
    text.split(|c: char| !c.is_ascii_alphanumeric())
        .any(|found| found == word)
}

/// Checks `name` for a session in the workspace at `root`; gives its branch, or why it is refused. Git failing to
/// answer is an error of its own, never a refusal.
pub fn check_name(git: &GitCli, root: &Path, name: &str) -> Result<String, SessionError> {
    let refused = |refusal| Err(SessionError::Refused(refusal));
    if name.trim().is_empty() {
        return refused(NameRefusal::Empty);
    }
    if let Some(reason) = folder_name_problem(name) {
        return refused(NameRefusal::NotAFolderName { reason });
    }
    let branch = branch_for(root, name);
    let checked = git.run(root, &["check-ref-format", "--branch", &branch])?;
    // Git answers an invalid name with a fatal error that says so; anything else is git failing.
    let invalid = String::from_utf8_lossy(&checked.stderr).contains("not a valid branch name");
    match checked.status.code() {
        Some(0) => {}
        Some(_) if invalid => {
            let reason = branch_problem(&branch);
            return refused(NameRefusal::InvalidBranch { branch, reason });
        }
        _ => {
            return Err(GitError::Failed {
                command: "git check-ref-format --branch".to_owned(),
                stderr: String::from_utf8_lossy(&checked.stderr).trim().to_owned(),
            }
            .into());
        }
    }
    let shown = git.run(
        root,
        &[
            "show-ref",
            "--verify",
            "--quiet",
            &format!("refs/heads/{branch}"),
        ],
    )?;
    match shown.status.code() {
        Some(0) => return refused(NameRefusal::BranchTaken { branch }),
        Some(1) => {}
        _ => {
            return Err(GitError::Failed {
                command: "git show-ref --verify".to_owned(),
                stderr: String::from_utf8_lossy(&shown.stderr).trim().to_owned(),
            }
            .into());
        }
    }
    let path = worktrees_dir(root).join(name);
    if path.symlink_metadata().is_ok() {
        return refused(NameRefusal::FolderTaken { path });
    }
    Ok(branch)
}

/// The names Windows keeps for devices, with or without an extension.
const WINDOWS_RESERVED: [&str; 4] = ["CON", "PRN", "AUX", "NUL"];

fn is_windows_reserved(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name).to_ascii_uppercase();
    let numbered = |prefix: &str| {
        stem.strip_prefix(prefix)
            .is_some_and(|n| matches!(n.as_bytes(), [b'1'..=b'9']))
    };
    WINDOWS_RESERVED.contains(&stem.as_str()) || numbered("COM") || numbered("LPT")
}

/// Why `name` cannot be one folder, or `None`.
fn folder_name_problem(name: &str) -> Option<String> {
    if name == "." || name == ".." {
        return Some("it is a reserved folder name".to_owned());
    }
    if let Some(bad) = name.chars().find(|c| {
        matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control()
    }) {
        return Some(format!("it has `{}`", bad.escape_default()));
    }
    if is_windows_reserved(name) {
        return Some("Windows reserves it for a device".to_owned());
    }
    if name.ends_with(['.', ' ']) {
        return Some("it ends with a dot or a space".to_owned());
    }
    None
}

/// A short reason why `branch` is not a valid branch name, from the rules of `git check-ref-format`.
fn branch_problem(branch: &str) -> String {
    let reason = if branch.contains(' ') {
        "it has a space"
    } else if branch.contains("..") {
        "it has `..`"
    } else if branch.ends_with(".lock") {
        "it ends with `.lock`"
    } else if branch.contains("@{") {
        "it has `@{`"
    } else if branch.chars().any(|c| matches!(c, '~' | '^' | '[')) {
        "it has `~`, `^` or `[`"
    } else if branch.split('/').any(|part| part.starts_with('.')) {
        "a part of it starts with a dot"
    } else {
        "git rejects it (see `git check-ref-format`)"
    };
    reason.to_owned()
}

/// Creates the session `name` in the workspace at `root`: its branch and its worktree, cut from `HEAD`, prepared as
/// Q-185 says. Nothing is created when it fails.
pub fn create_session(
    git: &GitCli,
    root: &Path,
    name: &str,
) -> Result<CreatedSession, SessionError> {
    let branch = check_name(git, root, name)?;
    let head = git.run(root, &["rev-parse", "--verify", "--quiet", "HEAD^{commit}"])?;
    if !head.status.success() {
        return Err(SessionError::NoCommits);
    }
    let base_commit = String::from_utf8_lossy(line(&head.stdout)).into_owned();
    let base_branch = match git.head(root)? {
        Head::Branch(branch) => Some(branch),
        Head::Detached(_) => None,
    };
    let mut notices = Vec::new();

    // Before the worktree exists, so that it is not counted among the changes.
    if has_changes(git, root)? {
        notices.push(SessionNotice::UncommittedChangesNotCarried);
    }

    let folder = worktrees_dir(root);
    let folder_existed = folder.exists();
    fs::create_dir_all(&folder).map_err(SessionError::Io)?;
    let worktree = folder.join(name);
    let path_text = worktree.to_string_lossy().into_owned();
    if let Err(error) = git.read(
        root,
        &["worktree", "add", "-b", &branch, &path_text, "HEAD"],
    ) {
        // A hook or a filter can fail after git made the branch and the folder: take back what this call made.
        undo(git, root, &worktree, &branch);
        if !folder_existed {
            let _ = fs::remove_dir(&folder);
        }
        return Err(error.into());
    }

    // Only once the worktree exists, so a refusal leaves no trace.
    if let Err(reason) = ensure_excluded(git, root) {
        notices.push(SessionNotice::ExcludeNotWritten { reason });
    }

    let copied = copy_included(git, root, &worktree, &mut notices);
    if let Some(value) = absolute_hooks_path(git, root) {
        notices.push(SessionNotice::AbsoluteHooksPath { value });
    }
    Ok(CreatedSession {
        name: name.to_owned(),
        branch,
        worktree,
        base_commit,
        base_branch,
        copied,
        notices,
    })
}

/// Whether the workspace has uncommitted changes, tracked or untracked.
fn has_changes(git: &GitCli, root: &Path) -> Result<bool, GitError> {
    let status = git.read(root, &["status", "--porcelain", "--untracked-files=normal"])?;
    Ok(status
        .split(|byte| *byte == b'\n')
        .any(|row| !row.is_empty()))
}

/// What the new-session dialog shows before the session exists: the base and the notices creation will give that
/// can be known now. Whatever git cannot answer is left out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preview {
    /// The branch `HEAD` is on; `None` when detached.
    pub branch: Option<String>,
    /// The short hash of `HEAD`; `None` when there is no commit yet.
    pub hash: Option<String>,
    pub notices: Vec<SessionNotice>,
}

/// The base and notices a session created now would have, read the way [`create_session`] reads them.
pub fn preview(git: &GitCli, root: &Path) -> Preview {
    let branch = match git.head(root) {
        Ok(Head::Branch(branch)) => Some(branch),
        _ => None,
    };
    let hash = git
        .run(
            root,
            &[
                "rev-parse",
                "--short=7",
                "--verify",
                "--quiet",
                "HEAD^{commit}",
            ],
        )
        .ok()
        .filter(|output| output.status.success())
        .map(|output| String::from_utf8_lossy(line(&output.stdout)).into_owned());
    let mut notices = Vec::new();
    if has_changes(git, root).unwrap_or(false) {
        notices.push(SessionNotice::UncommittedChangesNotCarried);
    }
    if let Some(value) = absolute_hooks_path(git, root) {
        notices.push(SessionNotice::AbsoluteHooksPath { value });
    }
    Preview {
        branch,
        hash,
        notices,
    }
}

/// Removes the worktree and the branch a failed `worktree add` may have left; both are new, as the name was free.
fn undo(git: &GitCli, root: &Path, worktree: &Path, branch: &str) {
    let path_text = worktree.to_string_lossy().into_owned();
    let _ = git.run(root, &["worktree", "remove", "--force", &path_text]);
    if worktree.exists() {
        let _ = fs::remove_dir_all(worktree);
    }
    let _ = git.run(root, &["worktree", "prune"]);
    let _ = git.run(root, &["branch", "-D", branch]);
}

/// Appends `.claude/worktrees/` to the exclude file of the common git dir when git does not ignore it already.
fn ensure_excluded(git: &GitCli, root: &Path) -> Result<(), String> {
    let ignored = git
        .run(root, &["check-ignore", "--quiet", ".claude/worktrees/"])
        .map_err(|error| error.to_string())?;
    match ignored.status.code() {
        Some(0) => return Ok(()),
        Some(1) => {}
        _ => return Err(String::from_utf8_lossy(&ignored.stderr).trim().to_owned()),
    }
    // `info/` lives in the common dir, shared by every worktree.
    let file = git
        .git_path(root, "info/exclude")
        .map_err(|error| error.to_string())?;
    let mut text = fs::read_to_string(&file).unwrap_or_default();
    if text.lines().any(|row| row.trim() == EXCLUDE_LINE) {
        return Err(
            "the exclude file has the line, but another rule re-includes the folder".to_owned(),
        );
    }
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(EXCLUDE_LINE);
    text.push('\n');
    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    fs::write(&file, text).map_err(|error| error.to_string())?;
    let again = git
        .run(root, &["check-ignore", "--quiet", ".claude/worktrees/"])
        .map_err(|error| error.to_string())?;
    if again.status.code() == Some(1) {
        return Err("another rule (a `!` line of a .gitignore) re-includes the folder".to_owned());
    }
    Ok(())
}

/// The value of `core.hooksPath` when it is absolute (or starts with `~`, which git expands to a home folder). Git
/// for Windows also takes a path rooted at `/` or `\` without a drive as absolute.
fn absolute_hooks_path(git: &GitCli, root: &Path) -> Option<String> {
    let output = git.run(root, &["config", "--get", "core.hooksPath"]).ok()?;
    if !output.status.success() {
        return None;
    }
    let value = String::from_utf8_lossy(line(&output.stdout)).into_owned();
    (Path::new(&value).is_absolute() || value.starts_with(['~', '/', '\\'])).then_some(value)
}

/// The untracked, ignored files git lists for `args`, relative to `root`, as raw paths.
fn listed(git: &GitCli, root: &Path, args: &[&str]) -> Result<Vec<Vec<u8>>, GitError> {
    let mut all = vec!["ls-files", "-z", "--others", "--ignored"];
    all.extend_from_slice(args);
    let output = git.read(root, &all)?;
    Ok(output
        .split(|byte| *byte == 0)
        .filter(|item| !item.is_empty())
        .map(<[u8]>::to_vec)
        .collect())
}

/// Copies the files that are ignored by git, untracked, and matched by the workspace's `.worktreeinclude`, which
/// has `.gitignore` syntax: git itself reads both lists, so negations and folders mean what they mean there.
fn copy_included(
    git: &GitCli,
    root: &Path,
    worktree: &Path,
    notices: &mut Vec<SessionNotice>,
) -> Vec<PathBuf> {
    let include = root.join(INCLUDE_FILE);
    if !include.is_file() {
        return Vec::new();
    }
    let include_text = include.to_string_lossy().into_owned();
    let both = listed(git, root, &["--exclude-standard"]).and_then(|ignored| {
        let wanted = listed(git, root, &["--exclude-from", &include_text])?;
        Ok((ignored, wanted))
    });
    let (ignored, wanted) = match both {
        Ok(lists) => lists,
        Err(error) => {
            notices.push(SessionNotice::CopyFailed {
                path: PathBuf::from(INCLUDE_FILE),
                reason: error.to_string(),
            });
            return Vec::new();
        }
    };
    let ignored: HashSet<Vec<u8>> = ignored.into_iter().collect();
    let worktrees: PathBuf = WORKTREES.iter().collect();
    let mut copied = Vec::new();
    for file in wanted.into_iter().filter(|file| ignored.contains(file)) {
        let relative = path_from(&file);
        // Other worktrees and git's own folder are not the workspace's files.
        if relative.starts_with(&worktrees) || relative.starts_with(".git") {
            continue;
        }
        match copy_one(root, worktree, &relative) {
            Ok(()) => copied.push(relative),
            Err(error) => notices.push(SessionNotice::CopyFailed {
                path: relative,
                reason: error.to_string(),
            }),
        }
    }
    copied
}

fn copy_one(root: &Path, worktree: &Path, relative: &Path) -> io::Result<()> {
    let from = root.join(relative);
    let to = worktree.join(relative);
    if from.symlink_metadata()?.is_symlink() {
        return Err(io::Error::other("it is a symbolic link"));
    }
    if to.symlink_metadata().is_ok() {
        return Err(io::Error::other("the worktree has it already"));
    }
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::copy(from, to).map(|_| ())
}
