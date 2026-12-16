//! The shell of the terminal panel (T10): which one runs, and the command that starts it in a place.
//!
//! Nothing is spawned here and there is no UI: the panel turns a [`ShellCommand`] into a process on a PTY.

use std::error::Error;
use std::ffi::OsString;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;
#[cfg(unix)]
use std::time::Instant;

use crate::interpreters::Lookup;

/// The variables set on top of the inherited environment.
const ENVIRONMENT: [(&str, &str); 2] = [("TERM", "xterm-256color"), ("COLORTERM", "truecolor")];

/// Whose shell rules apply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    /// Linux and macOS.
    Unix,
    Windows,
}

impl Os {
    /// The system of this process.
    pub fn current() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else {
            Self::Unix
        }
    }
}

/// Where a terminal runs; one terminal per place.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Place {
    /// A workspace, by its root.
    Workspace(PathBuf),
    /// An agent session, by its worktree.
    Session(PathBuf),
}

impl Place {
    /// The folder the shell starts in.
    pub fn folder(&self) -> &Path {
        match self {
            Self::Workspace(folder) | Self::Session(folder) => folder,
        }
    }
}

/// How the shell of a terminal is started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShellCommand {
    pub program: PathBuf,
    pub args: Vec<OsString>,
    /// The folder of the place.
    pub cwd: PathBuf,
    /// Set on top of the ADE's environment, which the shell inherits: these do not replace it.
    pub env: Vec<(OsString, OsString)>,
}

/// Why a terminal cannot be started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TerminalError {
    /// Nothing exists at the place's folder.
    FolderNotFound { path: PathBuf },
    /// The place's folder is something else, a file for example.
    NotAFolder { path: PathBuf },
    /// The place's folder cannot be looked at.
    FolderUnreadable { path: PathBuf, kind: io::ErrorKind },
    /// Windows only: no PowerShell on `PATH` and `COMSPEC` is unset or empty.
    NoShell,
}

impl fmt::Display for TerminalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::FolderNotFound { path } => {
                write!(f, "the folder {} does not exist", path.display())
            }
            Self::NotAFolder { path } => write!(f, "{} is not a folder", path.display()),
            Self::FolderUnreadable { path, kind } => {
                write!(f, "the folder {} cannot be read: {kind}", path.display())
            }
            Self::NoShell => f.write_str(
                "no shell was found: neither `pwsh.exe` nor `powershell.exe` is on PATH and COMSPEC is not set",
            ),
        }
    }
}

impl Error for TerminalError {}

/// The `on_path` of [`shell_program`] for a `PATH` value: it finds nothing when there is none.
pub fn path_lookup(os: Os, path: Option<OsString>) -> impl Fn(&str) -> Option<PathBuf> {
    let lookup = Lookup {
        windows: os == Os::Windows,
        path: path
            .map(|path| std::env::split_paths(&path).collect())
            .unwrap_or_default(),
        git_bash_variable: None,
    };
    move |name| lookup.program(name)
}

/// The shell to run. `var` reads an environment variable and `on_path` finds a program by its name without `.exe`.
///
/// Unix: `$SHELL`, else `/bin/sh`. Windows: `pwsh`, else `powershell`, else `%COMSPEC%`. An empty variable counts as
/// unset.
pub fn shell_program(
    os: Os,
    var: impl Fn(&str) -> Option<OsString>,
    on_path: impl Fn(&str) -> Option<PathBuf>,
) -> Result<PathBuf, TerminalError> {
    let set = |name| {
        var(name)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    };
    match os {
        Os::Unix => Ok(set("SHELL").unwrap_or_else(|| PathBuf::from("/bin/sh"))),
        Os::Windows => on_path("pwsh")
            .or_else(|| on_path("powershell"))
            .or_else(|| set("COMSPEC"))
            .ok_or(TerminalError::NoShell),
    }
}

/// The command of the terminal of `place`, once its folder is checked to be there.
pub fn shell_command(
    place: &Place,
    os: Os,
    var: impl Fn(&str) -> Option<OsString>,
    on_path: impl Fn(&str) -> Option<PathBuf>,
) -> Result<ShellCommand, TerminalError> {
    let cwd = place.folder();
    check_folder(cwd)?;
    Ok(ShellCommand {
        program: shell_program(os, var, on_path)?,
        args: Vec::new(),
        cwd: cwd.to_path_buf(),
        env: ENVIRONMENT
            .map(|(name, value)| (name.into(), value.into()))
            .into(),
    })
}

/// [`shell_command`] with this process's system and environment.
pub fn shell_command_from_env(place: &Place) -> Result<ShellCommand, TerminalError> {
    let os = Os::current();
    let on_path = path_lookup(os, std::env::var_os("PATH"));
    shell_command(place, os, |name| std::env::var_os(name), on_path)
}

fn check_folder(path: &Path) -> Result<(), TerminalError> {
    let path_buf = || path.to_path_buf();
    match fs::metadata(path) {
        Ok(metadata) if metadata.is_dir() => Ok(()),
        Ok(_) => Err(TerminalError::NotAFolder { path: path_buf() }),
        Err(error) => Err(match error.kind() {
            io::ErrorKind::NotFound | io::ErrorKind::NotADirectory => {
                TerminalError::FolderNotFound { path: path_buf() }
            }
            kind => TerminalError::FolderUnreadable {
                path: path_buf(),
                kind,
            },
        }),
    }
}

/// How long a hung-up shell has to go before it is killed.
pub const GRACE: Duration = Duration::from_millis(1500);

/// The processes of the terminal whose shell is `shell`: the shell, its process group and (on Linux, through
/// `/proc`) everything of its session, as an interactive shell gives each job a group of its own. Zombies and the
/// ADE itself are left out. Each is `(pid, process group)`.
#[cfg(unix)]
fn members(shell: u32) -> Vec<(libc::pid_t, libc::pid_t)> {
    // SAFETY: both only read this process's ids.
    let (me, my_group) = unsafe { (libc::getpid(), libc::getpgrp()) };
    let shell = shell as libc::pid_t;
    let mut found = Vec::new();
    let Ok(entries) = std::fs::read_dir("/proc") else {
        // No `/proc` (not Linux): the shell's group only.
        // SAFETY: signal 0 only looks.
        if unsafe { libc::killpg(shell, 0) } == 0 && shell != my_group {
            found.push((shell, shell));
        }
        return found;
    };
    for entry in entries.flatten() {
        let Some(pid) = entry
            .file_name()
            .to_str()
            .and_then(|name| name.parse::<libc::pid_t>().ok())
        else {
            continue;
        };
        // Bytes: the kernel cuts the name at 15 of them, maybe inside a character.
        let Ok(stat) = std::fs::read(entry.path().join("stat")) else {
            continue;
        };
        let stat = String::from_utf8_lossy(&stat);
        // `pid (comm) state ppid pgrp session ...`: the name may hold anything, so count from the last `)`.
        let Some(rest) = stat.rsplit_once(')').map(|(_, rest)| rest) else {
            continue;
        };
        let mut fields = rest.split_whitespace();
        let (Some(state), Some(_), Some(group), Some(session)) = (
            fields.next(),
            fields.next(),
            fields
                .next()
                .and_then(|one| one.parse::<libc::pid_t>().ok()),
            fields
                .next()
                .and_then(|one| one.parse::<libc::pid_t>().ok()),
        ) else {
            continue;
        };
        if state == "Z" || pid <= 1 || pid == me || group == my_group {
            continue;
        }
        if session == shell || group == shell || pid == shell {
            found.push((pid, group));
        }
    }
    found
}

/// Sends `signal` to every process of the terminal of `shell`: its groups and each process (a job that left the
/// group but not the session).
#[cfg(unix)]
fn signal_all(shell: u32, signal: libc::c_int) {
    let mut groups = Vec::new();
    for (pid, group) in members(shell) {
        // SAFETY: `kill` and `killpg` only send a signal; `members` never gives a pid or group <= 1 nor ours.
        unsafe {
            libc::kill(pid, signal);
        }
        if group > 1 && !groups.contains(&group) {
            groups.push(group);
            unsafe {
                libc::killpg(group, signal);
            }
        }
    }
}

/// Sends the hang-up to the whole terminal of the shell `pid` (the shell leads its own session, see `setsid` in
/// `portable-pty`): its group and the groups of its jobs. Windows has no hang-up, so nothing is done there: [`end`]
/// ends the process tree, or the drop of the backend its shell.
pub fn hangup(pid: u32) {
    #[cfg(unix)]
    if pid > 1 {
        signal_all(pid, libc::SIGHUP);
    }
    #[cfg(not(unix))]
    let _ = pid;
}

/// Waits until the terminals of all `pids` are gone, killing what is left once `grace` has passed (one deadline for
/// all, then a shared 2 s wait). Whether all are gone. On Windows it neither waits nor kills and says `true`: its
/// callers drop the backends first, which terminates each shell and lets its pid be reused.
pub fn wait_all_gone(pids: &[u32], grace: Duration) -> bool {
    #[cfg(unix)]
    {
        let pids: Vec<u32> = pids.iter().copied().filter(|pid| *pid > 1).collect();
        let wait = |limit: Duration| {
            let started = Instant::now();
            while pids.iter().any(|pid| !members(*pid).is_empty()) {
                if started.elapsed() >= limit {
                    return false;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            true
        };
        if wait(grace) {
            return true;
        }
        for pid in &pids {
            signal_all(*pid, libc::SIGKILL);
        }
        wait(Duration::from_secs(2))
    }
    #[cfg(not(unix))]
    {
        let _ = (pids, grace);
        true
    }
}

/// [`wait_all_gone`] for the terminal of `pid` alone.
pub fn wait_gone(pid: u32, grace: Duration) -> bool {
    wait_all_gone(&[pid], grace)
}

/// Waits for every terminal of `pids`, already hung up, to be gone: one grace for all.
pub fn end_all(pids: &[u32], grace: Duration) -> bool {
    wait_all_gone(pids, grace)
}

/// Ends the terminal process `pid`: hang-up to its group and session, killed after `grace`. Whether it is gone.
///
/// On Windows its process tree is terminated at once and the shell has `grace` and 2 s more to be gone. The backend
/// must still hold the shell, so that `pid` cannot be another's.
#[cfg(not(windows))]
pub fn end(pid: u32, grace: Duration) -> bool {
    hangup(pid);
    wait_gone(pid, grace)
}

#[cfg(windows)]
pub fn end(pid: u32, grace: Duration) -> bool {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};

    use windows_sys::Win32::Foundation::{ERROR_INVALID_PARAMETER, GetLastError, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
    };

    // SAFETY: only asks for a handle to wait on, and why there is none.
    let (handle, error) = unsafe {
        let handle = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        (handle, GetLastError())
    };
    if handle.is_null() {
        // What Windows answers for a pid that no process has; for any other reason the shell may be alive.
        if error == ERROR_INVALID_PARAMETER {
            return true;
        }
        crate::agent::process::kill_group(pid);
        return false;
    }
    // SAFETY: a new handle that nothing else owns.
    let shell = unsafe { OwnedHandle::from_raw_handle(handle) };
    crate::agent::process::kill_group(pid);
    let limit = (grace + Duration::from_secs(2)).as_millis();
    let limit = u32::try_from(limit).unwrap_or(u32::MAX - 1);
    // SAFETY: the handle is open until the end of this function.
    unsafe { WaitForSingleObject(shell.as_raw_handle(), limit) == WAIT_OBJECT_0 }
}
