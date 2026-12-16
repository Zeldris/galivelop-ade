//! CI status of the last pushed commit of a branch (Q-316): green, red, pending, none or unknown with the reason.
//! In a trusted workflow repo the verdict is `ci-status.py --json`'s ([`CiScript`]); elsewhere it comes from GitHub's
//! check runs and commit statuses, read through `gh api`. A failure to read is never green and never "no CI".
//! Calls block: run them off the UI thread.

use std::ffi::OsString;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use serde::Deserialize;

use super::pulls::CheckState;
use super::{Cancel, Gh, Repo, redact};

/// How long `ci-status.py` may run.
pub const SCRIPT_LIMIT: Duration = Duration::from_secs(60);

/// What the CI of a commit says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CiVerdict {
    Green,
    Red,
    Pending,
    /// The commit has no check and no status at all.
    None,
    /// It could not be told, for this reason.
    Unknown(String),
}

/// One check or commit status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CiCheck {
    pub name: String,
    pub state: CheckState,
    pub url: Option<String>,
    /// `ciIgnore` leaves it out of the verdict (workflow path only).
    pub ignored: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CiStatus {
    pub verdict: CiVerdict,
    pub checks: Vec<CiCheck>,
}

impl CiStatus {
    fn unknown(reason: impl Into<String>) -> Self {
        Self {
            verdict: CiVerdict::Unknown(redact(&reason.into())),
            checks: Vec::new(),
        }
    }
}

/// How to run `ci-status.py`: `program` with `args` first (the script's path, for `python3`), then the flags.
#[derive(Debug, Clone)]
pub struct CiScript {
    program: PathBuf,
    args: Vec<OsString>,
    env: Vec<(OsString, OsString)>,
    limit: Duration,
}

impl CiScript {
    pub fn new(program: impl Into<PathBuf>, args: Vec<OsString>) -> Self {
        Self {
            program: program.into(),
            args,
            env: Vec::new(),
            limit: SCRIPT_LIMIT,
        }
    }

    /// Another time limit than [`SCRIPT_LIMIT`].
    pub fn with_limit(mut self, limit: Duration) -> Self {
        self.limit = limit;
        self
    }

    pub fn with_env(mut self, name: impl Into<OsString>, value: impl Into<OsString>) -> Self {
        self.env.push((name.into(), value.into()));
        self
    }

    /// The report of `ci-status.py --json`, whatever its exit code (1 is "not green" and still prints it).
    fn run(&self, repo: &Repo, sha: &str, root: &Path, cancel: &Cancel) -> Result<String, String> {
        let mut command = Command::new(&self.program);
        command
            .args(&self.args)
            .args(["--json", "--repo"])
            .arg(repo.to_string())
            .args(["--sha", sha, "--root"])
            .arg(root)
            .envs(self.env.iter().map(|(k, v)| (k, v)))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let (mut child, group) = crate::job::platform::spawn(&mut command)
            .map_err(|error| format!("could not start ci-status.py: {error}"))?;
        drop(command);
        let mut out = child.stdout.take().expect("piped");
        let mut err = child.stderr.take().expect("piped");
        let (send, recv) = mpsc::channel();
        let sender = send.clone();
        thread::spawn(move || {
            let mut text = String::new();
            let _ = out.read_to_string(&mut text);
            let _ = sender.send((true, text));
        });
        thread::spawn(move || {
            let mut text = String::new();
            let _ = err.read_to_string(&mut text);
            let _ = send.send((false, text));
        });
        let started = Instant::now();
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => {}
                Err(error) => return Err(format!("ci-status.py: {error}")),
            }
            if cancel.cancelled() || started.elapsed() >= self.limit {
                group.kill();
                let _ = child.kill();
                let _ = child.wait();
                return Err(if cancel.cancelled() {
                    "cancelled".into()
                } else {
                    "ci-status.py took too long and was stopped".into()
                });
            }
            thread::sleep(Duration::from_millis(20));
        };
        // What it left behind may hold the pipes.
        group.kill();
        let (mut stdout, mut stderr) = (String::new(), String::new());
        for _ in 0..2 {
            match recv.recv_timeout(Duration::from_secs(1)) {
                Ok((true, text)) => stdout = text,
                Ok((false, text)) => stderr = text,
                Err(_) => break,
            }
        }
        match status.code() {
            Some(0..=2) if !stdout.trim().is_empty() => Ok(stdout),
            code => Err(format!(
                "ci-status.py failed ({}): {}",
                code.map_or("killed".to_string(), |c| format!("exit {c}")),
                stderr.lines().last().unwrap_or("no output")
            )),
        }
    }
}

#[derive(Deserialize)]
struct Report {
    state: String,
    #[serde(default)]
    problems: Vec<String>,
    #[serde(default)]
    ignored: Vec<String>,
    error: Option<String>,
}

/// The CI status of `sha`, the last pushed commit (`None`: not pushed, nothing is called). With `script` (only for a
/// trusted workflow repo, which the caller decides) the verdict is the script's and its ignored checks are marked.
pub fn ci_status(
    gh: &Gh,
    script: Option<&CiScript>,
    repo: &Repo,
    root: &Path,
    sha: Option<&str>,
    cancel: &Cancel,
) -> CiStatus {
    let Some(sha) = sha else {
        return CiStatus::unknown("the commit is not pushed");
    };
    let Some(script) = script else {
        return match github_checks(gh, repo, sha, cancel) {
            Ok(checks) => CiStatus {
                verdict: verdict_of(&checks),
                checks,
            },
            Err(reason) => CiStatus::unknown(reason),
        };
    };
    let report: Result<Report, String> = script.run(repo, sha, root, cancel).and_then(|text| {
        serde_json::from_str(&text)
            .map_err(|error| format!("ci-status.py gave unreadable JSON: {error}"))
    });
    let report = match report {
        Ok(report) => report,
        Err(reason) => return CiStatus::unknown(reason),
    };
    let verdict = match report.state.as_str() {
        "green" => CiVerdict::Green,
        "red" => CiVerdict::Red,
        "pending" => CiVerdict::Pending,
        "none" => CiVerdict::None,
        _ => CiVerdict::Unknown(redact(
            &report
                .error
                .unwrap_or_else(|| format!("ci-status.py said `{}`", report.state)),
        )),
    };
    // The links come from GitHub when it can be read; the verdict stays the script's either way.
    let mut checks = match github_checks(gh, repo, sha, cancel) {
        Ok(checks) => checks,
        Err(_) => {
            let mut named: Vec<CiCheck> = report
                .problems
                .iter()
                .map(|line| CiCheck {
                    name: line.split(':').next().unwrap_or(line).trim().to_string(),
                    state: CheckState::Failed,
                    url: None,
                    ignored: false,
                })
                .collect();
            named.extend(report.ignored.iter().map(|name| CiCheck {
                name: name.clone(),
                state: CheckState::Skipped,
                url: None,
                ignored: true,
            }));
            named
        }
    };
    for check in &mut checks {
        check.ignored = check.ignored || report.ignored.contains(&check.name);
    }
    CiStatus { verdict, checks }
}

#[derive(Deserialize)]
struct RawRuns {
    #[serde(default)]
    check_runs: Vec<RawRun>,
}

#[derive(Deserialize)]
struct RawRun {
    name: Option<String>,
    status: Option<String>,
    conclusion: Option<String>,
    html_url: Option<String>,
}

#[derive(Deserialize)]
struct RawStatuses {
    #[serde(default)]
    statuses: Vec<RawStatus>,
}

#[derive(Deserialize)]
struct RawStatus {
    context: Option<String>,
    state: Option<String>,
    target_url: Option<String>,
}

fn github_checks(gh: &Gh, repo: &Repo, sha: &str, cancel: &Cancel) -> Result<Vec<CiCheck>, String> {
    let base = format!("repos/{repo}/commits/{sha}");
    let read = |tail: &str| {
        gh.run(
            None,
            &["api", &format!("{base}/{tail}?per_page=100")],
            cancel,
        )
        .map(|out| out.stdout)
        .map_err(|error| error.to_string())
    };
    let runs: RawRuns = serde_json::from_str(&read("check-runs")?)
        .map_err(|error| redact(&format!("`gh` gave unreadable check runs: {error}")))?;
    let statuses: RawStatuses = serde_json::from_str(&read("status")?)
        .map_err(|error| redact(&format!("`gh` gave unreadable statuses: {error}")))?;
    let mut checks: Vec<CiCheck> = runs
        .check_runs
        .into_iter()
        .map(|run| CiCheck {
            name: run.name.unwrap_or_default(),
            state: if run.status.as_deref() != Some("completed") {
                CheckState::Pending
            } else {
                match run.conclusion.as_deref() {
                    Some("success") => CheckState::Passed,
                    Some("neutral" | "skipped") => CheckState::Skipped,
                    _ => CheckState::Failed,
                }
            },
            url: run.html_url,
            ignored: false,
        })
        .collect();
    checks.extend(statuses.statuses.into_iter().map(|status| CiCheck {
        name: status.context.unwrap_or_default(),
        state: match status.state.as_deref() {
            Some("success") => CheckState::Passed,
            Some("failure" | "error") => CheckState::Failed,
            _ => CheckState::Pending,
        },
        url: status.target_url,
        ignored: false,
    }));
    Ok(checks)
}

fn verdict_of(checks: &[CiCheck]) -> CiVerdict {
    let counted = || checks.iter().filter(|check| !check.ignored);
    if counted().next().is_none() {
        CiVerdict::None
    } else if counted().any(|check| check.state == CheckState::Failed) {
        CiVerdict::Red
    } else if counted().any(|check| check.state == CheckState::Pending) {
        CiVerdict::Pending
    } else {
        CiVerdict::Green
    }
}
