//! What the interface knows of GitHub (T12 B1): who is signed in, the open pull requests, the branch's own pull
//! request and the CI status of its last pushed commit, per workspace, and the reading of them. The reading is one
//! job off the UI thread that calls `gvade_core::github`; this module holds the state and the rules (which read
//! starts, which answer is dropped, when the CI is read again) and no widget.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime};

use gvade_core::github::pulls::{self, PullFilter, PullRequest};
use gvade_core::github::{
    AuthStatus, Cancel, CiScript, CiStatus, CiVerdict, Gh, Repo, auth_status, ci_status,
    repo_from_origin,
};

/// How often a pending CI is read again, while the window has the focus (Q-317).
pub const PENDING_EVERY: Duration = Duration::from_secs(30);
/// After a push, no CI reported yet still counts as pending for this long (T12 done-when 12).
pub const AFTER_PUSH: Duration = Duration::from_secs(120);
/// The script of the workflow that tells the CI's verdict, from the root of a workflow repo.
pub const CI_SCRIPT: &str = ".claude/gw/scripts/ci-status.py";

/// What one kind of read holds: the last data that was read, when, and why the last attempt failed. A failed read
/// keeps the data it had (T12 done-when 12).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Read<T> {
    pub data: Option<T>,
    pub at: Option<SystemTime>,
    pub error: Option<String>,
}

impl<T> Default for Read<T> {
    fn default() -> Self {
        Self {
            data: None,
            at: None,
            error: None,
        }
    }
}

impl<T> Read<T> {
    pub(crate) fn take(&mut self, answer: Result<T, String>, at: SystemTime) {
        match answer {
            Ok(data) => {
                self.data = Some(data);
                self.at = Some(at);
                self.error = None;
            }
            Err(why) => self.error = Some(why),
        }
    }
}

/// What the header shows of the CI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CiShown {
    /// Nothing was read yet.
    NotRead,
    Passing,
    Failing,
    Pending,
    /// The commit has no check at all.
    NoCi,
    /// It could not be told, for this reason: never green and never "no CI".
    Unknown(String),
}

impl CiShown {
    /// Whether it is read again every [`PENDING_EVERY`].
    pub fn is_pending(&self) -> bool {
        matches!(self, Self::Pending)
    }
}

/// The CI as shown, `since_push` being how long ago this workspace pushed (`None`: it did not in this run).
pub fn ci_shown(ci: Option<&CiStatus>, since_push: Option<Duration>) -> CiShown {
    let recent = since_push.is_some_and(|ago| ago < AFTER_PUSH);
    match ci.map(|ci| &ci.verdict) {
        None => CiShown::NotRead,
        Some(CiVerdict::Green) => CiShown::Passing,
        Some(CiVerdict::Red) => CiShown::Failing,
        Some(CiVerdict::Pending) => CiShown::Pending,
        Some(CiVerdict::None) if recent => CiShown::Pending,
        Some(CiVerdict::None) => CiShown::NoCi,
        Some(CiVerdict::Unknown(why)) => CiShown::Unknown(why.clone()),
    }
}

/// What a read depends on: an answer for another one is not current any more.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Key {
    /// The branch (`None`: a detached `HEAD`).
    pub branch: Option<String>,
    /// The short name of its upstream, when it has one that exists.
    pub upstream: Option<String>,
}

/// What the model knows of a workspace when it asks for a read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inputs {
    pub key: Key,
    /// The person trusts the workspace.
    pub trusted: bool,
    /// The workspace uses Galivelop-workflow.
    pub workflow: bool,
}

/// What a read job does.
#[derive(Debug, Clone)]
pub struct ReadRequest {
    pub root: PathBuf,
    pub key: Key,
    pub trusted: bool,
    pub workflow: bool,
    /// A `gh` other than the one on `PATH`, for tests.
    pub gh: Option<Gh>,
}

/// What a read job found, each kind apart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadResult {
    pub repo: Result<Repo, String>,
    pub auth: Result<AuthStatus, String>,
    pub pulls: Result<Vec<PullRequest>, String>,
    pub branch_pull: Result<Option<PullRequest>, String>,
    pub ci: CiStatus,
    /// The commit the CI was asked about; `None`: the branch is not pushed.
    pub sha: Option<String>,
    /// `gh` is not installed.
    pub gh_missing: bool,
}

/// `ci-status.py` as the workflow's repo has it: only when the person trusts the workspace (the script is the
/// repo's own code) and it uses the workflow, and the script is there.
pub fn ci_script(root: &Path, trusted: bool, workflow: bool) -> Option<CiScript> {
    if !trusted || !workflow {
        return None;
    }
    let script = root.join(CI_SCRIPT);
    script
        .is_file()
        .then(|| CiScript::new("python3", vec![OsString::from(script)]))
}

/// Whether `upstream` is the branch's own upstream, `origin/<branch>` (as `gvade_core`'s create does): any other
/// counts as not pushed.
pub fn own_upstream(branch: Option<&str>, upstream: Option<&str>) -> bool {
    match (branch, upstream) {
        (Some(branch), Some(upstream)) => upstream == format!("origin/{branch}"),
        _ => false,
    }
}

/// The commit `upstream` points at: the last one pushed. `None` without an upstream, when it is not
/// `origin/<branch>` or when it cannot be told.
pub fn last_pushed_sha(
    root: &Path,
    branch: Option<&str>,
    upstream: Option<&str>,
) -> Option<String> {
    if !own_upstream(branch, upstream) {
        return None;
    }
    let upstream = upstream.filter(|name| !name.is_empty() && !name.starts_with('-'))?;
    let out = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["rev-parse", "--verify", "--quiet"])
        .arg(format!("{upstream}^{{commit}}"))
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let sha = String::from_utf8(out.stdout).ok()?;
    let sha = sha.trim();
    (out.status.success() && !sha.is_empty()).then(|| sha.to_owned())
}

fn failed(repo: Result<Repo, String>, sha: Option<String>, why: &str) -> ReadResult {
    ReadResult {
        repo,
        auth: Err(why.to_owned()),
        pulls: Err(why.to_owned()),
        branch_pull: Err(why.to_owned()),
        ci: CiStatus {
            verdict: CiVerdict::Unknown(why.to_owned()),
            checks: Vec::new(),
        },
        sha,
        gh_missing: false,
    }
}

/// Does the read: blocks, so it runs off the UI thread. Never asks `gh` for a token.
pub fn read(request: &ReadRequest, cancel: &Cancel) -> ReadResult {
    let repo = repo_from_origin(&request.root).map_err(|error| error.to_string());
    let sha = last_pushed_sha(
        &request.root,
        request.key.branch.as_deref(),
        request.key.upstream.as_deref(),
    );
    let gh = match &request.gh {
        Some(gh) => gh.clone(),
        None => match Gh::find() {
            Ok(gh) => gh,
            Err(error) => {
                let mut done = failed(repo, sha, &error.to_string());
                done.gh_missing = matches!(error, gvade_core::github::GhError::NotInstalled);
                return done;
            }
        },
    };
    let found = match &repo {
        Ok(found) => found.clone(),
        Err(why) => {
            let why = why.clone();
            return failed(repo, sha, &why);
        }
    };
    let auth = auth_status(&gh, cancel);
    if let Ok(AuthStatus::SignedOut) = auth {
        let mut done = failed(repo, sha, "not signed in to GitHub");
        done.auth = Ok(AuthStatus::SignedOut);
        return done;
    }
    if matches!(auth, Err(gvade_core::github::GhError::NotInstalled)) {
        let mut done = failed(
            repo,
            sha,
            &gvade_core::github::GhError::NotInstalled.to_string(),
        );
        done.gh_missing = true;
        return done;
    }
    let cancelled = |error: &gvade_core::github::GhError| {
        matches!(error, gvade_core::github::GhError::Cancelled)
    };
    if auth.as_ref().is_err_and(cancelled) {
        return failed(repo, sha, "cancelled");
    }
    let pulls = pulls::list(&gh, &found, PullFilter::Open, cancel).map_err(|e| e.to_string());
    let branch_pull = match &request.key.branch {
        Some(branch) => {
            pulls::for_branch(&gh, &found, branch, cancel).map_err(|error| error.to_string())
        }
        None => Ok(None),
    };
    let script = ci_script(&request.root, request.trusted, request.workflow);
    let ci = ci_status(
        &gh,
        script.as_ref(),
        &found,
        &request.root,
        sha.as_deref(),
        cancel,
    );
    ReadResult {
        repo,
        auth: auth.map_err(|error| error.to_string()),
        pulls,
        branch_pull,
        ci,
        sha,
        gh_missing: false,
    }
}

/// Whether GitHub can be used for a workspace, and if not, why: each has its own text and next step (T12 done-when 11).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Availability {
    Ready,
    /// `gh` is not installed.
    GhMissing,
    /// `gh` is there, nobody is signed in to github.com: login is offered.
    SignedOut,
    /// The workspace has no repo on github.com, for this reason.
    NoRepo(String),
}

/// A read that runs, or ran, for a workspace.
#[derive(Debug)]
struct Reading {
    ticket: u64,
    key: Key,
    cancel: Cancel,
}

/// What GitHub says about one workspace.
#[derive(Debug, Default)]
pub struct RootGithub {
    /// Its repo on github.com; a failed read keeps the one found before, with the reason.
    pub repo: Read<Repo>,
    pub auth: Read<AuthStatus>,
    pub pulls: Read<Vec<PullRequest>>,
    /// The open pull request of the current branch, if any.
    pub branch_pull: Read<Option<PullRequest>>,
    /// The CI of the last pushed commit; a failed read of the same commit keeps its checks, with the reason.
    pub ci: Read<CiStatus>,
    /// The commit `ci` is about.
    pub sha: Option<String>,
    /// The list of the CI's checks is open.
    pub ci_open: bool,
    /// `gh` was not found on the last read.
    pub gh_missing: bool,
    /// Pushed in this run, and when.
    pushed_at: Option<Instant>,
    /// When the last read ended.
    ended_at: Option<Instant>,
    /// A read is wanted at the next chance (a scan answered, or the person asked).
    wanted: bool,
    /// Another read follows the one on its way.
    again: bool,
    reading: Option<Reading>,
}

impl RootGithub {
    /// A read is on its way.
    pub fn reading(&self) -> bool {
        self.reading.is_some()
    }

    /// Why GitHub is out of reach for this workspace, if it is; `None` before the first read.
    pub fn availability(&self) -> Option<Availability> {
        if self.repo.data.is_none() {
            return self.repo.error.clone().map(Availability::NoRepo);
        }
        Some(if self.gh_missing {
            Availability::GhMissing
        } else if matches!(self.auth.data, Some(AuthStatus::SignedOut)) {
            Availability::SignedOut
        } else {
            Availability::Ready
        })
    }

    /// The CI as the header shows it.
    pub fn shown(&self, now: Instant) -> CiShown {
        ci_shown(
            self.ci.data.as_ref(),
            self.pushed_at.map(|at| now.saturating_duration_since(at)),
        )
    }
}

/// A read to run, handed to the model's job queue.
#[derive(Debug)]
pub struct ReadJob {
    pub root: PathBuf,
    pub ticket: u64,
    pub request: ReadRequest,
    pub cancel: Cancel,
}

impl ReadJob {
    /// Blocks.
    pub fn run(self) -> (PathBuf, u64, Box<ReadResult>) {
        let result = read(&self.request, &self.cancel);
        (self.root, self.ticket, Box::new(result))
    }
}

/// The GitHub state of every workspace that has been read.
#[derive(Debug, Default)]
pub struct GithubModel {
    tickets: u64,
    by_root: BTreeMap<PathBuf, RootGithub>,
    gh: Option<Gh>,
}

impl GithubModel {
    /// Uses `gh` instead of the one on `PATH` (tests).
    pub fn set_gh(&mut self, gh: Gh) {
        self.gh = Some(gh);
    }

    /// The `gh` set for tests, if any.
    pub fn gh(&self) -> Option<Gh> {
        self.gh.clone()
    }

    pub fn of(&self, root: &Path) -> Option<&RootGithub> {
        self.by_root.get(root)
    }

    /// A read of `root` is wanted: the next [`Self::begin`] starts it.
    pub fn want(&mut self, root: &Path) {
        self.by_root.entry(root.to_path_buf()).or_default().wanted = true;
    }

    pub fn wanted(&self, root: &Path) -> bool {
        self.by_root.get(root).is_some_and(|one| one.wanted)
    }

    /// Ends every read on its way (the app exits); what was read stays.
    pub fn cancel_all(&mut self) {
        let roots: Vec<PathBuf> = self.by_root.keys().cloned().collect();
        for root in roots {
            self.cancel(&root);
        }
    }

    /// Takes a workspace out (it was closed).
    pub fn forget(&mut self, root: &Path) {
        if let Some(one) = self.by_root.remove(root)
            && let Some(reading) = one.reading
        {
            reading.cancel.cancel();
        }
    }

    /// Starts a read of `root`, the active workspace. While one runs for the same branch and upstream, another is
    /// asked to follow it instead (one read of each kind at a time); one for another branch is ended and replaced.
    pub fn begin(&mut self, root: &Path, inputs: Inputs) -> Option<ReadJob> {
        let one = self.by_root.entry(root.to_path_buf()).or_default();
        one.wanted = false;
        if let Some(reading) = &one.reading {
            if reading.key == inputs.key {
                one.again = true;
                return None;
            }
            reading.cancel.cancel();
        }
        self.tickets += 1;
        let cancel = Cancel::new();
        one.again = false;
        one.reading = Some(Reading {
            ticket: self.tickets,
            key: inputs.key.clone(),
            cancel: cancel.clone(),
        });
        Some(ReadJob {
            root: root.to_path_buf(),
            ticket: self.tickets,
            request: ReadRequest {
                root: root.to_path_buf(),
                key: inputs.key,
                trusted: inputs.trusted,
                workflow: inputs.workflow,
                gh: self.gh.clone(),
            },
            cancel,
        })
    }

    /// Ends the read of `root` that is on its way; its answer will be dropped. Whatever was read stays.
    pub fn cancel(&mut self, root: &Path) {
        if let Some(one) = self.by_root.get_mut(root)
            && let Some(reading) = one.reading.take()
        {
            reading.cancel.cancel();
            one.again = false;
            one.ended_at = Some(Instant::now());
        }
    }

    /// Takes in an answer. It is dropped when the read is not the one on its way or the branch or upstream is no
    /// longer `current`. Returns whether another read should start (one was asked for meanwhile, or this answer
    /// was for something no longer current).
    pub fn finish(
        &mut self,
        root: &Path,
        ticket: u64,
        result: ReadResult,
        current: Option<&Key>,
        now: Instant,
        at: SystemTime,
    ) -> bool {
        let Some(one) = self.by_root.get_mut(root) else {
            return false;
        };
        let Some(reading) = one.reading.take_if(|reading| reading.ticket == ticket) else {
            return false;
        };
        one.ended_at = Some(now);
        let again = std::mem::take(&mut one.again);
        if current != Some(&reading.key) {
            return current.is_some();
        }
        one.repo.take(result.repo, at);
        one.auth.take(result.auth, at);
        one.pulls.take(result.pulls, at);
        one.branch_pull.take(result.branch_pull, at);
        // A CI that could not be told for the same commit keeps what was read of it; another commit's is dropped.
        let ci = match result.ci.verdict {
            CiVerdict::Unknown(why)
                if one.ci.data.is_some() && result.sha.is_some() && result.sha == one.sha =>
            {
                Err(why)
            }
            _ => Ok(result.ci),
        };
        one.ci.take(ci, at);
        one.sha = result.sha;
        one.gh_missing = result.gh_missing;
        again
    }

    /// A push of `root` went through.
    pub fn pushed(&mut self, root: &Path, now: Instant) {
        self.by_root
            .entry(root.to_path_buf())
            .or_default()
            .pushed_at = Some(now);
    }

    /// Opens or closes the list of the CI's checks of `root`.
    pub fn toggle_ci(&mut self, root: &Path) {
        if let Some(one) = self.by_root.get_mut(root) {
            one.ci_open = !one.ci_open;
        }
    }

    /// Whether the two minutes after a push of `root` ran out and the model was not told yet: the header's
    /// "pending" turns into what was read without waiting for another reason to draw.
    pub fn push_window_closed(&self, root: &Path, now: Instant) -> bool {
        self.by_root.get(root).is_some_and(|one| {
            one.pushed_at
                .is_some_and(|at| now.saturating_duration_since(at) >= AFTER_PUSH)
        })
    }

    /// Takes the closed window after a push of `root` in (see [`Self::push_window_closed`]).
    pub fn close_push_window(&mut self, root: &Path, now: Instant) {
        if self.push_window_closed(root, now)
            && let Some(one) = self.by_root.get_mut(root)
        {
            one.pushed_at = None;
        }
    }

    /// Whether the CI of `root` should be read again now: it is pending, no read runs, the last one ended
    /// [`PENDING_EVERY`] ago and the window has the focus.
    pub fn due(&self, root: &Path, now: Instant, focused: bool) -> bool {
        let Some(one) = self.by_root.get(root) else {
            return false;
        };
        focused
            && one.reading.is_none()
            && one.shown(now).is_pending()
            && one
                .ended_at
                .is_some_and(|ended| now.saturating_duration_since(ended) >= PENDING_EVERY)
    }
}
