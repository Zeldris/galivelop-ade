//! The shell of the terminal panel (T10): which one runs, and the command that starts it in a place.
//!
//! Nothing is spawned here and there is no UI: the panel turns a [`ShellCommand`] into a process on a PTY.

use std::error::Error;
use std::ffi::OsString;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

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

/// Sends the hang-up to the process group led by the shell `pid` (the shell leads its own, see `setsid` in
/// `portable-pty`). Windows has no groups: the backend's drop ends the shell there.
pub fn hangup(pid: u32) {
    #[cfg(unix)]
    if pid > 1 {
        // SAFETY: `killpg` only sends a signal.
        unsafe {
            libc::killpg(pid as libc::pid_t, libc::SIGHUP);
        }
    }
    #[cfg(not(unix))]
    let _ = pid;
}

/// Waits until the group of `pid` is gone, killing what is left once `grace` passes. Whether it is gone.
pub fn wait_gone(pid: u32, grace: Duration) -> bool {
    #[cfg(unix)]
    {
        if pid <= 1 {
            return true;
        }
        let group = pid as libc::pid_t;
        // SAFETY (both): signal 0 and SIGKILL only look at or signal the group.
        let alive = || unsafe { libc::killpg(group, 0) == 0 };
        let wait = |limit: Duration| {
            let started = Instant::now();
            while alive() {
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
        unsafe {
            libc::killpg(group, libc::SIGKILL);
        }
        wait(Duration::from_secs(2))
    }
    #[cfg(not(unix))]
    {
        let _ = (pid, grace);
        true
    }
}

/// Ends the terminal process `pid`: hang-up to its group, killed after `grace`. Whether it is gone.
pub fn end(pid: u32, grace: Duration) -> bool {
    hangup(pid);
    wait_gone(pid, grace)
}
