//! The Pull requests view's state (T12 B3a): whether it is shown, which list (Open or Closed), the Closed list and
//! its read. The Open list is the one `github` already reads; the Closed one is read here, off the UI thread, one
//! read at a time per workspace, and an answer for a workspace or branch that is no longer current is dropped.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use gvade_core::github::pulls::{self, PullDetail, PullFilter, PullRequest};
use gvade_core::github::{Cancel, Gh, Repo, repo_from_origin};

use crate::github::{Key, Read};

/// Which list the view shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PullsShown {
    #[default]
    Open,
    /// Closed without merging, and merged.
    Closed,
}

/// The only addresses the view opens in the browser.
pub const BROWSER_PREFIX: &str = "https://github.com/";

/// Why `url` is not opened in the browser, or the address itself when it is one of GitHub's.
pub fn browser_url(url: &str) -> Result<&str, String> {
    let ok = url.starts_with(BROWSER_PREFIX)
        && !url.chars().any(|c| c.is_control() || c.is_whitespace());
    if ok {
        Ok(url)
    } else {
        Err(format!(
            "only {BROWSER_PREFIX} addresses are opened in the browser"
        ))
    }
}

/// The page of pull request `number` of `repo`, when it may be opened.
pub fn pull_page(repo: &Repo, number: u64) -> Result<String, String> {
    let url = format!("{BROWSER_PREFIX}{}/{}/pull/{number}", repo.owner, repo.name);
    browser_url(&url).map(str::to_owned)
}

/// The list as shown: the current branch's pull request first (whether or not the list holds it), then the rest in
/// the order they came.
pub fn ordered(list: &[PullRequest], branch_pull: Option<&PullRequest>) -> Vec<PullRequest> {
    let mut out = Vec::with_capacity(list.len() + 1);
    if let Some(own) = branch_pull {
        out.push(own.clone());
    }
    out.extend(
        list.iter()
            .filter(|pull| branch_pull.is_none_or(|own| own.number != pull.number))
            .cloned(),
    );
    out
}

#[derive(Debug)]
struct Reading {
    ticket: u64,
    key: Key,
    cancel: Cancel,
}

/// What the view holds for one workspace.
#[derive(Debug, Default)]
pub struct RootPulls {
    /// The view is shown.
    pub open: bool,
    pub shown: PullsShown,
    /// The Closed list; a failed read keeps the last one with its reason.
    pub closed: Read<Vec<PullRequest>>,
    reading: Option<Reading>,
    /// The pull request whose detail is shown (T12 B3b); under 1200 px it replaces the list.
    pub selected: Option<u64>,
    /// What was read of each pull request's detail; a failed read keeps the last one with its reason.
    pub details: BTreeMap<u64, Read<PullDetail>>,
    detail_reading: Option<DetailReading>,
}

#[derive(Debug)]
struct DetailReading {
    ticket: u64,
    key: Key,
    number: u64,
    cancel: Cancel,
}

/// The details kept at most; the selected one always stays.
const DETAILS_KEPT: usize = 20;

impl RootPulls {
    /// The detail read is on its way.
    pub fn reading_detail(&self) -> bool {
        self.detail_reading.is_some()
    }

    /// What was read of the selected pull request.
    pub fn detail(&self) -> Option<&Read<PullDetail>> {
        self.details.get(&self.selected?)
    }

    /// The Closed read is on its way.
    pub fn reading(&self) -> bool {
        self.reading.is_some()
    }
}

/// A read of the Closed list to run, handed to the model's job queue.
#[derive(Debug)]
pub struct ClosedJob {
    pub root: PathBuf,
    pub ticket: u64,
    gh: Option<Gh>,
    cancel: Cancel,
}

/// What the Closed read found.
pub type ClosedResult = Result<Vec<PullRequest>, String>;

impl ClosedJob {
    /// Blocks.
    pub fn run(self) -> (PathBuf, u64, Box<ClosedResult>) {
        let result = self.read();
        (self.root, self.ticket, Box::new(result))
    }

    fn read(&self) -> ClosedResult {
        let repo = repo_from_origin(&self.root).map_err(|error| error.to_string())?;
        let gh = match &self.gh {
            Some(gh) => gh.clone(),
            None => Gh::find().map_err(|error| error.to_string())?,
        };
        pulls::list(&gh, &repo, PullFilter::ClosedAndMerged, &self.cancel)
            .map_err(|error| error.to_string())
    }
}

/// A read of one pull request to run, handed to the model's job queue.
#[derive(Debug)]
pub struct DetailJob {
    pub root: PathBuf,
    pub ticket: u64,
    pub number: u64,
    gh: Option<Gh>,
    cancel: Cancel,
}

/// What the detail read found.
pub type DetailResult = Result<PullDetail, String>;

impl DetailJob {
    /// Blocks.
    pub fn run(self) -> (PathBuf, u64, u64, Box<DetailResult>) {
        let result = self.read();
        (self.root, self.ticket, self.number, Box::new(result))
    }

    fn read(&self) -> DetailResult {
        let repo = repo_from_origin(&self.root).map_err(|error| error.to_string())?;
        let gh = match &self.gh {
            Some(gh) => gh.clone(),
            None => Gh::find().map_err(|error| error.to_string())?,
        };
        pulls::view(&gh, &repo, self.number, &self.cancel).map_err(|error| error.to_string())
    }
}

/// The view's state of every workspace that has opened it.
#[derive(Debug, Default)]
pub struct PullsModel {
    tickets: u64,
    by_root: BTreeMap<PathBuf, RootPulls>,
}

impl PullsModel {
    pub fn of(&self, root: &Path) -> Option<&RootPulls> {
        self.by_root.get(root)
    }

    /// Shows or hides the view of `root`.
    pub fn set_open(&mut self, root: &Path, open: bool) {
        if open || self.by_root.contains_key(root) {
            self.by_root.entry(root.to_path_buf()).or_default().open = open;
        }
    }

    pub fn set_shown(&mut self, root: &Path, shown: PullsShown) {
        self.by_root.entry(root.to_path_buf()).or_default().shown = shown;
    }

    /// Starts the read of the Closed list for `key`. One reads at a time per workspace: the same key already
    /// reading starts nothing; another is ended and replaced.
    pub fn begin(&mut self, root: &Path, key: Key, gh: Option<Gh>) -> Option<ClosedJob> {
        let one = self.by_root.entry(root.to_path_buf()).or_default();
        if let Some(reading) = &one.reading {
            if reading.key == key {
                return None;
            }
            reading.cancel.cancel();
        }
        self.tickets += 1;
        let cancel = Cancel::new();
        one.reading = Some(Reading {
            ticket: self.tickets,
            key,
            cancel: cancel.clone(),
        });
        Some(ClosedJob {
            root: root.to_path_buf(),
            ticket: self.tickets,
            gh,
            cancel,
        })
    }

    /// Takes in an answer, unless it is not the read on its way or its key is no longer `current`. Returns whether
    /// another read should start (the answer was for a key that is not current but something is).
    pub fn finish(
        &mut self,
        root: &Path,
        ticket: u64,
        result: ClosedResult,
        current: Option<&Key>,
        at: SystemTime,
    ) -> bool {
        let Some(one) = self.by_root.get_mut(root) else {
            return false;
        };
        let Some(reading) = one.reading.take_if(|reading| reading.ticket == ticket) else {
            return false;
        };
        if current != Some(&reading.key) {
            return current.is_some() && one.open && one.shown == PullsShown::Closed;
        }
        one.closed.take(result, at);
        false
    }

    /// Selects pull request `number` (or none) in the view of `root`.
    pub fn select(&mut self, root: &Path, number: Option<u64>) {
        let one = self.by_root.entry(root.to_path_buf()).or_default();
        one.selected = number;
        if let Some(number) = number {
            while one.details.len() >= DETAILS_KEPT {
                let Some(old) = one.details.keys().find(|n| **n != number).copied() else {
                    break;
                };
                one.details.remove(&old);
            }
        }
    }

    /// Starts the read of the selected pull request for `key`. One reads at a time per workspace: the same pull
    /// request and key already reading starts nothing; another read is ended and replaced.
    pub fn begin_detail(&mut self, root: &Path, key: Key, gh: Option<Gh>) -> Option<DetailJob> {
        let one = self.by_root.get_mut(root)?;
        let number = one.selected?;
        if let Some(reading) = &one.detail_reading {
            if reading.key == key && reading.number == number {
                return None;
            }
            reading.cancel.cancel();
        }
        self.tickets += 1;
        let cancel = Cancel::new();
        one.detail_reading = Some(DetailReading {
            ticket: self.tickets,
            key,
            number,
            cancel: cancel.clone(),
        });
        Some(DetailJob {
            root: root.to_path_buf(),
            ticket: self.tickets,
            number,
            gh,
            cancel,
        })
    }

    /// Takes in a detail answer, unless it is not the read on its way, or its workspace branch is no longer
    /// `current`, or its pull request is no longer the selected one. Returns whether another read should start.
    pub fn finish_detail(
        &mut self,
        root: &Path,
        ticket: u64,
        result: DetailResult,
        current: Option<&Key>,
        at: SystemTime,
    ) -> bool {
        let Some(one) = self.by_root.get_mut(root) else {
            return false;
        };
        let Some(reading) = one
            .detail_reading
            .take_if(|reading| reading.ticket == ticket)
        else {
            return false;
        };
        if current != Some(&reading.key) || one.selected != Some(reading.number) {
            return current.is_some() && one.open && one.selected.is_some();
        }
        one.details
            .entry(reading.number)
            .or_default()
            .take(result, at);
        false
    }

    /// Ends the read of `root`; its answer will be dropped.
    pub fn cancel(&mut self, root: &Path) {
        if let Some(one) = self.by_root.get_mut(root) {
            if let Some(reading) = one.reading.take() {
                reading.cancel.cancel();
            }
            if let Some(reading) = one.detail_reading.take() {
                reading.cancel.cancel();
            }
        }
    }

    pub fn cancel_all(&mut self) {
        let roots: Vec<PathBuf> = self.by_root.keys().cloned().collect();
        for root in roots {
            self.cancel(&root);
        }
    }

    /// Takes a workspace out (it was closed).
    pub fn forget(&mut self, root: &Path) {
        self.cancel(root);
        self.by_root.remove(root);
    }
}

/// What the cleanup view needs to ask GitHub whether a session branch was merged by a pull request (T12 B5): the
/// `gh` and repo the GitHub model holds for the workspace. What is missing is found in the job, off the UI thread.
#[derive(Debug, Clone, Default)]
pub struct PullSource {
    pub gh: Option<Gh>,
    pub repo: Option<Repo>,
}

impl PullSource {
    /// The `gh` and the repo to ask with, or `None` when either cannot be found (read as "not merged").
    pub fn resolve(&self, root: &Path) -> Option<(Gh, Repo)> {
        let gh = match &self.gh {
            Some(gh) => gh.clone(),
            None => Gh::find().ok()?,
        };
        let repo = match &self.repo {
            Some(repo) => repo.clone(),
            None => repo_from_origin(root).ok()?,
        };
        Some((gh, repo))
    }
}

/// The number of the merged pull request that makes `record`'s branch count as merged, or `None` for no such pull
/// request or GitHub unreadable (never an error: the session stays "not merged").
pub fn merged_pull_number(
    git: &gvade_core::git::GitCli,
    record: &gvade_core::session::SessionRecord,
    asking: &(Gh, Repo),
) -> Option<u64> {
    use gvade_core::session::cleanup::{PullMerge, merged_by_pull};
    match merged_by_pull(git, record, &asking.0, &asking.1, &Cancel::new()) {
        Ok(PullMerge::Merged(number)) => Some(number),
        _ => None,
    }
}
