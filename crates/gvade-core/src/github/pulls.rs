//! Reading pull requests through `gh pr list|view --json` (Q-310, Q-311, Q-322): typed and UI-free. Every call names
//! the repo with `-R`. A payload that is not what was asked for is an error, never an empty list.

use std::cmp::Reverse;

use serde::Deserialize;

use super::{Cancel, Gh, GhError, Repo, redact};

/// The most pull requests a list holds (Q-310).
pub const LIST_LIMIT: usize = 50;

const LIST_FIELDS: &str = "number,title,author,headRefName,baseRefName,isDraft,state,statusCheckRollup,reviewDecision,updatedAt,headRepository,headRepositoryOwner";
const VIEW_FIELDS: &str = "number,title,author,headRefName,baseRefName,isDraft,state,statusCheckRollup,reviewDecision,updatedAt,headRepository,headRepositoryOwner,body,commits,files,mergeable,url";

/// Which pull requests a list holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PullFilter {
    Open,
    /// Closed without merging, and merged.
    ClosedAndMerged,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PullState {
    Open,
    Closed,
    Merged,
}

/// The result of one check, folded from GitHub's check runs and commit statuses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckState {
    Passed,
    Failed,
    Pending,
    Skipped,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CheckSummary {
    pub passed: usize,
    pub failed: usize,
    pub pending: usize,
    pub skipped: usize,
}

impl CheckSummary {
    pub fn total(&self) -> usize {
        self.passed + self.failed + self.pending + self.skipped
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReviewDecision {
    Approved,
    ChangesRequested,
    ReviewRequired,
    /// No decision (the repo asks for no review) or one this does not know.
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mergeable {
    Clean,
    /// The pull request conflicts with its base.
    Conflicting,
    /// GitHub has not worked it out yet.
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PullRequest {
    pub number: u64,
    pub title: String,
    pub author: String,
    pub head: String,
    pub base: String,
    pub draft: bool,
    pub state: PullState,
    pub checks: CheckSummary,
    pub review: ReviewDecision,
    /// ISO 8601, as GitHub gives it.
    pub updated_at: String,
    /// `owner/name` of the head's repo, when GitHub says it.
    pub head_repo: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    pub name: String,
    pub state: CheckState,
    pub seconds: Option<u64>,
    pub url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Commit {
    pub sha: String,
    pub headline: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangedFile {
    pub path: String,
    pub additions: u64,
    pub deletions: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PullDetail {
    pub summary: PullRequest,
    pub url: String,
    /// Plain text, as written.
    pub body: String,
    pub checks: Vec<Check>,
    pub commits: Vec<Commit>,
    pub files: Vec<ChangedFile>,
    pub mergeable: Mergeable,
}

#[derive(Deserialize, Default)]
struct Login {
    login: Option<String>,
}

#[derive(Deserialize, Default)]
struct RepoName {
    name: Option<String>,
}

#[derive(Deserialize, Default)]
struct RawCheck {
    #[serde(rename = "__typename")]
    kind: Option<String>,
    name: Option<String>,
    context: Option<String>,
    status: Option<String>,
    conclusion: Option<String>,
    state: Option<String>,
    #[serde(rename = "startedAt")]
    started_at: Option<String>,
    #[serde(rename = "completedAt")]
    completed_at: Option<String>,
    #[serde(rename = "detailsUrl")]
    details_url: Option<String>,
    #[serde(rename = "targetUrl")]
    target_url: Option<String>,
}

#[derive(Deserialize, Default)]
struct RawCommit {
    oid: Option<String>,
    #[serde(rename = "messageHeadline")]
    headline: Option<String>,
}

#[derive(Deserialize, Default)]
struct RawFile {
    path: Option<String>,
    additions: Option<u64>,
    deletions: Option<u64>,
}

#[derive(Deserialize)]
struct Raw {
    number: u64,
    title: Option<String>,
    author: Option<Login>,
    #[serde(rename = "headRefName")]
    head: Option<String>,
    #[serde(rename = "baseRefName")]
    base: Option<String>,
    #[serde(rename = "isDraft")]
    draft: Option<bool>,
    state: Option<String>,
    #[serde(rename = "statusCheckRollup")]
    rollup: Option<Vec<RawCheck>>,
    #[serde(rename = "reviewDecision")]
    review: Option<String>,
    #[serde(rename = "updatedAt")]
    updated_at: Option<String>,
    #[serde(rename = "headRepository")]
    head_repository: Option<RepoName>,
    #[serde(rename = "headRepositoryOwner")]
    head_owner: Option<Login>,
    body: Option<String>,
    url: Option<String>,
    commits: Option<Vec<RawCommit>>,
    files: Option<Vec<RawFile>>,
    mergeable: Option<String>,
}

fn unreadable(what: &str, error: &serde_json::Error) -> GhError {
    GhError::Other(vec![redact(&format!(
        "`gh` gave an unreadable {what}: {error}"
    ))])
}

fn check_of(raw: &RawCheck) -> Check {
    let upper = |value: &Option<String>| value.as_deref().unwrap_or("").to_ascii_uppercase();
    let context = raw.kind.as_deref() == Some("StatusContext") || raw.context.is_some();
    let state = if context {
        match upper(&raw.state).as_str() {
            "SUCCESS" => CheckState::Passed,
            "ERROR" | "FAILURE" => CheckState::Failed,
            _ => CheckState::Pending,
        }
    } else if upper(&raw.status) != "COMPLETED" {
        CheckState::Pending
    } else {
        match upper(&raw.conclusion).as_str() {
            "SUCCESS" => CheckState::Passed,
            "NEUTRAL" | "SKIPPED" => CheckState::Skipped,
            _ => CheckState::Failed,
        }
    };
    let seconds = match (
        raw.started_at.as_deref().and_then(epoch),
        raw.completed_at.as_deref().and_then(epoch),
    ) {
        (Some(start), Some(end)) if end >= start && state != CheckState::Pending => {
            Some((end - start) as u64)
        }
        _ => None,
    };
    Check {
        name: raw
            .name
            .clone()
            .or_else(|| raw.context.clone())
            .unwrap_or_default(),
        state,
        seconds,
        url: raw
            .details_url
            .clone()
            .or_else(|| raw.target_url.clone())
            .filter(|url| !url.is_empty()),
    }
}

/// Seconds since 1970 of `YYYY-MM-DDTHH:MM:SSZ`.
fn epoch(text: &str) -> Option<i64> {
    let number = |range: std::ops::Range<usize>| text.get(range)?.parse::<i64>().ok();
    let (year, month, day) = (number(0..4)?, number(5..7)?, number(8..10)?);
    let (hour, minute, second) = (number(11..13)?, number(14..16)?, number(17..19)?);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    // Days from civil (Howard Hinnant).
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let yoe = year - era * 400;
    let doy = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + hour * 3600 + minute * 60 + second)
}

fn summary_of(raw: &Raw) -> PullRequest {
    let mut checks = CheckSummary::default();
    for check in raw.rollup.iter().flatten().map(check_of) {
        match check.state {
            CheckState::Passed => checks.passed += 1,
            CheckState::Failed => checks.failed += 1,
            CheckState::Pending => checks.pending += 1,
            CheckState::Skipped => checks.skipped += 1,
        }
    }
    let head_repo = match (
        raw.head_owner.as_ref().and_then(|o| o.login.as_ref()),
        raw.head_repository.as_ref().and_then(|r| r.name.as_ref()),
    ) {
        (Some(owner), Some(name)) => Some(format!("{owner}/{name}")),
        _ => None,
    };
    PullRequest {
        number: raw.number,
        title: raw.title.clone().unwrap_or_default(),
        author: raw
            .author
            .as_ref()
            .and_then(|a| a.login.clone())
            .unwrap_or_default(),
        head: raw.head.clone().unwrap_or_default(),
        base: raw.base.clone().unwrap_or_default(),
        draft: raw.draft.unwrap_or(false),
        state: match raw.state.as_deref().map(str::to_ascii_uppercase).as_deref() {
            Some("MERGED") => PullState::Merged,
            Some("CLOSED") => PullState::Closed,
            _ => PullState::Open,
        },
        checks,
        review: match raw.review.as_deref() {
            Some("APPROVED") => ReviewDecision::Approved,
            Some("CHANGES_REQUESTED") => ReviewDecision::ChangesRequested,
            Some("REVIEW_REQUIRED") => ReviewDecision::ReviewRequired,
            _ => ReviewDecision::None,
        },
        updated_at: raw.updated_at.clone().unwrap_or_default(),
        head_repo,
    }
}

fn parse_list(json: &str) -> Result<Vec<PullRequest>, GhError> {
    let raws: Vec<Raw> =
        serde_json::from_str(json).map_err(|error| unreadable("pull request list", &error))?;
    Ok(raws.iter().map(summary_of).collect())
}

fn list_call(
    gh: &Gh,
    repo: &Repo,
    extra: &[&str],
    cancel: &Cancel,
) -> Result<Vec<PullRequest>, GhError> {
    let limit = LIST_LIMIT.to_string();
    let mut args = vec!["pr", "list", "--limit", &limit, "--json", LIST_FIELDS];
    args.extend_from_slice(extra);
    parse_list(&gh.run(Some(repo), &args, cancel)?.stdout)
}

/// The pull requests of `filter`, newest updated first, at most [`LIST_LIMIT`].
pub fn list(
    gh: &Gh,
    repo: &Repo,
    filter: PullFilter,
    cancel: &Cancel,
) -> Result<Vec<PullRequest>, GhError> {
    let sort = ["--search", "sort:updated-desc"];
    let mut all = match filter {
        PullFilter::Open => list_call(
            gh,
            repo,
            &[&["--state", "open"], &sort[..]].concat(),
            cancel,
        )?,
        PullFilter::ClosedAndMerged => {
            // `gh` lists closed and merged apart: each gets its own call, then they are merged by date.
            let mut all = Vec::new();
            for state in ["closed", "merged"] {
                let extra = [&["--state", state][..], &sort[..]].concat();
                all.extend(list_call(gh, repo, &extra, cancel)?);
            }
            all
        }
    };
    // `--state closed` already includes the merged ones: each pull request is kept once.
    let mut seen = std::collections::HashSet::new();
    all.retain(|pull| seen.insert(pull.number));
    all.sort_by_key(|pull| Reverse(pull.updated_at.clone()));
    all.truncate(LIST_LIMIT);
    Ok(all)
}

/// One pull request with its description, checks, commits, files and whether it conflicts.
pub fn view(gh: &Gh, repo: &Repo, number: u64, cancel: &Cancel) -> Result<PullDetail, GhError> {
    let number = number.to_string();
    let out = gh.run(
        Some(repo),
        &["pr", "view", &number, "--json", VIEW_FIELDS],
        cancel,
    )?;
    let raw: Raw =
        serde_json::from_str(&out.stdout).map_err(|error| unreadable("pull request", &error))?;
    Ok(PullDetail {
        summary: summary_of(&raw),
        url: raw.url.clone().unwrap_or_default(),
        body: raw.body.clone().unwrap_or_default(),
        checks: raw.rollup.iter().flatten().map(check_of).collect(),
        commits: raw
            .commits
            .iter()
            .flatten()
            .map(|c| Commit {
                sha: c.oid.clone().unwrap_or_default(),
                headline: c.headline.clone().unwrap_or_default(),
            })
            .collect(),
        files: raw
            .files
            .iter()
            .flatten()
            .map(|f| ChangedFile {
                path: f.path.clone().unwrap_or_default(),
                additions: f.additions.unwrap_or(0),
                deletions: f.deletions.unwrap_or(0),
            })
            .collect(),
        mergeable: match raw.mergeable.as_deref() {
            Some("MERGEABLE") => Mergeable::Clean,
            Some("CONFLICTING") => Mergeable::Conflicting,
            _ => Mergeable::Unknown,
        },
    })
}

/// The open pull request whose head is `branch` of THIS repo (Q-322): a fork's branch of the same name, or one
/// whose head repo GitHub does not say, is not it.
pub fn for_branch(
    gh: &Gh,
    repo: &Repo,
    branch: &str,
    cancel: &Cancel,
) -> Result<Option<PullRequest>, GhError> {
    let own = repo.to_string().to_ascii_lowercase();
    Ok(
        list_call(gh, repo, &["--state", "open", "--head", branch], cancel)?
            .into_iter()
            .find(|pull| {
                pull.head == branch
                    && pull
                        .head_repo
                        .as_ref()
                        .is_some_and(|head| head.to_ascii_lowercase() == own)
            }),
    )
}

#[derive(Deserialize)]
struct RawMerged {
    number: u64,
    #[serde(rename = "headRefName")]
    head: Option<String>,
    #[serde(rename = "baseRefName")]
    base: Option<String>,
    #[serde(rename = "headRefOid")]
    head_oid: Option<String>,
    #[serde(rename = "headRepository")]
    head_repository: Option<RepoName>,
    #[serde(rename = "headRepositoryOwner")]
    head_owner: Option<Login>,
}

/// The number of a merged pull request into `base` whose head is `branch` of THIS repo (never a fork's, never one
/// whose head repo GitHub does not say) and whose head commit is exactly `tip` (Q-318). `Ok(None)` when there is
/// none; a payload without `headRefOid` is an error, never "none".
pub fn merged_with_head(
    gh: &Gh,
    repo: &Repo,
    base: &str,
    branch: &str,
    tip: &str,
    cancel: &Cancel,
) -> Result<Option<u64>, GhError> {
    let args = [
        "pr",
        "list",
        "--state",
        "merged",
        "--base",
        base,
        "--head",
        branch,
        "--limit",
        "100",
        "--json",
        "number,headRefName,baseRefName,headRefOid,headRepository,headRepositoryOwner",
    ];
    let out = gh.run(Some(repo), &args, cancel)?;
    let items: Vec<RawMerged> = serde_json::from_str(&out.stdout)
        .map_err(|error| unreadable("merged pull request list", &error))?;
    let own = repo.to_string().to_ascii_lowercase();
    for raw in items {
        let Some(oid) = raw.head_oid.as_deref() else {
            return Err(GhError::Other(vec![
                "`gh` gave a merged pull request without its head commit".to_owned(),
            ]));
        };
        let from_here = match (
            raw.head_owner.as_ref().and_then(|o| o.login.as_ref()),
            raw.head_repository.as_ref().and_then(|r| r.name.as_ref()),
        ) {
            (Some(owner), Some(name)) => format!("{owner}/{name}").to_ascii_lowercase() == own,
            _ => false,
        };
        if from_here
            && raw.base.as_deref() == Some(base)
            && raw.head.as_deref() == Some(branch)
            && !tip.is_empty()
            && oid.eq_ignore_ascii_case(tip)
        {
            return Ok(Some(raw.number));
        }
    }
    Ok(None)
}
