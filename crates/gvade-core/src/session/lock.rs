//! The lock of a running session's worktree (Q-183): `git worktree lock --reason "gvade pid <pid> session <id>"`.
//!
//! A lock whose reason names a `gvade` pid that is no longer running is stale. It is found as data
//! ([`stale_locks`]) and undone only by an explicit [`unlock_stale`]; a lock with any other reason is another
//! tool's and is never touched.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::git::{GitCli, GitError, path_from};

const PREFIX: &str = "gvade pid ";
const MIDDLE: &str = " session ";

/// The reason a session's lock carries.
pub fn lock_reason(pid: u32, session_id: &str) -> String {
    format!("{PREFIX}{pid}{MIDDLE}{session_id}")
}

/// The pid and session id a reason names; `None` for a reason that is not exactly [`lock_reason`]'s shape.
pub fn parse_lock_reason(reason: &str) -> Option<(u32, String)> {
    let rest = reason.strip_prefix(PREFIX)?;
    let (pid, id) = rest.split_once(MIDDLE)?;
    if pid.is_empty() || !pid.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    if id.is_empty() || id.contains(char::is_whitespace) {
        return None;
    }
    Some((pid.parse().ok()?, id.to_owned()))
}

/// A locked worktree, as `git worktree list` tells it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LockedWorktree {
    /// Its path, as git prints it.
    pub worktree: PathBuf,
    /// Why it is locked; `None` for a lock without a reason.
    pub reason: Option<String>,
}

/// The result of [`lock_worktree`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LockOutcome {
    /// It is locked now.
    Locked,
    /// It was locked already, by anyone (this process included): the lock is as it was.
    AlreadyLocked {
        /// The reason it carries, when it has one.
        reason: Option<String>,
    },
}

/// The result of an unlock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnlockOutcome {
    /// The lock was ours and is gone.
    Unlocked,
    /// There was no lock.
    NotLocked,
    /// The lock is not the one asked about: left as it is.
    HeldByOther {
        /// The reason it carries, when it has one.
        reason: Option<String>,
    },
}

/// A lock that names a `gvade` pid that is no longer running. Only data: nothing is unlocked by finding it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaleLock {
    /// The worktree it locks, as git prints it.
    pub worktree: PathBuf,
    /// The pid its reason names.
    pub pid: u32,
    /// The session id its reason names.
    pub session_id: String,
}

/// Every locked worktree of the repository at `root`.
pub fn locked_worktrees(git: &GitCli, root: &Path) -> Result<Vec<LockedWorktree>, GitError> {
    let out = git.read(root, &["worktree", "list", "--porcelain", "-z"])?;
    let mut found = Vec::new();
    let mut current: Option<PathBuf> = None;
    for field in out.split(|byte| *byte == 0) {
        if let Some(path) = field.strip_prefix(b"worktree ") {
            current = Some(path_from(path));
        } else if field == b"locked" {
            if let Some(worktree) = current.clone() {
                found.push(LockedWorktree {
                    worktree,
                    reason: None,
                });
            }
        } else if let Some(reason) = field.strip_prefix(b"locked ")
            && let Some(worktree) = current.clone()
        {
            found.push(LockedWorktree {
                worktree,
                reason: Some(String::from_utf8_lossy(reason).into_owned()),
            });
        }
    }
    Ok(found)
}

fn same_path(left: &Path, right: &Path) -> bool {
    left == right || matches!((left.canonicalize(), right.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

fn lock_of(git: &GitCli, root: &Path, worktree: &Path) -> Result<Option<Option<String>>, GitError> {
    Ok(locked_worktrees(git, root)?
        .into_iter()
        .find(|lock| same_path(&lock.worktree, worktree))
        .map(|lock| lock.reason))
}

/// Locks `worktree` for the running session `session_id` of process `pid`. A worktree locked already keeps its
/// lock, whoever made it.
pub fn lock_worktree(
    git: &GitCli,
    root: &Path,
    worktree: &Path,
    pid: u32,
    session_id: &str,
) -> Result<LockOutcome, GitError> {
    if let Some(reason) = lock_of(git, root, worktree)? {
        return Ok(LockOutcome::AlreadyLocked { reason });
    }
    let reason = lock_reason(pid, session_id);
    let path = worktree.to_string_lossy().into_owned();
    git.read(root, &["worktree", "lock", "--reason", &reason, &path])?;
    Ok(LockOutcome::Locked)
}

/// Unlocks `worktree` when its lock is exactly the one [`lock_worktree`] makes for `pid` and `session_id`.
pub fn unlock_worktree(
    git: &GitCli,
    root: &Path,
    worktree: &Path,
    pid: u32,
    session_id: &str,
) -> Result<UnlockOutcome, GitError> {
    unlock_if(git, root, worktree, &lock_reason(pid, session_id))
}

fn unlock_if(
    git: &GitCli,
    root: &Path,
    worktree: &Path,
    expected: &str,
) -> Result<UnlockOutcome, GitError> {
    match lock_of(git, root, worktree)? {
        None => Ok(UnlockOutcome::NotLocked),
        Some(reason) if reason.as_deref() == Some(expected) => {
            let path = worktree.to_string_lossy().into_owned();
            git.read(root, &["worktree", "unlock", &path])?;
            Ok(UnlockOutcome::Unlocked)
        }
        Some(reason) => Ok(UnlockOutcome::HeldByOther { reason }),
    }
}

/// The locks of `root`'s worktrees that name a `gvade` pid for which `alive` says no. Reads only.
pub fn stale_locks(
    git: &GitCli,
    root: &Path,
    alive: &dyn Fn(u32) -> bool,
) -> Result<Vec<StaleLock>, GitError> {
    Ok(locked_worktrees(git, root)?
        .into_iter()
        .filter_map(|lock| {
            let (pid, session_id) = parse_lock_reason(lock.reason.as_deref()?)?;
            (!alive(pid)).then_some(StaleLock {
                worktree: lock.worktree,
                pid,
                session_id,
            })
        })
        .collect())
}

/// Unlocks a lock [`stale_locks`] listed, when it is still the same lock.
pub fn unlock_stale(
    git: &GitCli,
    root: &Path,
    stale: &StaleLock,
) -> Result<UnlockOutcome, GitError> {
    unlock_if(
        git,
        root,
        &stale.worktree,
        &lock_reason(stale.pid, &stale.session_id),
    )
}

/// When the process with this pid started, when the system says: Linux reads `/proc`, Windows asks PowerShell. `None`
/// when it cannot be told (another system, a process that is gone): the caller then trusts the pid.
pub fn process_start(pid: u32) -> Option<std::time::SystemTime> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // brand: allowed, a Windows process creation flag, not a colour
        const NO_WINDOW: u32 = 0x0800_0000;
        let script = format!(
            "[DateTimeOffset]::new((Get-Process -Id {pid}).StartTime.ToUniversalTime()).ToUnixTimeSeconds()"
        );
        let output = Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .creation_flags(NO_WINDOW)
            .stdin(Stdio::null())
            .output()
            .ok()?;
        let seconds: u64 = String::from_utf8_lossy(&output.stdout)
            .trim()
            .parse()
            .ok()?;
        Some(std::time::UNIX_EPOCH + std::time::Duration::from_secs(seconds))
    }
    #[cfg(target_os = "linux")]
    {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        // The command name, in parentheses, may hold spaces: the fields count from the last `)`.
        let after = &stat[stat.rfind(')')? + 1..];
        // `after` starts at field 3 (state); the start time is field 22, in clock ticks since boot.
        let ticks: u64 = after.split_whitespace().nth(19)?.parse().ok()?;
        let booted: u64 = std::fs::read_to_string("/proc/stat")
            .ok()?
            .lines()
            .find_map(|line| line.strip_prefix("btime "))?
            .trim()
            .parse()
            .ok()?;
        // USER_HZ is 100 on every Linux the ADE targets.
        Some(std::time::UNIX_EPOCH + std::time::Duration::from_millis(booted * 1000 + ticks * 10))
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = pid;
        None
    }
}

/// Whether a process with this pid is running. A pid that cannot be told counts as running: a lock is never
/// called stale on a guess.
pub fn process_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW
        // brand: allowed, a Windows process creation flag, not a colour
        const NO_WINDOW: u32 = 0x0800_0000;
        let output = Command::new("tasklist")
            .args(["/FI", &format!("PID eq {pid}"), "/NH", "/FO", "CSV"])
            .creation_flags(NO_WINDOW)
            .stdin(Stdio::null())
            .output();
        match output {
            Ok(output) if output.status.success() => {
                String::from_utf8_lossy(&output.stdout).contains(&format!("\"{pid}\""))
            }
            _ => true,
        }
    }
    #[cfg(not(windows))]
    {
        if Path::new("/proc/self").exists() {
            return Path::new("/proc").join(pid.to_string()).exists();
        }
        signal_probe(Path::new("kill"), pid)
    }
}

/// `kill -0 <pid>` with the program `kill`: whether the process exists. The message is read only in the C locale,
/// which `LC_ALL=C` forces, so a translated `kill` cannot make a live process owned by another user look dead.
#[cfg(not(windows))]
pub fn signal_probe(kill: &Path, pid: u32) -> bool {
    let output = Command::new(kill)
        .args(["-0", &pid.to_string()])
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .output();
    match output {
        Ok(output) if output.status.success() => true,
        // Another user's process exists but cannot be signalled.
        Ok(output) => String::from_utf8_lossy(&output.stderr)
            .to_lowercase()
            .contains("not permitted"),
        Err(_) => true,
    }
}
