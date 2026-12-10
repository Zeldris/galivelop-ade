//! Finding the bash and python the workflow's scripts run under.
//!
//! Bash is found as T8's guards find it (Git Bash on Windows); python as `python3`, then `python`, then `py -3`. A
//! missing one is a [`MissingInterpreter`] naming it: the workflow operation is refused, never replaced by plain git.

use std::error::Error;
use std::ffi::OsString;
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::approval::Guards;

/// An interpreter the workflow's scripts need.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Interpreter {
    /// `bash`; Git Bash on Windows.
    Bash,
    /// Python 3.
    Python,
}

/// The interpreter a workflow operation needs is not there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MissingInterpreter(pub Interpreter);

impl fmt::Display for MissingInterpreter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self.0 {
            Interpreter::Bash => {
                "bash was not found: install it, or on Windows set CLAUDE_CODE_GIT_BASH_PATH or put Git for \
                 Windows' git.exe on PATH"
            }
            Interpreter::Python => {
                "python was not found: none of `python3`, `python` and `py` is on PATH; install Python 3"
            }
        })
    }
}

impl Error for MissingInterpreter {}

/// How an interpreter is started: its program and the arguments that go before the script's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InterpreterCommand {
    /// The absolute path of the program.
    pub program: PathBuf,
    /// `-3` for the `py` launcher, else nothing.
    pub args: Vec<OsString>,
}

impl InterpreterCommand {
    /// A command of the interpreter, ready for the script and its arguments.
    pub fn command(&self) -> Command {
        let mut command = Command::new(&self.program);
        command.args(&self.args);
        command
    }
}

/// Where the interpreters are looked for.
#[derive(Debug, Clone, Default)]
pub struct Lookup {
    /// Whether to look as on Windows: `.exe` names, and Git Bash for `bash`.
    pub windows: bool,
    /// The folders of `PATH`, in order. Relative ones are skipped: they would name a program of whatever folder the
    /// script runs in, a repository's included.
    pub path: Vec<PathBuf>,
    /// `CLAUDE_CODE_GIT_BASH_PATH`, read only on Windows.
    pub git_bash_variable: Option<OsString>,
}

impl Lookup {
    /// This process's platform and environment.
    pub fn from_env() -> Self {
        Self {
            windows: cfg!(windows),
            path: std::env::var_os("PATH")
                .map(|path| std::env::split_paths(&path).collect())
                .unwrap_or_default(),
            git_bash_variable: std::env::var_os("CLAUDE_CODE_GIT_BASH_PATH"),
        }
    }

    /// The `bash` of the workflow's scripts.
    pub fn bash(&self) -> Result<InterpreterCommand, MissingInterpreter> {
        let found = if self.windows {
            // Never a bare `bash`: Windows would find WSL's `System32\bash.exe` first.
            Guards::find_git_bash(self.git_bash_variable.clone(), &self.folders())
        } else {
            self.on_path("bash", false)
        };
        found
            .map(|program| InterpreterCommand {
                program,
                args: Vec::new(),
            })
            .ok_or(MissingInterpreter(Interpreter::Bash))
    }

    /// Python 3: `python3`, then `python`, then `py -3`.
    pub fn python(&self) -> Result<InterpreterCommand, MissingInterpreter> {
        let candidates: [(&str, &[&str]); 3] = [("python3", &[]), ("python", &[]), ("py", &["-3"])];
        candidates
            .iter()
            .find_map(|(name, args)| {
                Some(InterpreterCommand {
                    // The launcher is a real program wherever it is.
                    program: self.on_path(name, *name != "py")?,
                    args: args.iter().map(OsString::from).collect(),
                })
            })
            .ok_or(MissingInterpreter(Interpreter::Python))
    }

    fn folders(&self) -> Vec<PathBuf> {
        self.path
            .iter()
            .filter(|folder| folder.is_absolute())
            .cloned()
            .collect()
    }

    /// The first program called `name` on the path. With `no_aliases`, on Windows, a `WindowsApps` folder is passed
    /// over: without Python installed, its `python.exe` and `python3.exe` only offer the Store and exit with 9009.
    fn on_path(&self, name: &str, no_aliases: bool) -> Option<PathBuf> {
        let file = if self.windows {
            format!("{name}.exe")
        } else {
            name.to_owned()
        };
        self.folders()
            .into_iter()
            .filter(|folder| !(self.windows && no_aliases && is_windows_apps(folder)))
            .map(|folder| folder.join(&file))
            .find(|program| is_program(program))
    }
}

fn is_windows_apps(folder: &Path) -> bool {
    folder
        .file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case("WindowsApps"))
}

#[cfg(unix)]
fn is_program(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata()
        .is_ok_and(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn is_program(path: &Path) -> bool {
    path.is_file()
}
