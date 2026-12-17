//! Signing in: who `gh` is signed in as and where its token lives, and `gh auth login --web` as a cancellable child
//! that hands back its one-time code as soon as it prints it. The ADE never reads the token (ADR 0008): only
//! `gh auth status --json hosts`, whose fields used here hold none.

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;
use std::io::Read;
use std::process::Child;
use std::sync::OnceLock;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use regex::Regex;
use serde::Deserialize;

use super::run::classify;
use super::{Cancel, Gh, GhError, redact};
use crate::job::platform;

/// The only host the login is for (Q-307).
pub const HOST: &str = "github.com";

/// How long the person has to finish the login in the browser.
pub const LOGIN_LIMIT: Duration = Duration::from_secs(10 * 60);

const TICK: Duration = Duration::from_millis(20);

/// How long the output of an exited login is still read.
const DRAIN_GRACE: Duration = Duration::from_secs(1);

/// Where `gh` keeps the token it uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenSource {
    /// The system's keyring.
    Keyring,
    /// `hosts.yml`, a plain file: the dialog warns about it.
    PlainFile,
    /// An environment variable, by name.
    Environment(String),
    Other(String),
}

/// Who is signed in to github.com.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    pub login: String,
    pub host: String,
    pub source: TokenSource,
}

/// The answer of `gh auth status`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthStatus {
    SignedOut,
    SignedIn(Account),
}

#[derive(Deserialize)]
struct StatusJson {
    #[serde(default)]
    hosts: BTreeMap<String, Vec<Entry>>,
}

/// The fields read: `gh` may add others, a token among them, which are never looked at.
#[derive(Deserialize)]
struct Entry {
    #[serde(default)]
    state: String,
    #[serde(default)]
    active: bool,
    #[serde(default)]
    login: String,
    #[serde(default, rename = "tokenSource")]
    token_source: String,
}

fn source_of(name: &str) -> TokenSource {
    match name {
        "keyring" => TokenSource::Keyring,
        "oauth_token" | "hosts.yml" | "file" => TokenSource::PlainFile,
        env if env.chars().all(|c| c.is_ascii_uppercase() || c == '_') && !env.is_empty() => {
            TokenSource::Environment(env.to_string())
        }
        other => TokenSource::Other(redact(other)),
    }
}

/// Reads the text `gh auth status --json hosts` wrote.
pub fn parse_status(text: &str) -> Result<AuthStatus, GhError> {
    let json: StatusJson = serde_json::from_str(text)
        .map_err(|_| GhError::Other(vec!["`gh auth status` gave an unreadable answer".into()]))?;
    let entries = json.hosts.get(HOST).map(Vec::as_slice).unwrap_or_default();
    let signed = entries
        .iter()
        .filter(|entry| entry.state == "success" && !entry.login.is_empty())
        .max_by_key(|entry| entry.active);
    Ok(match signed {
        Some(entry) => AuthStatus::SignedIn(Account {
            login: redact(&entry.login),
            host: HOST.to_string(),
            source: source_of(&entry.token_source),
        }),
        None => AuthStatus::SignedOut,
    })
}

/// Who is signed in to github.com. Not being signed in is an answer, not an error.
pub fn auth_status(gh: &Gh, cancel: &Cancel) -> Result<AuthStatus, GhError> {
    match gh.run(
        None,
        &["auth", "status", "--hostname", HOST, "--json", "hosts"],
        cancel,
    ) {
        Ok(output) => parse_status(&output.stdout),
        Err(GhError::NotSignedIn) => Ok(AuthStatus::SignedOut),
        Err(error) => Err(error),
    }
}

/// Why a login did not end as asked. No text in it holds a token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoginError {
    /// `gh auth login` failed, was cancelled or ran out of time.
    Login(GhError),
    /// The login worked but `gh auth setup-git` did not: the person is signed in, git does not use it yet.
    SetupGit(GhError),
}

impl fmt::Display for LoginError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Login(error) => write!(f, "login failed: {error}"),
            Self::SetupGit(error) => {
                write!(f, "signed in, but git could not be set up with it: {error}")
            }
        }
    }
}

impl Error for LoginError {}

/// The one-time code in what `gh` printed: `! First copy your one-time code: ABCD-1234`.
pub fn find_code(text: &str) -> Option<String> {
    static CODE: OnceLock<Regex> = OnceLock::new();
    let code = CODE.get_or_init(|| {
        Regex::new(r"(?i)one-time code:\s*([A-Z0-9]{4}-[A-Z0-9]{4})\b").expect("a valid pattern")
    });
    code.captures(text).map(|found| found[1].to_string())
}

/// `gh auth login --web` for github.com over HTTPS. `on_code` gets the one-time code the moment `gh` prints it,
/// on the calling thread; the call then blocks until the login ends, `cancel` is used or [`LOGIN_LIMIT`] passes.
/// With `git_option`, success is followed by `gh auth setup-git --hostname github.com`, whose failure comes back as
/// [`LoginError::SetupGit`].
pub fn login_web(
    gh: &Gh,
    git_option: bool,
    cancel: &Cancel,
    on_code: &mut dyn FnMut(&str),
) -> Result<(), LoginError> {
    run_login(gh, cancel, on_code).map_err(LoginError::Login)?;
    if git_option {
        gh.run(None, &["auth", "setup-git", "--hostname", HOST], cancel)
            .map_err(LoginError::SetupGit)?;
    }
    Ok(())
}

fn pump(pipe: Option<impl Read + Send + 'static>, tx: mpsc::Sender<(bool, String)>, is_err: bool) {
    thread::spawn(move || {
        let Some(mut pipe) = pipe else { return };
        let mut buffer = [0; 1024];
        while let Ok(read) = pipe.read(&mut buffer) {
            if read == 0 {
                break;
            }
            let text = String::from_utf8_lossy(&buffer[..read]).into_owned();
            if tx.send((is_err, text)).is_err() {
                break;
            }
        }
    });
}

fn run_login(gh: &Gh, cancel: &Cancel, on_code: &mut dyn FnMut(&str)) -> Result<(), GhError> {
    let args = [
        "auth",
        "login",
        "--web",
        "--hostname",
        HOST,
        "--git-protocol",
        "https",
        "--skip-ssh-key",
    ];
    let mut command = gh.command(None, &args)?;
    let (mut child, group) = platform::spawn(&mut command).map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            GhError::NotInstalled
        } else {
            GhError::Spawn(redact(&error.to_string()))
        }
    })?;
    drop(command);
    let (tx, rx) = mpsc::channel();
    pump(child.stdout.take(), tx.clone(), false);
    pump(child.stderr.take(), tx, true);
    let (mut seen, mut stdout, mut stderr) = (String::new(), String::new(), String::new());
    let mut given = false;
    let started = Instant::now();
    let mut take = |(is_err, text): (bool, String), on_code: &mut dyn FnMut(&str)| {
        seen.push_str(&text);
        if is_err { &mut stderr } else { &mut stdout }.push_str(&text);
        if !given && let Some(code) = find_code(&seen) {
            given = true;
            on_code(&code);
        }
    };
    let (status, end) = loop {
        match rx.recv_timeout(TICK) {
            Ok(chunk) => take(chunk, on_code),
            Err(RecvTimeoutError::Timeout) => {}
            // Both pipes closed: a closed channel returns at once, so wait here instead of spinning.
            Err(RecvTimeoutError::Disconnected) => thread::sleep(TICK),
        }
        match child.try_wait() {
            Ok(Some(status)) => break (Some(status), None),
            Ok(None) => {}
            Err(_) => break (None, None),
        }
        let end = if cancel.cancelled() {
            Some(GhError::Cancelled)
        } else if started.elapsed() >= LOGIN_LIMIT {
            Some(GhError::TimedOut)
        } else {
            None
        };
        if end.is_some() {
            break (None, end);
        }
    };
    kill(&mut child, &group);
    if let Some(error) = end {
        return Err(error);
    }
    // What was written just before it exited.
    let deadline = Instant::now() + DRAIN_GRACE;
    while let Some(left) = deadline.checked_duration_since(Instant::now()) {
        match rx.recv_timeout(left) {
            Ok(chunk) => take(chunk, on_code),
            Err(_) => break,
        }
    }
    match status {
        Some(status) if status.success() => Ok(()),
        status => Err(classify(
            status.and_then(|status| status.code()),
            &stderr,
            &stdout,
        )),
    }
}

fn kill(child: &mut Child, group: &platform::Group) {
    group.kill();
    let _ = child.kill();
    let _ = child.wait();
}
