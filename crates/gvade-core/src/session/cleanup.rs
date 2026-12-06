//! What an ended session leaves behind, and removing it (Q-179, Q-186, Q-191, Q-192).
//!
//! [`status`] only reads. [`remove`] and [`remove_forced`] take the worktree and the branch, and answer a
//! refusal as data so the caller can ask the person for the forced one. Worktrees under `.claude/worktrees` that no
//! record names are listed by [`list_unrecorded`] and removed only by an explicit [`remove_unrecorded`].

use std::fs;
use std::path::{Path, PathBuf};

use crate::git::{GitCli, GitError, line, path_from};

use super::lock::{UnlockOutcome, unlock_worktree};
use super::{SessionRecord, worktrees_dir};

/// Where a forced removal keeps the branch tip, as `refs/gvade/removed/<name>`.
const REMOVED: &str = "refs/gvade/removed/";

/// Whether the branch is in its base.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Merged {
    /// The branch tip is an ancestor of the base branch's tip (of the workspace's `HEAD` with no base branch).
    Yes,
    /// It is not.
    No,
    /// The branch is gone.
    BranchMissing,
    /// The base branch is gone.
    BaseMissing,
}

/// Changes in the worktree that no commit has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Uncommitted {
    /// Nothing.
    Clean,
    /// This many files changed or untracked.
    Dirty(usize),
    /// The worktree folder is not on the disk.
    WorktreeMissing,
    /// The folder is there but git cannot read it.
    Unreadable,
}

/// Commits that are not on the branch's upstream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unpushed {
    /// The upstream has everything.
    Synced,
    /// This many commits are not on the upstream.
    Commits(usize),
    /// The branch has no upstream (or it is gone): nothing says where it was pushed.
    NoUpstream,
    /// The branch is gone.
    BranchMissing,
}

/// The three questions asked of an ended session before it is removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CleanupStatus {
    /// In its base or not.
    pub merged: Merged,
    /// Changes not committed.
    pub uncommitted: Uncommitted,
    /// Commits not pushed.
    pub unpushed: Unpushed,
}

/// Why a plain removal did not happen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// The branch is not in its base.
    NotMerged,
    /// The base branch is gone, so nothing says whether the branch is in it.
    BaseMissing,
    /// Files changed or untracked in the worktree.
    Uncommitted {
        /// How many.
        files: usize,
    },
    /// The worktree is there but git cannot read it.
    Unreadable,
    /// Commits not on the upstream.
    Unpushed {
        /// How many.
        commits: usize,
    },
    /// The worktree is locked, not by this session: never undone here.
    Locked {
        /// The reason the lock carries, when it has one.
        reason: Option<String>,
    },
    /// The worktree is not under `.claude/worktrees`.
    OutsideWorktrees,
}

/// What a removal did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemoveOutcome {
    /// The worktree and the branch are gone.
    Removed,
    /// Nothing was removed, for these reasons.
    Refused(Vec<Refusal>),
}

fn same_path(left: &Path, right: &Path) -> bool {
    canon(left) == canon(right)
}

/// A path canonicalised as far as it exists (a missing leaf keeps its name under its canonical parent).
fn canon(path: &Path) -> PathBuf {
    if let Ok(real) = path.canonicalize() {
        return real;
    }
    match (path.parent(), path.file_name()) {
        (Some(parent), Some(name)) if !parent.as_os_str().is_empty() => canon(parent).join(name),
        _ => path.to_path_buf(),
    }
}

fn branch_tip(git: &GitCli, root: &Path, branch: &str) -> Result<Option<String>, GitError> {
    let spec = format!("refs/heads/{branch}^{{commit}}");
    let out = git.run(root, &["rev-parse", "--verify", "--quiet", &spec])?;
    Ok(out
        .status
        .success()
        .then(|| String::from_utf8_lossy(line(&out.stdout)).trim().to_owned()))
}

fn merged_of(git: &GitCli, record: &SessionRecord) -> Result<Merged, GitError> {
    let root = &record.workspace_root;
    let Some(tip) = branch_tip(git, root, &record.branch)? else {
        return Ok(Merged::BranchMissing);
    };
    let base = match &record.base_branch {
        Some(branch) => {
            if branch_tip(git, root, branch)?.is_none() {
                return Ok(Merged::BaseMissing);
            }
            format!("refs/heads/{branch}")
        }
        None => "HEAD".to_owned(),
    };
    let args = ["merge-base", "--is-ancestor", &tip, &base];
    let out = git.run(root, &args)?;
    match out.status.code() {
        Some(0) => Ok(Merged::Yes),
        Some(1) => Ok(Merged::No),
        _ => Err(GitCli::rejected(root, &args, &out)),
    }
}

fn uncommitted_of(git: &GitCli, worktree: &Path) -> Result<Uncommitted, GitError> {
    if !worktree.is_dir() {
        return Ok(Uncommitted::WorktreeMissing);
    }
    let out = git.run(worktree, &["status", "--porcelain"])?;
    if !out.status.success() {
        return Ok(Uncommitted::Unreadable);
    }
    let files = out
        .stdout
        .split(|byte| *byte == b'\n')
        .filter(|row| !row.is_empty())
        .count();
    Ok(if files == 0 {
        Uncommitted::Clean
    } else {
        Uncommitted::Dirty(files)
    })
}

fn unpushed_of(git: &GitCli, record: &SessionRecord) -> Result<Unpushed, GitError> {
    let root = &record.workspace_root;
    if branch_tip(git, root, &record.branch)?.is_none() {
        return Ok(Unpushed::BranchMissing);
    }
    let upstream = format!("{}@{{upstream}}", record.branch);
    let out = git.run(root, &["rev-parse", "--verify", "--quiet", &upstream])?;
    if !out.status.success() {
        return Ok(Unpushed::NoUpstream);
    }
    let range = format!("{upstream}..refs/heads/{}", record.branch);
    let count = git.read(root, &["rev-list", "--count", &range])?;
    let count: usize = String::from_utf8_lossy(line(&count))
        .trim()
        .parse()
        .unwrap_or(0);
    Ok(if count == 0 {
        Unpushed::Synced
    } else {
        Unpushed::Commits(count)
    })
}

/// What the session leaves behind. A missing worktree or branch is a state; only a git that cannot run is an error.
pub fn status(git: &GitCli, record: &SessionRecord) -> Result<CleanupStatus, GitError> {
    Ok(CleanupStatus {
        merged: merged_of(git, record)?,
        uncommitted: uncommitted_of(git, &record.worktree)?,
        unpushed: unpushed_of(git, record)?,
    })
}

fn refusals(found: &CleanupStatus) -> Vec<Refusal> {
    let mut reasons = Vec::new();
    match found.merged {
        Merged::No => reasons.push(Refusal::NotMerged),
        Merged::BaseMissing => reasons.push(Refusal::BaseMissing),
        Merged::Yes | Merged::BranchMissing => {}
    }
    match found.uncommitted {
        Uncommitted::Dirty(files) => reasons.push(Refusal::Uncommitted { files }),
        Uncommitted::Unreadable => reasons.push(Refusal::Unreadable),
        Uncommitted::Clean | Uncommitted::WorktreeMissing => {}
    }
    // No upstream is not a reason of its own: a branch that is in its base loses nothing.
    if let Unpushed::Commits(commits) = found.unpushed {
        reasons.push(Refusal::Unpushed { commits });
    }
    reasons
}

fn take_away(
    git: &GitCli,
    record: &SessionRecord,
    pid: u32,
    forced: bool,
) -> Result<RemoveOutcome, GitError> {
    let root = &record.workspace_root;
    if !forced {
        let reasons = refusals(&status(git, record)?);
        if !reasons.is_empty() {
            return Ok(RemoveOutcome::Refused(reasons));
        }
    }
    let tip = branch_tip(git, root, &record.branch)?;
    if forced && let Some(tip) = &tip {
        // Before anything goes: when the tip cannot be kept, nothing is removed.
        keep_tip(git, root, &record.name, tip)?;
    }
    // Only a lock that names this process and this session is undone.
    match unlock_worktree(git, root, &record.worktree, pid, &record.id)? {
        UnlockOutcome::Unlocked | UnlockOutcome::NotLocked => {}
        UnlockOutcome::HeldByOther { reason } => {
            return Ok(RemoveOutcome::Refused(vec![Refusal::Locked { reason }]));
        }
    }
    drop_worktree(git, root, &record.worktree, forced)?;
    if tip.is_some() {
        git.read(
            root,
            &["branch", if forced { "-D" } else { "-d" }, &record.branch],
        )?;
    }
    Ok(RemoveOutcome::Removed)
}

fn keep_tip(git: &GitCli, root: &Path, name: &str, tip: &str) -> Result<(), GitError> {
    let reference = format!("{REMOVED}{name}");
    git.read(root, &["update-ref", &reference, tip])?;
    Ok(())
}

fn drop_worktree(git: &GitCli, root: &Path, worktree: &Path, forced: bool) -> Result<(), GitError> {
    if worktree.is_dir() {
        let path = worktree.to_string_lossy().into_owned();
        let mut args = vec!["worktree", "remove"];
        if forced {
            args.push("--force");
        }
        args.push(&path);
        git.read(root, &args)?;
    } else {
        // Only git's record of it is left.
        git.read(root, &["worktree", "prune"])?;
    }
    Ok(())
}

/// `git worktree remove` then `git branch -d` for an ended session. A session that is not merged, has uncommitted
/// changes or commits not pushed is refused, with the reasons. `pid` is this process's: only a lock that names it
/// and this session is undone.
pub fn remove(git: &GitCli, record: &SessionRecord, pid: u32) -> Result<RemoveOutcome, GitError> {
    take_away(git, record, pid, false)
}

/// The forced removal: the branch tip is kept under `refs/gvade/removed/<name>` first (when that fails nothing is
/// removed), then `git worktree remove --force` and `git branch -D`. Another's lock still refuses.
pub fn remove_forced(
    git: &GitCli,
    record: &SessionRecord,
    pid: u32,
) -> Result<RemoveOutcome, GitError> {
    take_away(git, record, pid, true)
}

/// Whose a worktree nobody recorded is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnrecordedKind {
    /// It has a branch: another tool's (Claude Code, a workflow subagent).
    Foreign,
    /// It has no branch, or its gitdir or folder is gone.
    Orphan,
}

/// A worktree under `.claude/worktrees` that no session record names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unrecorded {
    /// Its folder.
    pub path: PathBuf,
    /// The folder's name.
    pub name: String,
    /// Its branch, when it has one.
    pub branch: Option<String>,
    /// Foreign or orphan.
    pub kind: UnrecordedKind,
    /// Whether git lists it (a folder whose gitdir is gone is not listed).
    pub listed: bool,
    /// Whether git calls it prunable (its folder or gitdir is gone).
    pub prunable: bool,
    /// `Some(reason)` when it is locked; the reason itself is `None` for a lock without one.
    pub locked: Option<Option<String>>,
}

#[derive(Default)]
struct Entry {
    path: PathBuf,
    branch: Option<String>,
    prunable: bool,
    locked: Option<Option<String>>,
}

fn listing(git: &GitCli, root: &Path) -> Result<Vec<Entry>, GitError> {
    let out = git.read(root, &["worktree", "list", "--porcelain", "-z"])?;
    let mut entries: Vec<Entry> = Vec::new();
    for field in out.split(|byte| *byte == 0) {
        if let Some(path) = field.strip_prefix(b"worktree ") {
            entries.push(Entry {
                path: path_from(path),
                ..Entry::default()
            });
            continue;
        }
        let Some(entry) = entries.last_mut() else {
            continue;
        };
        if let Some(branch) = field.strip_prefix(b"branch ") {
            let branch = String::from_utf8_lossy(branch).into_owned();
            entry.branch = Some(
                branch
                    .strip_prefix("refs/heads/")
                    .unwrap_or(&branch)
                    .to_owned(),
            );
        } else if field == b"prunable" || field.starts_with(b"prunable ") {
            entry.prunable = true;
        } else if field == b"locked" {
            entry.locked = Some(None);
        } else if let Some(reason) = field.strip_prefix(b"locked ") {
            entry.locked = Some(Some(String::from_utf8_lossy(reason).into_owned()));
        }
    }
    Ok(entries)
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// The worktrees under `<root>/.claude/worktrees` that no record names. Only reads.
pub fn list_unrecorded(
    git: &GitCli,
    root: &Path,
    records: &[SessionRecord],
) -> Result<Vec<Unrecorded>, GitError> {
    let dir = canon(&worktrees_dir(root));
    let recorded = |path: &Path| records.iter().any(|one| same_path(&one.worktree, path));
    let mut found = Vec::new();
    let mut seen = Vec::new();
    for entry in listing(git, root)? {
        let path = canon(&entry.path);
        if !path.starts_with(&dir) || path == dir {
            continue;
        }
        seen.push(path.clone());
        if recorded(&path) {
            continue;
        }
        let kind = if entry.branch.is_some() && !entry.prunable {
            UnrecordedKind::Foreign
        } else {
            UnrecordedKind::Orphan
        };
        found.push(Unrecorded {
            name: name_of(&entry.path),
            path: entry.path,
            branch: entry.branch,
            kind,
            listed: true,
            prunable: entry.prunable,
            locked: entry.locked,
        });
    }
    // A folder whose gitdir was deleted is not in git's list any more.
    if let Ok(read) = fs::read_dir(&dir) {
        for item in read.flatten() {
            let path = canon(&item.path());
            if !path.is_dir() || seen.contains(&path) || recorded(&path) {
                continue;
            }
            found.push(Unrecorded {
                name: name_of(&path),
                path: item.path(),
                branch: None,
                kind: UnrecordedKind::Orphan,
                listed: false,
                prunable: false,
                locked: None,
            });
        }
    }
    Ok(found)
}

/// Removes one worktree [`list_unrecorded`] gave, because the person asked. Plain refuses uncommitted changes (and
/// a folder git does not know, which only the forced one deletes); forced first keeps a branch's tip under
/// `refs/gvade/removed/<branch>`. A locked one is never removed here.
pub fn remove_unrecorded(
    git: &GitCli,
    root: &Path,
    item: &Unrecorded,
    forced: bool,
) -> Result<RemoveOutcome, GitError> {
    let dir = canon(&worktrees_dir(root));
    let path = canon(&item.path);
    if !path.starts_with(&dir) || path == dir {
        return Ok(RemoveOutcome::Refused(vec![Refusal::OutsideWorktrees]));
    }
    if let Some(reason) = &item.locked {
        return Ok(RemoveOutcome::Refused(vec![Refusal::Locked {
            reason: reason.clone(),
        }]));
    }
    if !item.listed {
        if !forced {
            return Ok(RemoveOutcome::Refused(vec![Refusal::Unreadable]));
        }
        fs::remove_dir_all(&item.path).map_err(|source| GitError::Spawn {
            program: item.path.clone(),
            source,
        })?;
        return Ok(RemoveOutcome::Removed);
    }
    if !forced
        && !item.prunable
        && let Uncommitted::Dirty(files) = uncommitted_of(git, &item.path)?
    {
        return Ok(RemoveOutcome::Refused(vec![Refusal::Uncommitted { files }]));
    }
    let tip = match &item.branch {
        Some(branch) => branch_tip(git, root, branch)?,
        None => None,
    };
    if forced && let (Some(branch), Some(tip)) = (&item.branch, &tip) {
        keep_tip(git, root, branch, tip)?;
    }
    if item.prunable {
        git.read(root, &["worktree", "prune"])?;
    } else {
        drop_worktree(git, root, &item.path, forced)?;
    }
    if let (Some(branch), Some(_)) = (&item.branch, &tip) {
        git.read(root, &["branch", if forced { "-D" } else { "-d" }, branch])?;
    }
    Ok(RemoveOutcome::Removed)
}
