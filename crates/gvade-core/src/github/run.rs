//! Running `gh`: a child process with no stdin, no prompt, no colour and no update notice, a time limit and a cancel,
//! whose failures are read into [`GhError`]. Calls block: run them off the UI thread, or with [`Gh::start`].

use std::env;
use std::error::Error;
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use regex::Regex;

use super::{Repo, redact};
use crate::job::platform;

/// How long a call may run.
pub const TIME_LIMIT: Duration = Duration::from_secs(30);

/// How many of the last lines an unclassified failure keeps.
const OTHER_LINES: usize = 5;

const TICK: Duration = Duration::from_millis(20);

/// How long the output of an exited call is still read: a process it left behind may hold the pipe open.
const DRAIN_GRACE: Duration = Duration::from_secs(1);

/// What `gh` is run with, whatever the person's own settings.
pub const ENV: [(&str, &str); 4] = [
    ("GH_PROMPT_DISABLED", "1"),
    ("NO_COLOR", "1"),
    ("CLICOLOR", "0"),
    ("GH_NO_UPDATE_NOTIFIER", "1"),
];

/// Why a call of `gh` gave no answer. No text in it holds a token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GhError {
    /// `gh` is not on `PATH`.
    NotInstalled,
    /// `gh` does not know a flag or JSON field the call uses: it is too old.
    TooOld(String),
    NotSignedIn,
    NoPermissionOrNotFound,
    RateLimited,
    NoNetwork,
    /// The call ran past its limit and was killed.
    TimedOut,
    /// The call was cancelled.
    Cancelled,
    /// The arguments ask for a token, which the ADE never reads (ADR 0008): nothing was run.
    Refused(String),
    /// `gh` could not be started.
    Spawn(String),
    /// Any other failure: the last lines of what `gh` wrote.
    Other(Vec<String>),
}

impl fmt::Display for GhError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotInstalled => write!(f, "the GitHub CLI (`gh`) is not installed"),
            Self::TooOld(what) => {
                write!(f, "`gh` is too old: it does not know `{what}`; update it")
            }
            Self::NotSignedIn => write!(f, "not signed in to GitHub"),
            Self::NoPermissionOrNotFound => {
                write!(
                    f,
                    "GitHub says the repo or item is not there, or you may not see it"
                )
            }
            Self::RateLimited => write!(f, "GitHub's rate limit was reached; try again later"),
            Self::NoNetwork => write!(f, "GitHub cannot be reached: check the network"),
            Self::TimedOut => write!(f, "`gh` took too long and was stopped"),
            Self::Cancelled => write!(f, "cancelled"),
            Self::Refused(what) => write!(f, "refused: `{what}` would hand the ADE a token"),
            Self::Spawn(reason) => write!(f, "could not start `gh`: {reason}"),
            Self::Other(lines) => write!(f, "`gh` failed: {}", lines.join(" / ")),
        }
    }
}

impl Error for GhError {}

/// What a successful call wrote to its standard output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GhOutput {
    pub stdout: String,
}

/// Ends a call: dropping it does not, clones share it.
#[derive(Debug, Clone, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    pub fn new() -> Self {
        Self::default()
    }

    /// Kills the call's process and what it started; the call returns [`GhError::Cancelled`].
    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    pub(super) fn cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

/// A `gh` to run.
#[derive(Debug, Clone)]
pub struct Gh {
    program: PathBuf,
    timeout: Duration,
    env: Vec<(OsString, OsString)>,
}

impl Gh {
    /// The `gh` on `PATH`.
    pub fn find() -> Result<Self, GhError> {
        Self::find_in(&env::var_os("PATH").unwrap_or_default())
    }

    /// The `gh` in the folders of `path`, separated as `PATH` is.
    pub fn find_in(path: &OsStr) -> Result<Self, GhError> {
        let names: &[&str] = if cfg!(windows) {
            &["gh.exe", "gh.cmd"]
        } else {
            &["gh"]
        };
        env::split_paths(path)
            .flat_map(|dir| names.iter().map(move |name| dir.join(name)))
            .find(|candidate| candidate.is_file())
            .map(Self::with_program)
            .ok_or(GhError::NotInstalled)
    }

    /// This program as `gh`.
    pub fn with_program(program: impl Into<PathBuf>) -> Self {
        Self {
            program: program.into(),
            timeout: TIME_LIMIT,
            env: Vec::new(),
        }
    }

    /// The limit of a call, [`TIME_LIMIT`] by default.
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// One more variable in the child's environment, after the fixed ones.
    pub fn with_env(mut self, name: impl Into<OsString>, value: impl Into<OsString>) -> Self {
        self.env.push((name.into(), value.into()));
        self
    }

    pub fn program(&self) -> &Path {
        &self.program
    }

    /// The command for `gh args` as every call runs it: fixed environment, no stdin, piped output. Refuses the
    /// arguments that ask for a token.
    pub(super) fn command(&self, repo: Option<&Repo>, args: &[&str]) -> Result<Command, GhError> {
        refuse_token(args)?;
        let mut command = Command::new(&self.program);
        command.args(args);
        if let Some(repo) = repo {
            command.arg("-R").arg(repo.to_string());
        }
        for (name, value) in ENV {
            command.env(name, value);
        }
        command
            .env_remove("CLICOLOR_FORCE")
            .env_remove("GH_FORCE_TTY");
        for (name, value) in &self.env {
            command.env(name, value);
        }
        // Only github.com is supported: a person's `GH_HOST` must not redirect `-R` or `gh api`.
        command.env("GH_HOST", "github.com");
        command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        Ok(command)
    }

    /// Runs `gh args`, with `-R owner/name` added when `repo` is given (not for subcommands without `-R`, like
    /// `gh api`). Blocks until it ends, `cancel` is used or the limit passes.
    pub fn run(
        &self,
        repo: Option<&Repo>,
        args: &[&str],
        cancel: &Cancel,
    ) -> Result<GhOutput, GhError> {
        let mut command = self.command(repo, args)?;
        let (mut child, group) = platform::spawn(&mut command).map_err(|error| {
            if error.kind() == io::ErrorKind::NotFound {
                GhError::NotInstalled
            } else {
                GhError::Spawn(redact(&error.to_string()))
            }
        })?;
        drop(command);
        let stdout = collect(child.stdout.take());
        let stderr = collect(child.stderr.take());
        let started = Instant::now();
        let mut end = None;
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break Some(status),
                Ok(None) => {}
                Err(_) => break None,
            }
            if cancel.cancelled() {
                end = Some(GhError::Cancelled);
            } else if started.elapsed() >= self.timeout {
                end = Some(GhError::TimedOut);
            }
            if end.is_some() {
                group.kill();
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            thread::sleep(TICK);
        };
        // What it left behind may hold the pipes.
        group.kill();
        let stdout = stdout.finish();
        let stderr = stderr.finish();
        if let Some(error) = end {
            return Err(error);
        }
        match status {
            Some(status) if status.success() => Ok(GhOutput {
                stdout: redact(&stdout),
            }),
            status => Err(classify(
                status.and_then(|status| status.code()),
                &stderr,
                &stdout,
            )),
        }
    }

    /// Runs the call on a thread of its own and hands its result to `done` there. The returned [`Cancel`] ends it.
    pub fn start(
        &self,
        repo: Option<Repo>,
        args: Vec<String>,
        done: impl FnOnce(Result<GhOutput, GhError>) + Send + 'static,
    ) -> Cancel {
        let cancel = Cancel::new();
        let (gh, token) = (self.clone(), cancel.clone());
        thread::spawn(move || {
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            done(gh.run(repo.as_ref(), &args, &token));
        });
        cancel
    }
}

/// Errors for `gh auth token`, `--show-token` and `gh auth status -t`: the ADE never reads a token.
fn refuse_token(args: &[&str]) -> Result<(), GhError> {
    let auth = args.first() == Some(&"auth");
    let asks = (auth && args.get(1) == Some(&"token"))
        || args.iter().any(|arg| {
            arg.starts_with("--show-token")
                || (auth && arg.starts_with('-') && !arg.starts_with("--") && arg.contains('t'))
        });
    if asks {
        return Err(GhError::Refused(args.join(" ")));
    }
    Ok(())
}

/// A pipe read on a thread to its end.
struct Collected(Arc<Mutex<Vec<u8>>>, thread::JoinHandle<()>);

fn collect(pipe: Option<impl Read + Send + 'static>) -> Collected {
    let bytes = Arc::new(Mutex::new(Vec::new()));
    let sink = bytes.clone();
    let reader = thread::spawn(move || {
        let Some(mut pipe) = pipe else { return };
        let mut buffer = [0; 4096];
        while let Ok(read) = pipe.read(&mut buffer) {
            if read == 0 {
                break;
            }
            sink.lock()
                .unwrap_or_else(|e| e.into_inner())
                .extend_from_slice(&buffer[..read]);
        }
    });
    Collected(bytes, reader)
}

impl Collected {
    /// The text read once the pipe ends, or after a grace when something still holds it open.
    fn finish(self) -> String {
        let deadline = Instant::now() + DRAIN_GRACE;
        while !self.1.is_finished() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(5));
        }
        let bytes = self.0.lock().unwrap_or_else(|e| e.into_inner());
        String::from_utf8_lossy(&bytes).into_owned()
    }
}

/// Reads a failed call: its exit code (`gh` exits 4 when it needs a login) and what it wrote.
pub fn classify(code: Option<i32>, stderr: &str, stdout: &str) -> GhError {
    static UNKNOWN: OnceLock<Regex> = OnceLock::new();
    let unknown = UNKNOWN.get_or_init(|| {
        Regex::new(r#"(?i)unknown (?:json field: "([^"]+)"|flag: (\S+)|shorthand flag: '(.)')"#)
            .expect("a valid pattern")
    });
    let text = format!("{stderr}\n{stdout}").to_lowercase();
    let has = |needles: &[&str]| needles.iter().any(|needle| text.contains(needle));
    if has(&["rate limit", "http 429", "secondary rate"]) {
        GhError::RateLimited
    } else if code == Some(4)
        || has(&[
            "gh auth login",
            "not logged in",
            "requires authentication",
            "authentication required",
            "http 401",
            "bad credentials",
        ])
    {
        GhError::NotSignedIn
    } else if has(&[
        "error connecting to",
        "no such host",
        "could not resolve host",
        "network is unreachable",
        "dial tcp",
        "connection refused",
        "i/o timeout",
    ]) {
        GhError::NoNetwork
    } else if let Some(found) = unknown.captures(&format!("{stderr}\n{stdout}")) {
        let what = (1..=3)
            .find_map(|i| found.get(i))
            .map_or("", |m| m.as_str());
        GhError::TooOld(redact(what))
    } else if has(&[
        "http 404",
        "http 403",
        "not found",
        "could not resolve to a",
        "must have push access",
        "resource not accessible",
    ]) {
        GhError::NoPermissionOrNotFound
    } else {
        let lines: Vec<String> = redact(if stderr.trim().is_empty() {
            stdout
        } else {
            stderr
        })
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(str::to_string)
        .collect();
        let skip = lines.len().saturating_sub(OTHER_LINES);
        GhError::Other(lines[skip..].to_vec())
    }
}
