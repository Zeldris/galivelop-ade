//! Git through the `git` binary, behind the [`Git`] trait (Q-80): no libgit2, no gix.

/// Branches of a workspace: list, switch, create, delete merged.
pub mod branches;
/// The check of a workflow repo, as a job.
pub mod check;
/// Refusing what would rewrite the hooks or the workflow's files before running them.
mod incoming;
/// Aborting a merge in progress and undoing the ADE's last one, as jobs.
pub mod merge;
/// Environment of fetch and push, and reading their authentication failures.
pub mod network;
/// Push and push as WIP, as jobs.
pub mod push;
/// Merging an ended agent session into its base branch, as a job.
pub mod session_merge;
/// Status of a checkout: branch, upstream, changed paths, merge in progress.
pub mod status;
/// Fetch and bringing in the upstream or the protected branch, as jobs.
pub mod sync;

use std::collections::BTreeSet;
use std::error::Error;
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Where `HEAD` points.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Head {
    /// A branch, by its name without `refs/heads/`; it may not have commits yet.
    Branch(String),
    /// A detached `HEAD`, by the short sha of its commit.
    Detached(String),
}

/// Whether the person trusts a workspace (T8). Reading an untrusted one runs none of its code, so there is no default.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trust {
    Trusted,
    Untrusted,
}

/// Why a git question has no answer.
#[derive(Debug)]
pub enum GitError {
    /// The `git` binary does not exist.
    Missing { program: PathBuf },
    /// The `git` binary exists but could not be run.
    Spawn { program: PathBuf, source: io::Error },
    /// The path is not inside a git working tree.
    NotAWorkTree { path: PathBuf },
    /// The path belongs to a bare repository.
    Bare { path: PathBuf },
    /// `git` ran and failed.
    Failed { command: String, stderr: String },
    /// The trust gate did not let the operation through (Q-263): no process was started.
    Untrusted { path: PathBuf, reason: String },
    /// The operation would write files of the trust list's git group, which git or the workflow then run before
    /// anyone reads them (Q-289): no process that changes the checkout was started.
    RunsChanged {
        path: PathBuf,
        operation: String,
        files: Vec<String>,
    },
}

/// At most this many paths are named in [`GitError::RunsChanged`]'s message; the rest are counted.
const NAMED_FILES: usize = 8;

impl fmt::Display for GitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing { program } => write!(
                f,
                "git was not found: could not run `{}`; install git or check the PATH",
                program.display()
            ),
            Self::Spawn { program, source } => {
                write!(f, "could not run `{}`: {source}", program.display())
            }
            Self::NotAWorkTree { path } => {
                write!(f, "`{}` is not inside a git working tree", path.display())
            }
            Self::Bare { path } => write!(
                f,
                "`{}` belongs to a bare repository, which has no working tree",
                path.display()
            ),
            Self::Failed { command, stderr } => write!(f, "`{command}` failed: {stderr}"),
            Self::Untrusted { path, reason } => write!(
                f,
                "not run in `{}`: {reason}; git operations and the check wait until the workspace is trusted",
                path.display()
            ),
            Self::RunsChanged {
                path,
                operation,
                files,
            } => {
                let mut named: Vec<String> = files
                    .iter()
                    .take(NAMED_FILES)
                    .map(|file| format!("`{file}`"))
                    .collect();
                if files.len() > NAMED_FILES {
                    named.push(format!("{} more", files.len() - NAMED_FILES));
                }
                write!(
                    f,
                    "{operation} not run in `{}`: it would change what git or the workflow runs from this checkout \
                     ({}), and git would run it before it could be read; do that {operation} from a terminal",
                    path.display(),
                    named.join(", ")
                )
            }
        }
    }
}

impl Error for GitError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Spawn { source, .. } => Some(source),
            _ => None,
        }
    }
}

/// The questions the ADE asks git.
pub trait Git {
    /// The top level of the working tree holding `path`, a folder or a file.
    fn top_level(&self, path: &Path) -> Result<PathBuf, GitError>;
    /// Whether `path` belongs to a bare repository.
    fn is_bare(&self, path: &Path) -> Result<bool, GitError>;
    /// Whether the working tree at `root` is a linked worktree: its `.git` is a file.
    fn is_linked_worktree(&self, root: &Path) -> bool;
    /// The current branch, or the short sha of a detached `HEAD`.
    fn head(&self, root: &Path) -> Result<Head, GitError>;
    /// The committer time of the commit at `HEAD`; `None` in a repository with no commits yet.
    fn last_commit_time(&self, root: &Path) -> Result<Option<SystemTime>, GitError>;
    /// Tracked files plus untracked files that are not ignored, relative to `root`, as git lists them: a tracked file
    /// deleted but not staged is still there, and a nested repository or submodule is a single entry.
    fn files(&self, root: &Path) -> Result<Vec<PathBuf>, GitError>;
}

/// Variables that would send git to a repository other than the one asked about, as when launched from a hook.
const REDIRECTING_VARIABLES: [&str; 6] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_COMMON_DIR",
    "GIT_INDEX_FILE",
    "GIT_OBJECT_DIRECTORY",
    "GIT_NAMESPACE",
];

/// [`Git`] over a subprocess of the `git` binary.
#[derive(Debug, Clone)]
pub struct GitCli {
    program: PathBuf,
}

impl Default for GitCli {
    fn default() -> Self {
        Self::with_program("git")
    }
}

impl GitCli {
    /// Uses `program` as the `git` binary: a name looked up in `PATH`, or a path.
    pub fn with_program(program: impl Into<PathBuf>) -> Self {
        Self {
            program: program.into(),
        }
    }

    /// A `git` call in `dir` whose answer depends neither on the locale nor on inherited `GIT_*` paths. The user's
    /// configuration still applies (`safe.directory`, global excludes).
    fn command(&self, dir: &Path, args: &[&str]) -> Command {
        let mut command = self.bare_command();
        command
            // Failures are told apart by git's messages.
            .env("LC_ALL", "C")
            // A partial clone fetches missing objects from its remote, through programs its config names
            // (`core.sshCommand`, say): no lazy fetch (git 2.44 and later), and no transport at all for older git.
            // The variable wins over any `protocol.<name>.allow` in the repository's config.
            .env("GIT_NO_LAZY_FETCH", "1")
            .env("GIT_ALLOW_PROTOCOL", "")
            .arg("-C")
            .arg(dir)
            .args(args);
        command
    }

    /// The `git` binary without the inherited `GIT_*` paths and with `core.fsmonitor` off, with a null standard input
    /// and, on Windows, no console window; none of the query-only settings of [`Self::command`].
    fn bare_command(&self) -> Command {
        let mut command = Command::new(&self.program);
        // `core.fsmonitor` names a program, and a config file the tree holds can set it (`include.path`): no call,
        // hooks' included, gets it run. Git hands `-c` to the git calls of hooks, which keeps it off for them too.
        command.args(["-c", "core.fsmonitor=false"]);
        for name in REDIRECTING_VARIABLES {
            command.env_remove(name);
        }
        command.stdin(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // CREATE_NO_WINDOW: a windowed app must not flash a console on every call.
            // brand: allowed, a Windows process creation flag, not a colour
            command.creation_flags(0x0800_0000);
        }
        command
    }

    /// A call that runs the repository's hooks (`git commit`), with `input` on its standard input, whatever its
    /// result. The hooks get the person's own environment, as in a terminal: no forced locale, transports or lazy fetch
    /// (a hook may clone or fetch); only the inherited `GIT_*` paths are removed and `core.fsmonitor` is off.
    pub(crate) fn run_with_hooks(
        &self,
        dir: &Path,
        args: &[&str],
        input: &[u8],
    ) -> Result<Output, GitError> {
        use std::io::Write;
        let mut command = self.bare_command();
        command
            .arg("-C")
            .arg(dir)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let program = self.program.clone();
        let spawn = |source: io::Error| {
            if source.kind() == io::ErrorKind::NotFound {
                GitError::Missing {
                    program: program.clone(),
                }
            } else {
                GitError::Spawn {
                    program: program.clone(),
                    source,
                }
            }
        };
        let mut child = command.spawn().map_err(spawn)?;
        if let Some(mut stdin) = child.stdin.take() {
            // A git that exits early closes the pipe: its own message says why.
            let _ = stdin.write_all(input);
        }
        child.wait_with_output().map_err(spawn)
    }

    /// The `-c` arguments, to go before the subcommand, that keep a call reading the worktree of an untrusted
    /// workspace (`status`, `diff`) from running the filters its own configuration names. Global and system filters
    /// (Git LFS) are the person's own programs and stay. Such a call must also not enter submodules
    /// (`--ignore-submodules=dirty`): their configuration is not looked at here.
    pub(crate) fn without_repo_filters(&self, root: &Path) -> Result<Vec<String>, GitError> {
        let args = [
            "config",
            "-z",
            "--show-scope",
            "--get-regexp",
            r"^filter\..*\.(clean|process|required)$",
        ];
        let output = self.run(root, &args)?;
        match output.status.code() {
            // 1: no key matches.
            Some(0 | 1) => {}
            _ => return Err(Self::rejected(root, &args, &output)),
        }
        let mut names = BTreeSet::new();
        // Each entry is its scope and then `key`, a newline and the value, both ended by a NUL.
        let mut fields = output.stdout.split(|byte| *byte == 0);
        while let (Some(scope), Some(entry)) = (fields.next(), fields.next()) {
            if scope != b"local" && scope != b"worktree" {
                continue;
            }
            let key = entry.split(|byte| *byte == b'\n').next().unwrap_or(entry);
            let name = std::str::from_utf8(key)
                .ok()
                .and_then(|key| key.strip_prefix("filter.")?.rsplit_once('.'))
                .map(|(name, _)| name);
            // `-c` ends the key at the first `=`: such a filter would stay on.
            match name {
                Some(name) if !name.contains('=') => names.insert(name.to_owned()),
                _ => {
                    return Err(GitError::Failed {
                        command: "git config".to_owned(),
                        stderr: format!(
                            "the filter `{}` cannot be turned off",
                            String::from_utf8_lossy(key)
                        ),
                    });
                }
            };
        }
        Ok(names
            .iter()
            .flat_map(|name| {
                ["clean=", "process=", "required=false"]
                    .map(|set| ["-c".to_owned(), format!("filter.{name}.{set}")])
            })
            .flatten()
            .collect())
    }

    /// Where the working tree at `root` keeps `name` inside its git directory (`rev-parse --git-path`).
    pub(crate) fn git_path(&self, root: &Path, name: &str) -> Result<PathBuf, GitError> {
        let output = self.read(root, &["rev-parse", "--git-path", name])?;
        // Git answers relative to the folder it was asked in, or with an absolute path.
        Ok(root.join(path_from(line(&output))))
    }

    pub(crate) fn run(&self, dir: &Path, args: &[&str]) -> Result<Output, GitError> {
        self.command(dir, args).output().map_err(|source| {
            let program = self.program.clone();
            // The folder goes through `-C`, so "not found" can only be about the program.
            if source.kind() == io::ErrorKind::NotFound {
                GitError::Missing { program }
            } else {
                GitError::Spawn { program, source }
            }
        })
    }

    /// The standard output of a call that must succeed.
    pub(crate) fn read(&self, dir: &Path, args: &[&str]) -> Result<Vec<u8>, GitError> {
        let output = self.run(dir, args)?;
        if output.status.success() {
            Ok(output.stdout)
        } else {
            Err(Self::rejected(dir, args, &output))
        }
    }

    /// A call that must succeed, with explicit environment variables for this one call (`GIT_INDEX_FILE`, say; the
    /// default stays stripped) and `input` on its standard input.
    pub(crate) fn read_with(
        &self,
        dir: &Path,
        args: &[&str],
        env: &[(&str, &Path)],
        input: &[u8],
    ) -> Result<Vec<u8>, GitError> {
        use std::io::Write;
        let mut command = self.command(dir, args);
        for (name, value) in env {
            command.env(name, value);
        }
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let program = self.program.clone();
        let spawn = |source: io::Error| {
            if source.kind() == io::ErrorKind::NotFound {
                GitError::Missing {
                    program: program.clone(),
                }
            } else {
                GitError::Spawn {
                    program: program.clone(),
                    source,
                }
            }
        };
        let mut child = command.spawn().map_err(spawn)?;
        if let Some(mut stdin) = child.stdin.take() {
            // A git that exits early closes the pipe: its own message says why.
            let _ = stdin.write_all(input);
        }
        let output = child.wait_with_output().map_err(spawn)?;
        if output.status.success() {
            Ok(output.stdout)
        } else {
            Err(Self::rejected(dir, args, &output))
        }
    }

    pub(crate) fn rejected(dir: &Path, args: &[&str], output: &Output) -> GitError {
        let stderr = String::from_utf8_lossy(&output.stderr);
        Self::failure(dir, format!("git {}", args.join(" ")), &stderr)
    }

    fn failure(dir: &Path, command: String, stderr: &str) -> GitError {
        let path = dir.to_path_buf();
        if stderr.contains("not a git repository") || stderr.contains("must be run in a work tree")
        {
            GitError::NotAWorkTree { path }
        } else if stderr.contains("cannot use bare repository") {
            GitError::Bare { path }
        } else {
            GitError::Failed {
                command,
                stderr: stderr.trim().to_owned(),
            }
        }
    }
}

/// The folder `git` is run in to ask about `path`.
fn folder_of(path: &Path) -> &Path {
    if !path.is_file() {
        return path;
    }
    match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    }
}

/// A single-line answer without its line ending; other spaces belong to the answer.
pub(crate) fn line(output: &[u8]) -> &[u8] {
    let output = output.strip_suffix(b"\n").unwrap_or(output);
    output.strip_suffix(b"\r").unwrap_or(output)
}

/// A path as git prints it: raw bytes on Unix.
#[cfg(unix)]
pub(crate) fn path_from(bytes: &[u8]) -> PathBuf {
    use std::os::unix::ffi::OsStrExt;
    PathBuf::from(std::ffi::OsStr::from_bytes(bytes))
}

/// A path as git prints it: UTF-8 on Windows.
#[cfg(not(unix))]
pub(crate) fn path_from(bytes: &[u8]) -> PathBuf {
    PathBuf::from(String::from_utf8_lossy(bytes).into_owned())
}

impl Git for GitCli {
    fn top_level(&self, path: &Path) -> Result<PathBuf, GitError> {
        let dir = folder_of(path);
        if self.is_bare(dir)? {
            return Err(GitError::Bare {
                path: path.to_path_buf(),
            });
        }
        let output = self.read(dir, &["rev-parse", "--show-toplevel"])?;
        // Rebuilt from its components, so that Windows gets its own separators.
        Ok(path_from(line(&output)).components().collect())
    }

    fn is_bare(&self, path: &Path) -> Result<bool, GitError> {
        let output = self.read(folder_of(path), &["rev-parse", "--is-bare-repository"])?;
        Ok(line(&output) == b"true")
    }

    fn is_linked_worktree(&self, root: &Path) -> bool {
        root.join(".git").is_file()
    }

    fn head(&self, root: &Path) -> Result<Head, GitError> {
        // The full ref: `--short` would answer `heads/x` when a tag is also called `x`.
        let args = ["symbolic-ref", "--quiet", "HEAD"];
        let output = self.run(root, &args)?;
        match output.status.code() {
            Some(0) => {
                let name = String::from_utf8_lossy(line(&output.stdout));
                let branch = name.strip_prefix("refs/heads/").unwrap_or(&name);
                Ok(Head::Branch(branch.to_owned()))
            }
            // With `--quiet`, 1 means that `HEAD` is not symbolic.
            Some(1) => {
                let sha = self.read(root, &["rev-parse", "--short=7", "--verify", "HEAD"])?;
                Ok(Head::Detached(
                    String::from_utf8_lossy(line(&sha)).into_owned(),
                ))
            }
            _ => Err(Self::rejected(root, &args, &output)),
        }
    }

    fn last_commit_time(&self, root: &Path) -> Result<Option<SystemTime>, GitError> {
        let args = ["rev-parse", "--quiet", "--verify", "HEAD"];
        let output = self.run(root, &args)?;
        match output.status.code() {
            Some(0) => {}
            // With `--quiet`, 1 means that there is no such commit.
            Some(1) => return Ok(None),
            _ => return Err(Self::rejected(root, &args, &output)),
        }
        // A signature check would print its report along with the time.
        let args = [
            "log",
            "-1",
            "--no-show-signature",
            "--format=%ct",
            "HEAD",
            "--",
        ];
        let output = self.read(root, &args)?;
        let text = String::from_utf8_lossy(line(&output));
        commit_time(&text)
            .map(Some)
            .ok_or_else(|| GitError::Failed {
                command: format!("git {}", args.join(" ")),
                stderr: format!("not a commit time: {text}"),
            })
    }

    fn files(&self, root: &Path) -> Result<Vec<PathBuf>, GitError> {
        let output = self.read(
            root,
            &[
                "ls-files",
                "--cached",
                "--others",
                "--exclude-standard",
                "-z",
            ],
        )?;
        let mut files: Vec<PathBuf> = output
            .split(|byte| *byte == 0)
            .filter(|name| !name.is_empty())
            .map(path_from)
            .collect();
        // A file in conflict is listed once per stage, one after another.
        files.dedup();
        Ok(files)
    }
}

/// The time `%ct` prints: seconds since the Unix epoch. `None` when it is not a number or past what the clock holds.
fn commit_time(text: &str) -> Option<SystemTime> {
    let seconds = text.parse().ok()?;
    UNIX_EPOCH.checked_add(Duration::from_secs(seconds))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsStr;

    fn built() -> Command {
        GitCli::default().command(Path::new("somewhere"), &["rev-parse"])
    }

    #[test]
    fn command_forces_the_c_locale_so_messages_can_be_parsed() {
        let command = built();
        let lc_all = command.get_envs().find(|(key, _)| *key == "LC_ALL");
        assert_eq!(lc_all, Some((OsStr::new("LC_ALL"), Some(OsStr::new("C")))));
    }

    #[test]
    fn command_drops_the_variables_that_point_git_at_another_repository() {
        let command = built();
        for name in [
            "GIT_DIR",
            "GIT_WORK_TREE",
            "GIT_COMMON_DIR",
            "GIT_INDEX_FILE",
        ] {
            assert!(
                command
                    .get_envs()
                    .any(|(key, value)| key == name && value.is_none()),
                "{name} is inherited"
            );
        }
    }

    #[test]
    fn command_disables_the_fsmonitor_program_of_the_opened_repository() {
        let command = built();
        let args: Vec<_> = command.get_args().collect();
        assert!(
            args.windows(2)
                .any(|pair| pair[0] == "-c" && pair[1] == "core.fsmonitor=false"),
            "{args:?}"
        );
    }

    #[test]
    fn command_turns_off_fetching_from_the_opened_repository_remotes() {
        let command = built();
        for (name, value) in [("GIT_NO_LAZY_FETCH", "1"), ("GIT_ALLOW_PROTOCOL", "")] {
            assert!(
                command
                    .get_envs()
                    .any(|(key, set)| key == name && set == Some(OsStr::new(value))),
                "{name} is not {value:?}"
            );
        }
    }

    #[test]
    fn a_bare_repository_refused_by_the_user_config_is_still_reported_as_bare() {
        let stderr =
            "fatal: cannot use bare repository '/r.git' (safe.bareRepository is 'explicit')";
        let error = GitCli::failure(Path::new("/r.git"), "git rev-parse".into(), stderr);
        assert!(matches!(error, GitError::Bare { .. }), "{error:?}");
    }

    #[test]
    fn a_commit_time_past_what_the_clock_holds_is_refused_without_a_panic() {
        assert_eq!(commit_time("9223372036854775808"), None);
        assert_eq!(commit_time("soon"), None);
        assert_eq!(commit_time("1"), Some(UNIX_EPOCH + Duration::from_secs(1)));
    }

    #[test]
    fn another_failure_keeps_what_git_said() {
        let stderr = "fatal: detected dubious ownership in repository at '/r'";
        let error = GitCli::failure(Path::new("/r"), "git rev-parse".into(), stderr);
        assert!(matches!(error, GitError::Failed { .. }), "{error:?}");
        assert!(error.to_string().contains("dubious ownership"), "{error}");
    }
}
