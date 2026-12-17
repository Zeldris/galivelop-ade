//! The create form's state (T12 B4, Q-312 to Q-315): what was typed, the prefill read, the creation and the
//! confirmation a guard asked for, per workspace. The reads and the creation are jobs off the UI thread that call
//! `gvade_core::github::create`; this module holds the state and the rules (one at a time, an answer for a branch
//! that is no longer current is dropped, nothing retries by itself) and no widget.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use gvade_core::approval::Guards;
use gvade_core::github::create::{
    self, CreateError, Created, Facts, Outcome, Pending, Prefill, Request,
};
use gvade_core::github::{Cancel, Gh, repo_from_origin};

use crate::sessions::TrustGate;

/// The key of the repo's own git config that holds the base last used here.
const LAST_BASE_KEY: &str = "gvade.pullbase";

/// Which of the form's fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Title,
    Body,
    Base,
}

/// Whether the prefill was read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PrefillState {
    #[default]
    NotRead,
    Reading,
    Done,
}

/// A command a guard asked the person about.
#[derive(Debug, Clone)]
pub struct Confirm {
    pending: Pending,
    pub guard: String,
    pub message: String,
    pub command: String,
}

#[derive(Debug)]
struct Running {
    ticket: u64,
    branch: Option<String>,
    cancel: Cancel,
}

/// What the form of one workspace holds. What was typed stays through a refusal, a failure and a switch of view.
#[derive(Debug, Default)]
pub struct Form {
    /// Shown where the detail is.
    pub open: bool,
    /// The form is for this branch; another branch starts a new form.
    bound: bool,
    branch: Option<String>,
    pub title: String,
    pub body: String,
    pub base: String,
    pub draft: bool,
    /// Fields the person edited: the prefill does not overwrite them.
    touched: [bool; 3],
    pub prefill: PrefillState,
    /// Why nothing was created, from the last attempt.
    pub failure: Option<String>,
    pub confirm: Option<Confirm>,
    creating: Option<Running>,
    reading: Option<Running>,
}

impl Form {
    /// The creation (or its confirmed run) is on its way.
    pub fn creating(&self) -> bool {
        self.creating.is_some()
    }

    /// The form was opened for `branch`.
    pub fn is_for(&self, branch: &str) -> bool {
        self.branch.as_deref() == Some(branch)
    }

    /// What `Create` would ask for.
    pub fn request(&self) -> Request {
        Request {
            base: self.base.trim().to_owned(),
            title: self.title.clone(),
            body: self.body.clone(),
            draft: self.draft,
        }
    }

    fn reset_for(&mut self, branch: Option<String>) {
        for running in [self.creating.take(), self.reading.take()]
            .into_iter()
            .flatten()
        {
            running.cancel.cancel();
        }
        *self = Self {
            bound: true,
            branch,
            ..Self::default()
        };
    }
}

/// The prefill read, to run off the UI thread.
#[derive(Debug)]
pub struct PrefillJob {
    pub root: PathBuf,
    pub ticket: u64,
    branch: Option<String>,
}

impl PrefillJob {
    /// Blocks.
    pub fn run(self) -> (PathBuf, u64, Box<Prefill>) {
        let prefill = read_prefill(&self.root, self.branch.as_deref().unwrap_or_default());
        (self.root, self.ticket, Box::new(prefill))
    }
}

fn git(root: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["-c", "core.fsmonitor=false"])
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The form's start, read from the checkout and its `origin` refs (no network).
fn read_prefill(root: &Path, branch: &str) -> Prefill {
    let origin_branches: Vec<String> = git(
        root,
        &[
            "for-each-ref",
            "--format=%(refname:strip=3)",
            "refs/remotes/origin",
        ],
    )
    .unwrap_or_default()
    .lines()
    .map(str::trim)
    .filter(|name| !name.is_empty() && *name != "HEAD")
    .map(str::to_owned)
    .collect();
    let default_branch = git(
        root,
        &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"],
    )
    .and_then(|name| name.trim().strip_prefix("origin/").map(str::to_owned))
    .or_else(|| {
        ["main", "master"]
            .into_iter()
            .find(|name| origin_branches.iter().any(|b| b == name))
            .map(str::to_owned)
    })
    .unwrap_or_else(|| "main".to_owned());
    let last_base = git(root, &["config", "--local", "--get", LAST_BASE_KEY])
        .map(|line| line.trim().to_owned())
        .filter(|line| !line.is_empty());
    let facts = Facts {
        root: root.to_path_buf(),
        branch: branch.to_owned(),
        trusted: true,
        upstream: None,
        default_branch,
        origin_branches,
        last_base,
    };
    let base = create::choose_base(&facts);
    let commits: Vec<String> = git(
        root,
        &["log", "--format=%s", &format!("origin/{base}..HEAD")],
    )
    .unwrap_or_default()
    .lines()
    .map(str::to_owned)
    .collect();
    create::prefill(&facts, &commits)
}

/// What the creation found.
#[derive(Debug)]
pub enum Done {
    Created(Created),
    /// A guard asks the person.
    Confirm(Confirm),
    /// Nothing was created, for this reason.
    Failed(String),
}

/// What a creation job runs.
#[derive(Debug)]
enum Step {
    Create(Request),
    Confirmed(Pending),
}

/// The creation, to run off the UI thread.
#[derive(Debug)]
pub struct CreateJob {
    pub root: PathBuf,
    pub ticket: u64,
    gh: Option<Gh>,
    facts: Facts,
    gate: TrustGate,
    step: Step,
    base: String,
    cancel: Cancel,
}

impl std::fmt::Debug for TrustGate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("TrustGate")
    }
}

impl CreateJob {
    /// Blocks.
    pub fn run(self) -> (PathBuf, u64, Box<Done>) {
        let done = self.create();
        (self.root, self.ticket, Box::new(done))
    }

    fn create(&self) -> Done {
        let failed = |why: &dyn ToString| Done::Failed(why.to_string());
        let gh = match &self.gh {
            Some(gh) => gh.clone(),
            None => match Gh::find() {
                Ok(gh) => gh,
                Err(error) => return failed(&error),
            },
        };
        let result = match &self.step {
            Step::Confirmed(pending) => pending
                .clone()
                .confirm(&gh, &self.cancel)
                .map(Outcome::Created),
            Step::Create(request) => {
                let repo = match repo_from_origin(&self.root) {
                    Ok(repo) => repo,
                    Err(error) => return failed(&error),
                };
                let guards = match &self.gate {
                    TrustGate::Store(store) => Guards::load_trusted(&self.root, store),
                    _ => Guards::load_untrusted(&self.root),
                };
                create::create(&gh, &repo, &self.facts, &guards, request, &self.cancel)
            }
        };
        match result {
            Ok(Outcome::Created(created)) => {
                self.remember_base();
                Done::Created(created)
            }
            Ok(Outcome::NeedsConfirmation(pending)) => Done::Confirm(Confirm {
                guard: pending.guard.clone(),
                message: pending.message.clone(),
                command: pending.command.clone(),
                pending,
            }),
            Err(error @ CreateError::Refused(_)) => Done::Failed(error.to_string()),
            Err(error) => failed(&error),
        }
    }

    /// The base used is kept in the checkout's own git config; failing to save it loses only a convenience.
    fn remember_base(&self) {
        if !self.base.is_empty() && !self.base.starts_with('-') {
            let _ = git(
                &self.root,
                &["config", "--local", LAST_BASE_KEY, &self.base],
            );
        }
    }
}

/// The form of every workspace that has opened it.
#[derive(Debug, Default)]
pub struct CreateModel {
    tickets: u64,
    by_root: BTreeMap<PathBuf, Form>,
}

impl CreateModel {
    pub fn of(&self, root: &Path) -> Option<&Form> {
        self.by_root.get(root)
    }

    /// Shows the form of `root` for `branch`; another branch than the form's starts a new one. Returns the prefill
    /// read when the form has not got its prefill.
    pub fn open(&mut self, root: &Path, branch: Option<String>) -> Option<PrefillJob> {
        let form = self.by_root.entry(root.to_path_buf()).or_default();
        if !form.bound || form.branch != branch {
            form.reset_for(branch.clone());
        }
        form.open = true;
        if form.prefill != PrefillState::NotRead {
            return None;
        }
        form.prefill = PrefillState::Reading;
        self.tickets += 1;
        form.reading = Some(Running {
            ticket: self.tickets,
            branch: branch.clone(),
            cancel: Cancel::new(),
        });
        Some(PrefillJob {
            root: root.to_path_buf(),
            ticket: self.tickets,
            branch,
        })
    }

    /// Hides the form; what was typed stays.
    pub fn hide(&mut self, root: &Path) {
        if let Some(form) = self.by_root.get_mut(root) {
            form.open = false;
        }
    }

    /// Takes in the prefill, unless it is not the read on its way or the form is for another branch now. A field
    /// the person already edited is not overwritten.
    pub fn finish_prefill(
        &mut self,
        root: &Path,
        ticket: u64,
        prefill: Prefill,
        current: Option<&Option<String>>,
    ) {
        let Some(form) = self.by_root.get_mut(root) else {
            return;
        };
        let Some(reading) = form.reading.take_if(|reading| reading.ticket == ticket) else {
            return;
        };
        if current != Some(&reading.branch) {
            form.prefill = PrefillState::NotRead;
            return;
        }
        form.prefill = PrefillState::Done;
        let fields = [
            (Field::Title, prefill.title),
            (Field::Body, prefill.body),
            (Field::Base, prefill.base),
        ];
        for (field, text) in fields {
            if !form.touched[field as usize] {
                *form.slot(field) = text;
            }
        }
    }

    pub fn set(&mut self, root: &Path, field: Field, text: String) {
        let form = self.by_root.entry(root.to_path_buf()).or_default();
        if *form.slot(field) != text {
            form.touched[field as usize] = true;
            *form.slot(field) = text;
        }
    }

    pub fn toggle_draft(&mut self, root: &Path) {
        if let Some(form) = self.by_root.get_mut(root) {
            form.draft = !form.draft;
        }
    }

    /// Starts the creation: one at a time, never while a guard's question waits.
    pub fn begin(
        &mut self,
        root: &Path,
        facts: Facts,
        gate: TrustGate,
        gh: Option<Gh>,
    ) -> Option<CreateJob> {
        let form = self.by_root.get_mut(root)?;
        if form.creating.is_some() || form.confirm.is_some() || !form.is_for(&facts.branch) {
            return None;
        }
        let request = form.request();
        form.failure = None;
        let job = self.next_job(
            root,
            facts,
            gate,
            gh,
            Step::Create(request.clone()),
            request.base,
        );
        self.by_root.get_mut(root)?.creating = Some(Running {
            ticket: job.ticket,
            branch: job.facts.branch.clone().into(),
            cancel: job.cancel.clone(),
        });
        Some(job)
    }

    fn next_job(
        &mut self,
        root: &Path,
        facts: Facts,
        gate: TrustGate,
        gh: Option<Gh>,
        step: Step,
        base: String,
    ) -> CreateJob {
        self.tickets += 1;
        CreateJob {
            root: root.to_path_buf(),
            ticket: self.tickets,
            gh,
            facts,
            gate,
            step,
            base,
            cancel: Cancel::new(),
        }
    }

    /// The person said yes to what a guard asked: runs exactly the command the guards saw.
    pub fn begin_confirmed(
        &mut self,
        root: &Path,
        facts: Facts,
        gate: TrustGate,
        gh: Option<Gh>,
    ) -> Option<CreateJob> {
        let form = self.by_root.get_mut(root)?;
        if form.creating.is_some() || !form.is_for(&facts.branch) {
            return None;
        }
        let confirm = form.confirm.take()?;
        let base = form.request().base;
        let job = self.next_job(
            root,
            facts,
            gate,
            gh,
            Step::Confirmed(confirm.pending),
            base,
        );
        self.by_root.get_mut(root)?.creating = Some(Running {
            ticket: job.ticket,
            branch: job.facts.branch.clone().into(),
            cancel: job.cancel.clone(),
        });
        Some(job)
    }

    /// The person said no to what a guard asked: nothing runs.
    pub fn decline(&mut self, root: &Path) {
        if let Some(form) = self.by_root.get_mut(root) {
            form.confirm = None;
        }
    }

    /// Takes in the creation's answer, unless it is not the one on its way or the form is for another branch now.
    /// Returns the pull request that was created.
    pub fn finish(
        &mut self,
        root: &Path,
        ticket: u64,
        done: Done,
        current: Option<&Option<String>>,
    ) -> Option<Created> {
        let form = self.by_root.get_mut(root)?;
        let running = form.creating.take_if(|running| running.ticket == ticket)?;
        if current != Some(&running.branch) {
            return None;
        }
        match done {
            Done::Created(created) => {
                let branch = form.branch.clone();
                form.reset_for(branch);
                Some(created)
            }
            Done::Confirm(confirm) => {
                form.confirm = Some(confirm);
                None
            }
            Done::Failed(why) => {
                form.failure = Some(why);
                None
            }
        }
    }

    /// Ends what runs for `root`; its answers will be dropped.
    pub fn cancel(&mut self, root: &Path) {
        if let Some(form) = self.by_root.get_mut(root) {
            for running in [form.creating.take(), form.reading.take()]
                .into_iter()
                .flatten()
            {
                running.cancel.cancel();
            }
            if form.prefill == PrefillState::Reading {
                form.prefill = PrefillState::NotRead;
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

impl Form {
    fn slot(&mut self, field: Field) -> &mut String {
        match field {
            Field::Title => &mut self.title,
            Field::Body => &mut self.body,
            Field::Base => &mut self.base,
        }
    }
}
