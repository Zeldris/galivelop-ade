//! What an ended session leaves behind, and removing it (Q-179, Q-186, Q-191, Q-192).
//!
//! [`status`] only reads. [`remove`] and [`remove_forced`] take the worktree and the branch, and answer a
//! refusal as data so the caller can ask the person for the forced one. Worktrees under `.claude/worktrees` that no
//! record names are listed by [`list_unrecorded`] and removed only by an explicit [`remove_unrecorded`].
//!
//! A forced removal keeps what it would lose under `refs/gvade/removed/`, never over an existing ref: `<name>` is
//! the branch tip, `<name>-head` a worktree `HEAD` that is not the tip, `<name>-wip` a commit of the uncommitted
//! changes (tracked and untracked, on top of `HEAD`). When `<name>` or one of its companions is taken, the three
//! names get a `-2`, `-3`… suffix together (`<name>-2`, `<name>-2-wip`).
//!
//! [`forget`] drops only git's entry of a session whose worktree folder is gone; the branch stays.

use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::git::{GitCli, GitError, line, path_from};

use crate::github::pulls::merged_with_head;
use crate::github::{Cancel, Gh, Repo};

use super::lock::{UnlockOutcome, lock_reason, locked_worktrees, unlock_worktree};
use super::{SessionRecord, worktrees_dir};

/// Where a forced removal keeps what it would lose, as `refs/gvade/removed/<name>`.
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
    /// The folder is there but git cannot read it (no `.git` of its own, or git fails).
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
    /// The worktree's own `HEAD` (detached, or on another branch's commits) is reached by no branch.
    HeadOnNoBranch,
    /// `git branch -d` would refuse: the branch is in its base but not in its upstream or the workspace's `HEAD`.
    BranchNotInHead,
    /// The worktree is locked, not by this session: never undone here.
    Locked {
        /// The reason the lock carries, when it has one.
        reason: Option<String>,
    },
    /// The path is not a plain folder under `.claude/worktrees` (a symlink, a `..`, or elsewhere).
    OutsideWorktrees,
    /// A folder git does not list that is not a worktree of this repository whose gitdir is gone (a clone, a
    /// worktree of another repository, a folder holding listed worktrees).
    NotAGoneWorktree,
    /// A session record names this worktree: it is removed as a session.
    Recorded,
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

fn text_of(output: &[u8]) -> String {
    String::from_utf8_lossy(line(output)).trim().to_owned()
}

fn branch_tip(git: &GitCli, root: &Path, branch: &str) -> Result<Option<String>, GitError> {
    let spec = format!("refs/heads/{branch}^{{commit}}");
    let out = git.run(root, &["rev-parse", "--verify", "--quiet", &spec])?;
    Ok(out.status.success().then(|| text_of(&out.stdout)))
}

fn is_ancestor(git: &GitCli, root: &Path, older: &str, newer: &str) -> Result<bool, GitError> {
    let args = ["merge-base", "--is-ancestor", older, newer];
    let out = git.run(root, &args)?;
    match out.status.code() {
        Some(0) => Ok(true),
        Some(1) => Ok(false),
        _ => Err(GitCli::rejected(root, &args, &out)),
    }
}

fn merged_of(
    git: &GitCli,
    root: &Path,
    branch: &str,
    base_branch: Option<&str>,
) -> Result<Merged, GitError> {
    let Some(tip) = branch_tip(git, root, branch)? else {
        return Ok(Merged::BranchMissing);
    };
    let base = match base_branch {
        Some(base) => {
            if branch_tip(git, root, base)?.is_none() {
                return Ok(Merged::BaseMissing);
            }
            format!("refs/heads/{base}")
        }
        None => "HEAD".to_owned(),
    };
    Ok(if is_ancestor(git, root, &tip, &base)? {
        Merged::Yes
    } else {
        Merged::No
    })
}

fn uncommitted_of(git: &GitCli, worktree: &Path) -> Result<Uncommitted, GitError> {
    if !worktree.is_dir() {
        return Ok(Uncommitted::WorktreeMissing);
    }
    // Without a `.git` of its own, git would walk up and answer for the repository above.
    if !worktree.join(".git").exists() {
        return Ok(Uncommitted::Unreadable);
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

fn upstream_of(git: &GitCli, root: &Path, branch: &str) -> Result<Option<String>, GitError> {
    let upstream = format!("{branch}@{{upstream}}");
    let out = git.run(root, &["rev-parse", "--verify", "--quiet", &upstream])?;
    Ok(out.status.success().then_some(upstream))
}

fn unpushed_of(git: &GitCli, root: &Path, branch: &str) -> Result<Unpushed, GitError> {
    if branch_tip(git, root, branch)?.is_none() {
        return Ok(Unpushed::BranchMissing);
    }
    let Some(upstream) = upstream_of(git, root, branch)? else {
        return Ok(Unpushed::NoUpstream);
    };
    let range = format!("{upstream}..refs/heads/{branch}");
    let args = ["rev-list", "--count", &range];
    let out = git.read(root, &args)?;
    let count: usize = text_of(&out).parse().map_err(|_| GitError::Failed {
        command: format!("git {}", args.join(" ")),
        stderr: format!("not a number: {}", text_of(&out)),
    })?;
    Ok(if count == 0 {
        Unpushed::Synced
    } else {
        Unpushed::Commits(count)
    })
}

/// What the session leaves behind. A missing worktree or branch is a state; only a git that cannot run is an error.
pub fn status(git: &GitCli, record: &SessionRecord) -> Result<CleanupStatus, GitError> {
    let root = &record.workspace_root;
    Ok(CleanupStatus {
        merged: merged_of(git, root, &record.branch, record.base_branch.as_deref())?,
        uncommitted: uncommitted_of(git, &record.worktree)?,
        unpushed: unpushed_of(git, root, &record.branch)?,
    })
}

/// What a removal acts on: a session's worktree and branch, or another's.
struct Subject<'a> {
    root: &'a Path,
    worktree: &'a Path,
    branch: Option<&'a str>,
    base_branch: Option<&'a str>,
    /// The name the kept refs start from.
    name: String,
    /// The pid and session id whose lock may be undone.
    ours: Option<(u32, &'a str)>,
}

/// The worktree's own `HEAD`, when it can be read.
fn head_of(git: &GitCli, worktree: &Path) -> Result<Option<String>, GitError> {
    if !worktree.is_dir() || !worktree.join(".git").exists() {
        return Ok(None);
    }
    let out = git.run(worktree, &["rev-parse", "--verify", "--quiet", "HEAD"])?;
    Ok(out.status.success().then(|| text_of(&out.stdout)))
}

fn on_a_branch(git: &GitCli, root: &Path, commit: &str) -> Result<bool, GitError> {
    let out = git.read(
        root,
        &[
            "for-each-ref",
            "--count=1",
            "--format=%(refname)",
            "--contains",
            commit,
            "refs/heads",
        ],
    )?;
    Ok(!text_of(&out).is_empty())
}

fn plain_refusals(
    git: &GitCli,
    subject: &Subject,
    by_pull: bool,
) -> Result<Vec<Refusal>, GitError> {
    let root = subject.root;
    let mut reasons = Vec::new();
    if let Some(branch) = subject.branch {
        match merged_of(git, root, branch, subject.base_branch)? {
            Merged::No if by_pull => {}
            Merged::No => reasons.push(Refusal::NotMerged),
            Merged::BaseMissing => reasons.push(Refusal::BaseMissing),
            Merged::Yes | Merged::BranchMissing => {}
        }
        // No upstream is not a reason of its own: a branch that is in its base loses nothing.
        if let Unpushed::Commits(commits) = unpushed_of(git, root, branch)? {
            reasons.push(Refusal::Unpushed { commits });
        }
    }
    match uncommitted_of(git, subject.worktree)? {
        Uncommitted::Dirty(files) => reasons.push(Refusal::Uncommitted { files }),
        Uncommitted::Unreadable => reasons.push(Refusal::Unreadable),
        Uncommitted::Clean | Uncommitted::WorktreeMissing => {}
    }
    if let Some(head) = head_of(git, subject.worktree)?
        && !on_a_branch(git, root, &head)?
    {
        reasons.push(Refusal::HeadOnNoBranch);
    }
    // A pull request's merge leaves the tip outside the base: `git branch -d` is then tried and may refuse.
    if reasons.is_empty()
        && !by_pull
        && let Some(branch) = subject.branch
        && let Some(tip) = branch_tip(git, root, branch)?
    {
        // What `git branch -d` will check, asked before anything is removed.
        let target = upstream_of(git, root, branch)?.unwrap_or_else(|| "HEAD".to_owned());
        if !is_ancestor(git, root, &tip, &target)? {
            reasons.push(Refusal::BranchNotInHead);
        }
    }
    Ok(reasons)
}

/// A commit of the uncommitted changes (tracked and untracked) on top of `parent`, as `git stash` does: its first
/// parent is `parent`, its second a commit of what was staged (the index as it was), so a file staged as one thing
/// and edited to another keeps both. It is built in a temporary copy of the worktree's index (`GIT_INDEX_FILE`):
/// the real index and the files are never written. A read error other than "no index" is an error.
fn wip_commit(git: &GitCli, worktree: &Path, parent: &str, name: &str) -> Result<String, GitError> {
    let index = git.git_path(worktree, "index")?;
    let temp = index.with_file_name(format!("index.gvade-{}", std::process::id()));
    let copied = match fs::copy(&index, &temp) {
        Ok(_) => true,
        Err(source) if source.kind() == std::io::ErrorKind::NotFound => false,
        Err(source) => {
            let _ = fs::remove_file(&temp);
            return Err(GitError::Spawn {
                program: index,
                source,
            });
        }
    };
    let made = (|| {
        let env = [("GIT_INDEX_FILE", temp.as_path())];
        if !copied {
            git.read_with(worktree, &["read-tree", "HEAD"], &env, b"")?;
        }
        let staged_tree = text_of(&git.read_with(worktree, &["write-tree"], &env, b"")?);
        git.read_with(worktree, &["add", "--all"], &env, b"")?;
        let tree = text_of(&git.read_with(worktree, &["write-tree"], &env, b"")?);
        let staged = commit_tree(
            git,
            worktree,
            &staged_tree,
            &[parent],
            &format!("gvade: index of {name}"),
        )?;
        commit_tree(
            git,
            worktree,
            &tree,
            &[parent, &staged],
            &format!("gvade: uncommitted changes of {name}"),
        )
    })();
    let _ = fs::remove_file(&temp);
    made
}

fn commit_tree(
    git: &GitCli,
    dir: &Path,
    tree: &str,
    parents: &[&str],
    message: &str,
) -> Result<String, GitError> {
    let mut args = vec![
        "-c",
        "user.name=gvade",
        "-c",
        "user.email=gvade@localhost",
        "-c",
        "commit.gpgsign=false",
        "commit-tree",
        tree,
    ];
    for parent in parents {
        args.push("-p");
        args.push(parent);
    }
    args.push("-m");
    args.push(message);
    Ok(text_of(&git.read(dir, &args)?))
}

/// Writes the refs in one transaction (`create`: none is written over another, all or none), under `<name>`,
/// then `<name>-2`, `<name>-3`… when a name is taken (any of the three, or a ref that clashes as a folder).
fn write_refs(
    git: &GitCli,
    root: &Path,
    name: &str,
    refs: &[(&str, &str)],
) -> Result<(), GitError> {
    for number in 1_u32..=100 {
        let candidate = if number == 1 {
            name.to_owned()
        } else {
            format!("{name}-{number}")
        };
        let mut script = String::new();
        for (suffix, commit) in refs {
            script.push_str(&format!("create {REMOVED}{candidate}{suffix} {commit}\n"));
        }
        match git.read_with(root, &["update-ref", "--stdin"], &[], script.as_bytes()) {
            Ok(_) => return Ok(()),
            Err(GitError::Failed { stderr, .. }) if number < 100 && stderr.contains("exist") => {}
            Err(other) => return Err(other),
        }
    }
    unreachable!("the last attempt returns")
}

/// Writes what the removal would lose under `refs/gvade/removed/` (see the module's docs); fails, and nothing is
/// removed, when a ref cannot be written or the worktree cannot be read (its changes could not be kept).
fn keep(git: &GitCli, subject: &Subject, tip: Option<&str>) -> Result<(), GitError> {
    let head = head_of(git, subject.worktree)?;
    let status = uncommitted_of(git, subject.worktree)?;
    if status == Uncommitted::Unreadable {
        return Err(GitError::Failed {
            command: "git status".to_owned(),
            stderr: format!(
                "{} cannot be read, so its changes cannot be kept; nothing was removed",
                subject.worktree.display()
            ),
        });
    }
    if tip.is_none() && head.is_none() {
        return Ok(());
    }
    let mut wip = None;
    if let (Some(head), Uncommitted::Dirty(_)) = (&head, status) {
        wip = Some(wip_commit(git, subject.worktree, head, &subject.name)?);
    }
    let mut refs: Vec<(&str, &str)> = Vec::new();
    if let Some(tip) = tip {
        refs.push(("", tip));
    }
    if let Some(head) = &head
        && Some(head.as_str()) != tip
    {
        refs.push(("-head", head));
    }
    if let Some(wip) = &wip {
        refs.push(("-wip", wip));
    }
    write_refs(git, subject.root, &subject.name, &refs)
}

/// Forgets git's entry of one missing worktree, and only that one (not `git worktree prune`, which takes every
/// prunable entry of the repository, other tools' too). A relative `gitdir` is read from the entry's folder.
fn forget_entry(git: &GitCli, root: &Path, worktree: &Path) -> Result<(), GitError> {
    let admin = git.git_path(root, "worktrees")?;
    let Ok(read) = fs::read_dir(&admin) else {
        return Ok(());
    };
    let wanted = canon(&worktree.join(".git"));
    for entry in read.flatten() {
        let Ok(text) = fs::read(entry.path().join("gitdir")) else {
            continue;
        };
        if canon(&entry.path().join(path_from(line(&text)))) == wanted {
            fs::remove_dir_all(entry.path()).map_err(|source| GitError::Spawn {
                program: entry.path(),
                source,
            })?;
        }
    }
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
        Ok(())
    } else {
        forget_listed(git, root, worktree)
    }
}

/// [`forget_entry`], then a check against git's list: an entry that could not be matched is an error (fail closed).
fn forget_listed(git: &GitCli, root: &Path, worktree: &Path) -> Result<(), GitError> {
    forget_entry(git, root, worktree)?;
    if listing(git, root)?
        .iter()
        .any(|one| same_path(&one.path, worktree))
    {
        return Err(GitError::Failed {
            command: "git worktree".to_owned(),
            stderr: format!("the entry of {} could not be forgotten", worktree.display()),
        });
    }
    Ok(())
}

/// What [`forget`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ForgetOutcome {
    /// Git no longer lists the session's worktree (its entry was dropped, or there was none).
    Forgotten,
    /// The worktree folder is there (or cannot be told): nothing was touched.
    WorktreePresent,
    /// Git's entry is locked (a removable disk not mounted, or a `gvade` session): nothing was touched, as
    /// `git worktree prune` would not touch it either.
    Locked {
        /// The reason the lock carries, when it has one.
        reason: Option<String>,
    },
}

/// Drops git's entry of an ended session whose worktree folder is gone, and only that entry (Q-203). The branch is
/// never touched. Refused while the folder is there or its presence cannot be told, and while the entry is locked.
pub fn forget(git: &GitCli, record: &SessionRecord) -> Result<ForgetOutcome, GitError> {
    if let Some(refused) = forget_refusal(git, record)? {
        return Ok(refused);
    }
    forget_listed(git, &record.workspace_root, &record.worktree)?;
    Ok(ForgetOutcome::Forgotten)
}

/// Why [`forget`] would touch nothing, without touching anything; `None` when it would go ahead.
pub fn forget_refusal(
    git: &GitCli,
    record: &SessionRecord,
) -> Result<Option<ForgetOutcome>, GitError> {
    if !matches!(record.worktree.try_exists(), Ok(false)) {
        return Ok(Some(ForgetOutcome::WorktreePresent));
    }
    Ok(locked_worktrees(git, &record.workspace_root)?
        .into_iter()
        .find(|lock| same_path(&lock.worktree, &record.worktree))
        .map(|lock| ForgetOutcome::Locked {
            reason: lock.reason,
        }))
}

/// Why [`remove`] (not forced) would refuse, without touching anything: the plain refusals, then another's lock.
/// Empty when it would go ahead (a later change can still refuse it).
pub fn removal_refusals(
    git: &GitCli,
    record: &SessionRecord,
    pid: u32,
) -> Result<Vec<Refusal>, GitError> {
    let subject = session_subject(record, pid);
    let reasons = plain_refusals(git, &subject, false)?;
    if !reasons.is_empty() {
        return Ok(reasons);
    }
    let ours = lock_reason(pid, &record.id);
    Ok(locked_worktrees(git, &record.workspace_root)?
        .into_iter()
        .find(|lock| {
            same_path(&lock.worktree, &record.worktree)
                && lock.reason.as_deref() != Some(ours.as_str())
        })
        .map(|lock| {
            vec![Refusal::Locked {
                reason: lock.reason,
            }]
        })
        .unwrap_or_default())
}

fn execute(git: &GitCli, subject: &Subject, forced: bool) -> Result<RemoveOutcome, GitError> {
    let root = subject.root;
    if !forced {
        let reasons = plain_refusals(git, subject, false)?;
        if !reasons.is_empty() {
            return Ok(RemoveOutcome::Refused(reasons));
        }
    }
    // The lock comes before any ref: a refused call writes nothing. Only a lock that names this process and this
    // session is undone.
    let mut unlock = None;
    for lock in locked_worktrees(git, root)? {
        if !same_path(&lock.worktree, subject.worktree) {
            continue;
        }
        match subject.ours {
            Some((pid, id)) if lock.reason.as_deref() == Some(lock_reason(pid, id).as_str()) => {
                unlock = subject.ours;
            }
            _ => {
                return Ok(RemoveOutcome::Refused(vec![Refusal::Locked {
                    reason: lock.reason,
                }]));
            }
        }
    }
    let tip = match subject.branch {
        Some(branch) => branch_tip(git, root, branch)?,
        None => None,
    };
    if forced {
        // Before anything goes: when what would be lost cannot be kept, nothing is removed.
        keep(git, subject, tip.as_deref())?;
    }
    if let Some((pid, id)) = unlock
        && let UnlockOutcome::HeldByOther { reason } =
            unlock_worktree(git, root, subject.worktree, pid, id)?
    {
        return Ok(RemoveOutcome::Refused(vec![Refusal::Locked { reason }]));
    }
    drop_worktree(git, root, subject.worktree, forced)?;
    if let (Some(branch), Some(_)) = (subject.branch, &tip) {
        git.read(root, &["branch", if forced { "-D" } else { "-d" }, branch])?;
    }
    Ok(RemoveOutcome::Removed)
}

fn session_subject(record: &SessionRecord, pid: u32) -> Subject<'_> {
    Subject {
        root: &record.workspace_root,
        worktree: &record.worktree,
        branch: Some(&record.branch),
        base_branch: record.base_branch.as_deref(),
        name: record.name.clone(),
        ours: Some((pid, &record.id)),
    }
}

/// `git worktree remove` then `git branch -d` for an ended session. A session that is not merged, has uncommitted
/// changes, commits not pushed, or a `HEAD` no branch reaches is refused, with the reasons. `pid` is this
/// process's: only a lock that names it and this session is undone.
pub fn remove(git: &GitCli, record: &SessionRecord, pid: u32) -> Result<RemoveOutcome, GitError> {
    execute(git, &session_subject(record, pid), false)
}

/// The forced removal: what would be lost is kept first under `refs/gvade/removed/` (see the module's docs; when
/// that fails nothing is removed), then `git worktree remove --force` and `git branch -D`. Another's lock still
/// refuses.
pub fn remove_forced(
    git: &GitCli,
    record: &SessionRecord,
    pid: u32,
) -> Result<RemoveOutcome, GitError> {
    execute(git, &session_subject(record, pid), true)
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
    match fs::read_dir(&dir) {
        Ok(read) => {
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
        Err(source) if source.kind() == std::io::ErrorKind::NotFound => {}
        Err(source) => {
            return Err(GitError::Spawn {
                program: dir,
                source,
            });
        }
    }
    Ok(found)
}

/// Whether `path` is a worktree folder of this repository whose gitdir is gone: its `.git` is a file whose `gitdir:`
/// points into this repository's `worktrees/` folder, at something that no longer exists.
fn is_gone_worktree(git: &GitCli, root: &Path, path: &Path) -> Result<bool, GitError> {
    let Ok(meta) = fs::symlink_metadata(path.join(".git")) else {
        return Ok(false);
    };
    if !meta.is_file() {
        return Ok(false);
    }
    let Ok(text) = fs::read(path.join(".git")) else {
        return Ok(false);
    };
    let text = String::from_utf8_lossy(&text).into_owned();
    let Some(target) = text.trim().strip_prefix("gitdir:") else {
        return Ok(false);
    };
    let target = path.join(target.trim());
    let admin = canon(&git.git_path(root, "worktrees")?);
    Ok(canon(&target).starts_with(&admin) && !target.exists())
}

fn sanitized(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '/') {
                c
            } else {
                '-'
            }
        })
        .collect()
}

/// Removes one worktree [`list_unrecorded`] gave, because the person asked. What it is (listed, locked, branch) is
/// read again now, not taken from `item`; only its path is. Plain applies the same rules as a session (merged into
/// the workspace's `HEAD`, uncommitted, unpushed, a `HEAD` no branch reaches); forced keeps what would be lost under
/// `refs/gvade/removed/` (the branch's name, else the folder's). A locked or recorded one is never removed here. A
/// folder git no longer lists is deleted, only when forced, if it is a worktree of this repository whose gitdir is
/// gone; a symlink, a `..` path, a clone or a folder holding listed worktrees is refused.
pub fn remove_unrecorded(
    git: &GitCli,
    root: &Path,
    records: &[SessionRecord],
    item: &Unrecorded,
    forced: bool,
) -> Result<RemoveOutcome, GitError> {
    let dir = canon(&worktrees_dir(root));
    let path = canon(&item.path);
    let plain_folder = fs::symlink_metadata(&item.path)
        .map(|meta| !meta.file_type().is_symlink())
        .unwrap_or(true);
    if item
        .path
        .components()
        .any(|part| part == Component::ParentDir)
        || !plain_folder
        || !path.starts_with(&dir)
        || path == dir
    {
        return Ok(RemoveOutcome::Refused(vec![Refusal::OutsideWorktrees]));
    }
    if records.iter().any(|one| same_path(&one.worktree, &path)) {
        return Ok(RemoveOutcome::Refused(vec![Refusal::Recorded]));
    }
    let entries = listing(git, root)?;
    let Some(entry) = entries.iter().find(|one| same_path(&one.path, &path)) else {
        return remove_unlisted(git, root, &entries, item, &path, forced);
    };
    if let Some(reason) = &entry.locked {
        return Ok(RemoveOutcome::Refused(vec![Refusal::Locked {
            reason: reason.clone(),
        }]));
    }
    let name = match &entry.branch {
        Some(branch) => branch.clone(),
        None => sanitized(&name_of(&entry.path)),
    };
    let subject = Subject {
        root,
        worktree: &entry.path,
        branch: entry.branch.as_deref(),
        base_branch: None,
        name,
        ours: None,
    };
    execute(git, &subject, forced)
}

fn remove_unlisted(
    git: &GitCli,
    root: &Path,
    entries: &[Entry],
    item: &Unrecorded,
    path: &Path,
    forced: bool,
) -> Result<RemoveOutcome, GitError> {
    let holds_listed = entries.iter().any(|one| {
        let other = canon(&one.path);
        other != path && other.starts_with(path)
    });
    if holds_listed || !is_gone_worktree(git, root, &item.path)? {
        return Ok(RemoveOutcome::Refused(vec![Refusal::NotAGoneWorktree]));
    }
    if !forced {
        return Ok(RemoveOutcome::Refused(vec![Refusal::Unreadable]));
    }
    fs::remove_dir_all(&item.path).map_err(|source| GitError::Spawn {
        program: item.path.clone(),
        source,
    })?;
    Ok(RemoveOutcome::Removed)
}

/// How a session branch counts as merged by a pull request (Q-318).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PullMerge {
    /// A merged pull request of this repo into the session's base has the branch's current tip as its head.
    Merged(u64),
    /// None has.
    NotMerged,
    /// GitHub could not be read (or the session has no base branch): as not merged.
    Unknown,
}

/// Whether a branch that is not in its base was merged by a pull request. Any [`crate::github::GhError`] is
/// `Unknown`, which the callers treat as "not merged".
pub fn merged_by_pull(
    git: &GitCli,
    record: &SessionRecord,
    gh: &Gh,
    repo: &Repo,
    cancel: &Cancel,
) -> Result<PullMerge, GitError> {
    let root = &record.workspace_root;
    let Some(base) = record.base_branch.as_deref() else {
        return Ok(PullMerge::Unknown);
    };
    let Some(tip) = branch_tip(git, root, &record.branch)? else {
        return Ok(PullMerge::NotMerged);
    };
    Ok(
        match merged_with_head(gh, repo, base, &record.branch, &tip, cancel) {
            Ok(Some(number)) => PullMerge::Merged(number),
            Ok(None) => PullMerge::NotMerged,
            Err(_) => PullMerge::Unknown,
        },
    )
}

/// [`status`] with the pull request as a second source: a branch that is not in its base but was merged by a pull
/// request reads as [`Merged::Yes`].
pub fn status_with_pulls(
    git: &GitCli,
    record: &SessionRecord,
    gh: &Gh,
    repo: &Repo,
    cancel: &Cancel,
) -> Result<CleanupStatus, GitError> {
    let mut got = status(git, record)?;
    if got.merged == Merged::No
        && let PullMerge::Merged(_) = merged_by_pull(git, record, gh, repo, cancel)?
    {
        got.merged = Merged::Yes;
    }
    Ok(got)
}

/// What [`remove_with_pulls`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PullRemoval {
    /// The worktree and the branch are gone.
    Removed,
    /// The worktree is gone but `git branch -d` refused, so the branch stays (never `-D`).
    BranchKept {
        /// What git said.
        reason: String,
    },
    /// Nothing was removed, for these reasons.
    Refused(Vec<Refusal>),
}

/// [`remove`], with a merged pull request counting as merged (Q-318). Everything else still refuses (uncommitted
/// changes, commits not pushed, a lock). The branch goes with `git branch -d` only; when git refuses it stays and
/// the answer is [`PullRemoval::BranchKept`]. When GitHub cannot be read this is [`remove`].
pub fn remove_with_pulls(
    git: &GitCli,
    record: &SessionRecord,
    pid: u32,
    gh: &Gh,
    repo: &Repo,
    cancel: &Cancel,
) -> Result<PullRemoval, GitError> {
    let in_base = merged_of(
        git,
        &record.workspace_root,
        &record.branch,
        record.base_branch.as_deref(),
    )?;
    let by_pull = in_base == Merged::No
        && matches!(
            merged_by_pull(git, record, gh, repo, cancel)?,
            PullMerge::Merged(_)
        );
    if !by_pull {
        return Ok(match remove(git, record, pid)? {
            RemoveOutcome::Removed => PullRemoval::Removed,
            RemoveOutcome::Refused(reasons) => PullRemoval::Refused(reasons),
        });
    }
    let subject = session_subject(record, pid);
    let reasons = plain_refusals(git, &subject, true)?;
    if !reasons.is_empty() {
        return Ok(PullRemoval::Refused(reasons));
    }
    let root = subject.root;
    if let Some(lock) = locked_worktrees(git, root)?
        .into_iter()
        .find(|lock| same_path(&lock.worktree, subject.worktree))
    {
        let ours = lock_reason(pid, &record.id);
        if lock.reason.as_deref() != Some(ours.as_str()) {
            return Ok(PullRemoval::Refused(vec![Refusal::Locked {
                reason: lock.reason,
            }]));
        }
        if let UnlockOutcome::HeldByOther { reason } =
            unlock_worktree(git, root, subject.worktree, pid, &record.id)?
        {
            return Ok(PullRemoval::Refused(vec![Refusal::Locked { reason }]));
        }
    }
    drop_worktree(git, root, subject.worktree, false)?;
    let out = git.run(root, &["branch", "-d", record.branch.as_str()])?;
    Ok(if out.status.success() {
        PullRemoval::Removed
    } else {
        PullRemoval::BranchKept {
            reason: String::from_utf8_lossy(&out.stderr).trim().to_owned(),
        }
    })
}
