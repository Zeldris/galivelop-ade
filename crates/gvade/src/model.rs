//! The interface's model over `gvade-core`: what is open, what each workspace shows and what the welcome screen
//! lists, saved to the state file after each change. Nothing here draws.
//!
//! What runs git once per repository or lists a tree is a [`Job`]: the actions queue them, [`Model::take_jobs`] hands
//! them over, [`Job::run`] may run on any thread and [`Model::apply`] takes the answer back (Q-92). An answer that a
//! newer question or a close has overtaken is dropped.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use freya::terminal::TerminalHandle;
use gvade_core::agent::AgentError;
use gvade_core::agent::offered::{Offered, offered, offered_with};
use gvade_core::agent::permission::is_auto_approve;
use gvade_core::changes::ActionError;
use gvade_core::git::GitCli;
use gvade_core::git::branches::{
    BranchError, BranchList, create_branch, delete_branch, list_branches, switch_branch,
    switch_remote_branch,
};
use gvade_core::git::check::{CheckReport, another_check, run_check};
use gvade_core::git::merge::{abort_merge, undo_merge, undoable_merge};
use gvade_core::git::network::auth_failure;
use gvade_core::git::push::push;
use gvade_core::git::session_merge::{
    SessionMergeError, commit_ledger, merge_message, merge_session, settle_merged_session,
};
use gvade_core::git::status::{Mark, Status as RepoStatus, status as repo_status};
use gvade_core::git::sync::{BringIn, Confirmation, bring_in_protected, bring_in_upstream, fetch};
use gvade_core::github::Cancel;
use gvade_core::gpu::{GpuState, Grun};
use gvade_core::providers::{
    ProviderState, llama_server_address, ollama_address, probe_llama_server, probe_ollama,
};
use gvade_core::session::cleanup::{
    CleanupStatus, ForgetOutcome, Merged, PullRemoval, Refusal, RemoveOutcome, Unrecorded, forget,
    forget_refusal, list_unrecorded, removal_refusals, remove, remove_forced, remove_with_pulls,
    status,
};
use gvade_core::session::lock::{
    StaleLock, UnlockOutcome, lock_reason, locked_worktrees, stale_locks, unlock_stale,
};
use gvade_core::session::{
    LiveSession, OpenSessions, Preview, SessionRecord, SessionState, Transcript, preview,
    suggested_name,
};

use gvade_core::content::{self, Content};
use gvade_core::git::{Git, GitError, Head, Trust};
use gvade_core::interpreters::Lookup;
use gvade_core::job::{Job as GitJob, JobError, JobEvent, Jobs};
use gvade_core::questions::{self, AnswerError, Date};
use gvade_core::repos::{BrokenRepo, RepoListing, ReposError, list_repos};
use gvade_core::state::{AppState, Presence, StateFile, Unopened, presence_of};
use gvade_core::terminal::{self, Place};
use gvade_core::traces::{self, ListError, ReadError, Task, Tasks, Trace};
use gvade_core::tree::{self, Kind, Move, Tree, TreeState};
use gvade_core::welcome::Welcome;
use gvade_core::workflow::{WorkflowCard, read_card};
use gvade_core::workspace::Workspace;

use gvade_core::trust::{Gate, GitGate, Shown as TrustShown, TrustProof, TrustStore};

use crate::github::{GithubModel, Inputs, Key, ReadJob, ReadResult};
use crate::github_create::{
    CreateJob, CreateModel, Done as CreateDone, Field as CreateField, PrefillJob,
};
use crate::github_login::{Dialog, Login, LoginJob};
use crate::github_pulls::{
    ClosedJob, ClosedResult, DetailJob, DetailResult, PullsModel, PullsShown, merged_pull_number,
};
use crate::sessions::{
    self, PermissionAsk, Prepared, Requests, Shown, StartRequest, Started, TrustDialog, TrustGate,
};
use crate::strings;

/// Git as the model and its jobs share it.
pub type SharedGit = Arc<dyn Git + Send + Sync>;

/// What fills the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Welcome,
    /// The active workspace.
    Workspace,
}

/// Whether the repository of an open workspace is there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    /// Being restored; nothing is known yet.
    Loading,
    Ready(Workspace),
    /// Its path is gone or is no longer a git repository (Q-97).
    Missing,
    /// Git or the filesystem failed, which is no proof that it is gone; the reason.
    Unverified(String),
}

/// What git says of a workspace's checkout (T11); each part, or why it could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitState {
    pub status: Result<RepoStatus, String>,
    pub branches: Result<BranchList, String>,
    /// Whether the trust gate lets git operations run here (Q-263).
    pub trusted: bool,
}

/// The mark of each changed file and of each folder holding changes, to draw beside the tree's rows (T11 done-when
/// 15). Empty when the status could not be read.
#[derive(Debug, Default)]
struct TreeMarks {
    files: HashMap<PathBuf, Mark>,
    folders: BTreeMap<PathBuf, Mark>,
}

impl TreeMarks {
    fn of(git: &GitState) -> Self {
        let Ok(status) = &git.status else {
            return Self::default();
        };
        Self {
            files: status
                .changes
                .iter()
                .map(|change| (change.path.clone(), change.mark))
                .collect(),
            folders: status.folder_marks(),
        }
    }
}

/// A git operation the header's buttons start (T11 done-when 13).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GitAction {
    Fetch,
    BringIn,
    /// Bring in with a merge commit, confirmed after hearing that the branches diverged.
    MergeDiverged,
    Push,
    AbortMerge,
    /// The branch menu: to a local branch.
    Switch(String),
    /// The branch menu: to a branch only a remote has, which becomes a tracking branch.
    SwitchRemote {
        remote: String,
        name: String,
    },
    /// The branch menu: a new branch from `HEAD`, switched to.
    CreateBranch(String),
    /// The branch menu: `git branch -d`, which refuses what is not merged.
    DeleteBranch(String),
    /// The branch menu: the protected branch into this one, in a workflow repo.
    BringInProtected,
    /// The job strip: `git reset --keep HEAD^1` over the merge the last merge job made.
    UndoMerge,
    /// The workflow band: the repo's `check.sh` as a job (Q-273).
    Check,
    /// The cleanup view and an ended session's pane: merge session `id` into the checkout with `message` (Q-269).
    MergeSession {
        id: String,
        message: String,
    },
    /// The merge box, after a refusal that the metrics ledger is the only dirty path: commit just the ledger of the
    /// workspace's checkout so that session `id` can be merged (Q-290). It does not merge.
    CommitLedger {
        id: String,
    },
}

impl OpenWorkspace {
    /// The mark of the tree row at `path`: a file's own, or what a folder holds.
    pub fn tree_mark(&self, path: &Path, kind: Kind) -> Option<Mark> {
        match kind {
            Kind::File => self.marks.files.get(path),
            Kind::Folder => self.marks.folders.get(path),
        }
        .copied()
    }
}

impl GitAction {
    /// The name the core gives its job.
    pub fn job_name(&self) -> &'static str {
        match self {
            Self::Fetch => "fetch",
            Self::BringIn | Self::MergeDiverged => "bring in",
            Self::Push => "push",
            Self::AbortMerge => "abort merge",
            Self::Switch(_) | Self::SwitchRemote { .. } => "switch",
            Self::CreateBranch(_) => "create branch",
            Self::DeleteBranch(_) => "delete branch",
            Self::BringInProtected => "bring in protected",
            Self::UndoMerge => "undo merge",
            Self::Check => "check",
            Self::MergeSession { .. } => "merge session",
            Self::CommitLedger { .. } => "commit ledger",
        }
    }
}

/// How the last git operation of a workspace, or a refusal, ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitResult {
    /// `None` for the question of trusting the workspace.
    pub action: Option<GitAction>,
    /// Why it failed or was refused; `None` when it succeeded.
    pub failure: Option<String>,
    /// A merge job failed after it merged and the merge can still be undone: the job strip offers Undo merge.
    pub undoable: bool,
}

/// The most lines of a job's output the model keeps; the oldest go first.
pub const MAX_OUTPUT_LINES: usize = 2000;

/// The streamed output of a workspace's last git job and the way to cancel it. Clones share it: the thread of the
/// job writes, the interface reads.
#[derive(Clone, Default)]
pub struct GitOutput(Arc<std::sync::Mutex<Stream>>);

#[derive(Default)]
struct Stream {
    lines: std::collections::VecDeque<String>,
    /// How many lines ever came, to tell whether the view shows them all.
    total: u64,
    job: Option<GitJob>,
    /// Cancel was asked before the job was known.
    cancel: bool,
}

impl PartialEq for GitOutput {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for GitOutput {}

impl std::fmt::Debug for GitOutput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "GitOutput({} lines)", self.total())
    }
}

impl GitOutput {
    fn stream(&self) -> std::sync::MutexGuard<'_, Stream> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The lines kept, oldest first.
    pub fn lines(&self) -> Vec<String> {
        self.stream().lines.iter().cloned().collect()
    }

    /// How many lines ever came; it grows after the kept lines stop growing.
    pub fn total(&self) -> u64 {
        self.stream().total
    }

    fn push(&self, line: String) {
        let mut stream = self.stream();
        stream.total += 1;
        if stream.lines.len() == MAX_OUTPUT_LINES {
            stream.lines.pop_front();
        }
        stream.lines.push_back(line);
    }

    /// A handler for the job's events that keeps its lines here.
    fn handler(&self) -> impl FnMut(JobEvent) + Send + 'static + use<> {
        let output = self.clone();
        move |event| {
            if let JobEvent::Line(line) = event {
                output.push(line);
            }
        }
    }

    /// The job is known: a Cancel asked before is carried out now.
    fn attach(&self, job: &GitJob) {
        let mut stream = self.stream();
        if stream.cancel {
            job.cancel();
        }
        stream.job = Some(job.clone());
    }

    fn detach(&self) {
        self.stream().job = None;
    }

    fn cancel(&self) {
        let mut stream = self.stream();
        stream.cancel = true;
        if let Some(job) = &stream.job {
            job.cancel();
        }
    }
}

/// What bring in found when the branch and its upstream both have commits of their own; the yes to merge is bound to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diverged {
    pub ahead: usize,
    pub behind: usize,
    /// The branch that was current.
    pub branch: String,
    /// The commit its upstream pointed at.
    pub upstream: String,
}

/// The git operation of a workspace: the one running, and what the last one said.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GitActions {
    pub running: Option<GitAction>,
    /// The branch menu is open.
    pub menu_open: bool,
    /// The Git menu of a narrow header is open.
    pub git_menu_open: bool,
    /// Stays until the next operation; a refusal given while one runs is here too.
    pub result: Option<GitResult>,
    /// Bring in found the branches diverged: it waits for the person's yes to merge.
    pub diverged: Option<Diverged>,
    /// The output of the running operation, or of the last one until the next starts.
    pub output: GitOutput,
    /// The job strip shows the output.
    pub strip_open: bool,
    /// How many lines of `output` the interface has been told of.
    shown: u64,
    /// The number of the running operation; an answer to another is dropped.
    ticket: u64,
}

/// The file a workspace shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenFile {
    /// Relative to the workspace root.
    pub path: PathBuf,
    /// What it holds, or the message saying why it is not shown.
    pub content: Result<Content, String>,
}

/// An open workspace and what it shows.
#[derive(Debug)]
pub struct OpenWorkspace {
    /// Its root as the state holds it.
    pub root: PathBuf,
    /// The name of the root folder.
    pub name: String,
    pub status: Status,
    /// Read with each scan; `None` until the first one answers, and when the repository is not there.
    pub git: Option<GitState>,
    /// The marks of the tree's rows (T11 done-when 15), made with each scan from `git`.
    marks: TreeMarks,
    pub actions: GitActions,
    /// The person asked for the workspace's Changes view.
    pub changes_requested: bool,
    /// Expanded folders, selection and visible rows; empty until first listed.
    pub tree: TreeState,
    /// Why the last listing of the tree failed; the tree is then the one before.
    pub tree_error: Option<String>,
    pub file: Option<OpenFile>,
    /// Changes each time `file` comes to hold something else, so that a view knows to start over.
    pub file_revision: u64,
    /// Where the work stands, read with each scan; `None` unless the workspace uses the workflow.
    pub card: Option<WorkflowCard>,
    /// Whether the workflow band is open; it starts folded and is not saved.
    pub band_open: bool,
    /// The questions being answered, by number: their controls take nothing more.
    answering: BTreeMap<u64, Answering>,
    /// The number of the last reading of the card asked for, by a scan or after an answer; an older one is dropped.
    card_ticket: u64,
    /// A scan has been asked for and not yet answered.
    pub loading: bool,
    /// The number of the last scan asked for.
    ticket: u64,
    /// A refresh was asked for while a scan was on its way: another follows its answer.
    again: bool,
}

impl OpenWorkspace {
    /// Whether an answer to the question `number` is being written, or the card after it is still to be read.
    pub fn is_answering(&self, number: u64) -> bool {
        self.answering.contains_key(&number)
    }

    /// Takes a card read after every write that has ended: their questions can be answered again.
    fn take_card(&mut self, card: Option<WorkflowCard>) {
        self.card = card;
        self.read_done();
    }

    fn read_done(&mut self) {
        self.answering
            .retain(|_, state| *state != Answering::Rereading);
    }

    /// Shows `file`; reading again what is already shown changes nothing.
    fn show(&mut self, file: OpenFile) {
        if self.file.as_ref() != Some(&file) {
            self.file = Some(file);
            self.file_revision += 1;
        }
    }
}

/// How far an answer has got.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Answering {
    /// The job of this number is writing it.
    Writing(u64),
    /// It was written or refused; the card is being read again.
    Rereading,
}

/// How the reading of a repos folder went.
#[derive(Debug)]
pub enum FolderReport<'a> {
    Reading,
    /// Its repositories are in [`Model::welcome`]; these could not be read.
    Read {
        broken: &'a [BrokenRepo],
    },
    /// The message saying why there is no listing.
    Failed(&'a str),
}

/// The state of the Changes tab that lives longer than the tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangesStatus {
    /// Goes up each time the changes are to be read again (F5, window focus, an action).
    pub epoch: u64,
    /// A turn runs (working or needs input) or, for the workspace's own view, a git job runs in its checkout.
    pub blocked: bool,
    /// An action is on its way.
    pub busy: bool,
    /// Its worktree is being removed or forgotten.
    pub removing: bool,
    /// The last reject can be undone.
    pub undo: bool,
    /// Why the last action failed.
    pub error: Option<String>,
    /// The workspace's own Changes view of a workspace the gate does not let through: it reads but acts on nothing.
    pub untrusted: bool,
}

/// The start of the key of a workspace's Changes view (see [`Model::workspace_key`]); no session id has a NUL.
const WORKSPACE_KEY: &str = "\u{0}workspace ";

/// What an action on the changes does to the Undo button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeKind {
    Reject,
    Undo,
    Other,
}

/// The commit box of one session: what is written in it and how its last commit went. It lives here so that leaving
/// the tab or the session loses neither, and a commit that ends later lands on its own session.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CommitBox {
    pub message: String,
    /// The prefill last offered; a message that differs from it was edited by the person.
    prefill: String,
    /// Goes up when the model, not the person, changes the message: the field then starts over.
    pub revision: u64,
    pub committing: bool,
    /// What the last commit printed when it failed.
    pub failure: Option<String>,
}

/// The most of a failed commit's output that is kept, from its end.
const OUTPUT_KEPT: usize = 16 * 1024;

/// The end of `output`, saying when the start was left out.
fn output_tail(output: String) -> String {
    if output.len() <= OUTPUT_KEPT {
        return output;
    }
    let mut from = output.len() - OUTPUT_KEPT;
    while !output.is_char_boundary(from) {
        from += 1;
    }
    format!("{}{}", strings::OUTPUT_CUT(), &output[from..])
}

/// The local model servers the view asks about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Provider {
    Ollama,
    LlamaServer,
}

/// What the local providers view shows (T20): `None` while a probe runs.
pub struct Providers {
    /// The refresh whose answers count.
    ticket: u64,
    pub ollama: Option<ProviderState>,
    pub llama_server: Option<ProviderState>,
}

/// What the GPU view shows (T18): `None` while the probe runs.
pub struct GpuView {
    /// The refresh whose answer counts.
    ticket: u64,
    pub state: Option<GpuState>,
}

/// What the trace view shows (T19): the tasks of one workspace and, when one is chosen, its trace.
pub struct TracesView {
    /// The read whose answer counts.
    ticket: u64,
    /// The workspace whose tasks these are.
    root: PathBuf,
    /// `None` while it is read.
    pub list: Option<Result<Tasks, TracesError>>,
    pub open: Option<OpenTrace>,
}

/// The chosen task of the trace view.
pub struct OpenTrace {
    /// As the list had it.
    pub task: Task,
    /// `None` while it is read.
    pub trace: Option<Result<Trace, ReadError>>,
}

/// Why the tasks could not be listed.
#[derive(Debug)]
pub enum TracesError {
    /// No data folder is known.
    NoData,
    /// The worktrees could not be listed.
    Git(GitError),
    List(ListError),
}

/// Slow work to run off the UI thread.
#[must_use]
pub struct Job {
    git: SharedGit,
    work: Work,
}

impl Job {
    /// Whether this job reads GitHub, not the disk.
    pub fn is_github(&self) -> bool {
        matches!(
            self.work,
            Work::Github(_)
                | Work::GithubLogin(_)
                | Work::GithubClosed(_)
                | Work::GithubDetail(_)
                | Work::GithubCreate(_)
                | Work::GithubPrefill(_)
        )
    }
}

enum Work {
    /// Asks one local model server how it is.
    Probe {
        provider: Provider,
        address: SocketAddr,
        ticket: u64,
    },
    /// Asks `gvrun` who holds the GPU.
    Gpu {
        grun: Grun,
        ticket: u64,
    },
    /// Lists the traced tasks of the workspace at `root`; `data` replaces the environment's folder.
    Traces {
        root: PathBuf,
        data: Option<PathBuf>,
        ticket: u64,
    },
    /// Reads the trace of one task.
    Trace {
        path: PathBuf,
        ticket: u64,
    },
    /// Looks again at one workspace: whether it is there, its head, its tree and its open file.
    Scan {
        root: PathBuf,
        ticket: u64,
        file: Option<PathBuf>,
        /// Says whether git reads the workspace as trusted; filled in as the job is taken.
        gate: TrustGate,
    },
    /// Writes the answer to a question; it may wait for the workflow's lock.
    Write {
        root: PathBuf,
        ticket: u64,
        number: u64,
        text: String,
    },
    /// Reads the workflow card alone, after an answer.
    Card {
        root: PathBuf,
        ticket: u64,
        branch: Option<String>,
    },
    Repos {
        folder: PathBuf,
        round: u64,
    },
    Presences {
        state: AppState,
        round: u64,
    },
    /// Starts a session: its worktree, its lock and its agent, which may block for seconds.
    StartSession {
        id: String,
        ticket: u64,
        request: StartRequest,
        trust: TrustGate,
    },
    /// Runs the git operation of a header button, as the job of its workspace.
    GitRun {
        root: PathBuf,
        ticket: u64,
        action: GitAction,
        /// For `MergeDiverged`: the branch and upstream commit the person was asked about.
        agreed: Option<(String, String)>,
        /// For `MergeSession`: the record and a copy of the state the core settles after the job.
        merging: Option<Box<MergeTarget>>,
        gate: TrustGate,
        jobs: Jobs,
        output: GitOutput,
    },
    /// Reads what the trust dialog shows for a workspace's git operations.
    GitAsk {
        root: PathBuf,
        store: Arc<TrustStore>,
    },
    /// Reads GitHub for a workspace: who is signed in, its pull requests and the CI (T12).
    Github(Box<ReadJob>),
    /// Runs `gh auth login --web` until it ends or is cancelled (T12 B2).
    GithubLogin(Box<LoginJob>),
    /// Reads the Closed list of the Pull requests view (T12 B3a).
    GithubClosed(Box<ClosedJob>),
    /// Reads one pull request of the Pull requests view (T12 B3b).
    GithubDetail(Box<DetailJob>),
    /// Creates the pull request of the form (T12 B4).
    GithubCreate(Box<CreateJob>),
    /// Reads the create form's prefill (T12 B4).
    GithubPrefill(Box<PrefillJob>),
    /// Records the list the trust dialog showed.
    GitRecord {
        root: PathBuf,
        shown: Box<TrustShown>,
        store: Arc<TrustStore>,
    },
    /// Records the list the trust dialog showed, checks again, then starts the session it held back.
    Trust {
        ticket: u64,
        prepared: Box<Prepared>,
        shown: Box<TrustShown>,
        store: Arc<TrustStore>,
    },
    /// Takes back the worktree and branch of a start the trust dialog did not let through.
    Discard {
        ticket: u64,
        prepared: Box<Prepared>,
        reason: String,
    },
    /// Reads the files of an open session's worktree.
    SessionTree {
        id: String,
        root: PathBuf,
        ticket: u64,
    },
    /// Reads what the new-session dialog shows: the suggested name, the base and the notices.
    Preview {
        root: PathBuf,
        ticket: u64,
    },
    /// Reads the cleanup state of the ended sessions and the worktrees nobody recorded.
    Cleanup {
        root: PathBuf,
        ticket: u64,
        records: Vec<SessionRecord>,
        /// Where to ask GitHub about branches git does not find merged.
        pulls: crate::github_pulls::PullSource,
    },
    /// Removes an ended session's worktree and branch; `forced` only after the person confirmed it.
    Remove {
        record: Box<SessionRecord>,
        forced: bool,
        ticket: u64,
        /// The shell of the session's terminal, ended before the worktree is touched (Q-300).
        ended: Option<u32>,
        /// Where to ask GitHub whether the branch was merged by a pull request (a plain removal only).
        pulls: crate::github_pulls::PullSource,
    },
    /// Drops git's entry of an ended session whose worktree folder is gone (the record goes after it).
    Forget {
        record: Box<SessionRecord>,
        ticket: u64,
        ended: Option<u32>,
    },
    /// Undoes a lock that names a `gvade` pid no longer running, after the person asked.
    Unlock {
        root: PathBuf,
        lock: StaleLock,
        /// When the session the lock names was made, when it is recorded.
        created: Option<SystemTime>,
        ticket: u64,
    },
}

/// The second confirmation of a removal that was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CleanupConfirm {
    /// The session it is for.
    pub id: String,
    /// What would be lost and where it is kept.
    pub text: String,
}

/// What the cleanup view shows of one ended session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CleanupRow {
    pub id: String,
    pub name: String,
    pub branch: String,
    /// The base branch, or the short commit it started at.
    pub base: String,
    /// The three states, or why git could not tell.
    pub status: Result<CleanupStatus, String>,
    /// Its worktree is gone from the disk: the record can be forgotten.
    pub gone: bool,
    /// Whether its worktree is there to show its changes.
    pub has_worktree: bool,
    /// The merged pull request that makes the branch count as merged (T12 B5), when git alone says "not merged".
    pub pull: Option<u64>,
}

/// The cleanup view of one workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cleanup {
    pub root: PathBuf,
    /// The ended sessions of the workspace.
    pub rows: Vec<CleanupRow>,
    /// The foreign and orphan worktrees.
    pub unrecorded: Vec<Unrecorded>,
    /// Whether the job has not answered.
    pub loading: bool,
    /// Why the worktrees could not be listed.
    pub error: Option<String>,
    /// The forced removal waiting for the person.
    pub confirm: Option<CleanupConfirm>,
    /// Why the last removal did not happen, when it cannot be forced.
    pub refused: Option<String>,
    /// The locks that name a `gvade` pid no longer running: unlocked only when the person asks.
    pub stale: Vec<StaleLock>,
    ticket: u64,
}

/// The answer of a [`Job`].
#[must_use]
pub struct Outcome(Answer);

enum Answer {
    Traces {
        ticket: u64,
        list: Result<Tasks, TracesError>,
    },
    Trace {
        ticket: u64,
        trace: Result<Trace, ReadError>,
    },
    Gpu {
        ticket: u64,
        state: GpuState,
    },
    Probed {
        provider: Provider,
        ticket: u64,
        state: ProviderState,
    },
    /// How a login ended, for the login of `ticket`.
    GithubLogin {
        ticket: u64,
        result: Result<(), gvade_core::github::LoginError>,
    },
    /// What a GitHub read found, for the read of `ticket` of the workspace at `root`.
    Github {
        root: PathBuf,
        ticket: u64,
        result: Box<ReadResult>,
    },
    /// The Closed list of the workspace at `root`, for the read of `ticket`.
    GithubClosed {
        root: PathBuf,
        ticket: u64,
        result: Box<ClosedResult>,
    },
    /// One pull request's detail of the workspace at `root`, for the read of `ticket`.
    GithubDetail {
        root: PathBuf,
        ticket: u64,
        result: Box<DetailResult>,
    },
    /// What the creation of the root's form found, for the job of `ticket`.
    GithubCreate {
        root: PathBuf,
        ticket: u64,
        done: Box<CreateDone>,
    },
    /// The root's form prefill, for the read of `ticket`.
    GithubPrefill {
        root: PathBuf,
        ticket: u64,
        prefill: Box<gvade_core::github::create::Prefill>,
    },
    GitDone {
        root: PathBuf,
        ticket: u64,
        action: GitAction,
        done: GitDone,
    },
    /// `Ok(None)`: the workspace is already trusted.
    GitAsked {
        root: PathBuf,
        found: Result<Option<Box<TrustShown>>, String>,
    },
    GitRecorded {
        root: PathBuf,
        result: Result<(), String>,
    },
    Scan {
        root: PathBuf,
        ticket: u64,
        found: Result<Box<Scanned>, Unopened>,
    },
    Written {
        root: PathBuf,
        ticket: u64,
        number: u64,
        written: Result<(), AnswerError>,
    },
    Card {
        root: PathBuf,
        ticket: u64,
        card: Box<WorkflowCard>,
    },
    Repos {
        folder: PathBuf,
        round: u64,
        listing: Result<RepoListing, ReposError>,
    },
    Presences {
        found: BTreeMap<PathBuf, Presence>,
        round: u64,
    },
    Started {
        ticket: u64,
        result: Result<Box<Started>, String>,
    },
    /// The trust gate held a start back, its worktree made and its agent not started: the dialog must ask.
    Gated {
        ticket: u64,
        prepared: Box<Prepared>,
        shown: Box<TrustShown>,
    },
    SessionTree {
        id: String,
        ticket: u64,
        tree: Result<Tree, String>,
    },
    Previewed {
        root: PathBuf,
        ticket: u64,
        suggested: String,
        preview: Box<Preview>,
    },
    Cleaned {
        root: PathBuf,
        ticket: u64,
        rows: Vec<CleanupRow>,
        unrecorded: Result<Vec<Unrecorded>, String>,
        stale: Result<Vec<StaleLock>, String>,
    },
    Removal {
        record: Box<SessionRecord>,
        forced: bool,
        ticket: u64,
        result: Result<RemoveOutcome, String>,
        /// Why `git branch -d` refused after the worktree went, so the branch stays.
        kept: Option<String>,
    },
    Unlocked {
        root: PathBuf,
        ticket: u64,
        result: Result<UnlockOutcome, String>,
    },
    Forgotten {
        record: Box<SessionRecord>,
        ticket: u64,
        result: Result<ForgetOutcome, String>,
    },
}

/// The session a merge job is about.
pub struct MergeTarget {
    record: SessionRecord,
    state: AppState,
}

enum GitDone {
    /// Ran or was refused: why it failed, and whether a merge it made can be undone.
    Ended(Option<String>, bool),
    /// A session merge that ran: as `Ended`, and the id of the session whose worktree and branch it left gone.
    Merged(Option<String>, bool, Option<String>),
    /// A session merge refused because the metrics ledger is the only dirty path: the refusal's words.
    LedgerDirty(String),
    Diverged(Diverged),
}

struct Scanned {
    workspace: Workspace,
    tree: Result<Tree, String>,
    file: Option<OpenFile>,
    card: Option<WorkflowCard>,
    git: GitState,
}

impl Job {
    /// Does the work; it blocks.
    pub fn run(self) -> Outcome {
        let git: &dyn Git = &*self.git;
        Outcome(match self.work {
            Work::Traces { root, data, ticket } => Answer::Traces {
                ticket,
                list: list_traces(&root, data),
            },
            Work::Trace { path, ticket } => Answer::Trace {
                ticket,
                trace: traces::read(&path),
            },
            Work::Gpu { grun, ticket } => Answer::Gpu {
                ticket,
                state: grun.probe(),
            },
            Work::Probe {
                provider,
                address,
                ticket,
            } => Answer::Probed {
                provider,
                ticket,
                state: match provider {
                    Provider::Ollama => probe_ollama(address),
                    Provider::LlamaServer => probe_llama_server(address),
                },
            },
            Work::GitRun {
                root,
                ticket,
                action,
                agreed,
                merging,
                gate,
                jobs,
                output,
            } => Answer::GitDone {
                done: git_operation(
                    action.clone(),
                    (agreed, merging),
                    &root,
                    &gate,
                    &jobs,
                    &output,
                )
                .unwrap_or_else(|why| GitDone::Ended(Some(why), false)),
                root,
                ticket,
                action,
            },
            Work::GitAsk { root, store } => Answer::GitAsked {
                found: match store.git_gate(&root) {
                    Ok(GitGate::Trusted(_)) => Ok(None),
                    Ok(GitGate::Ask(shown)) => Ok(Some(Box::new(shown))),
                    Err(error) => Err(error.to_string()),
                },
                root,
            },
            Work::GitRecord { root, shown, store } => Answer::GitRecorded {
                result: store.record(&shown).map_err(|error| error.to_string()),
                root,
            },
            Work::Scan {
                root,
                ticket,
                file,
                gate,
            } => Answer::Scan {
                found: scan(git, &root, file, &gate),
                root,
                ticket,
            },
            Work::Write {
                root,
                ticket,
                number,
                text,
            } => Answer::Written {
                written: questions::answer_question(&root, number, &text, Date::today()),
                root,
                ticket,
                number,
            },
            Work::Card {
                root,
                ticket,
                branch,
            } => Answer::Card {
                card: Box::new(read_card(&root, branch.as_deref())),
                root,
                ticket,
            },
            Work::Repos { folder, round } => Answer::Repos {
                listing: list_repos(git, &folder),
                folder,
                round,
            },
            Work::Github(job) => {
                let (root, ticket, result) = job.run();
                Answer::Github {
                    root,
                    ticket,
                    result,
                }
            }
            Work::GithubClosed(job) => {
                let (root, ticket, result) = job.run();
                Answer::GithubClosed {
                    root,
                    ticket,
                    result,
                }
            }
            Work::GithubDetail(job) => {
                let (root, ticket, _number, result) = job.run();
                Answer::GithubDetail {
                    root,
                    ticket,
                    result,
                }
            }
            Work::GithubCreate(job) => {
                let (root, ticket, done) = job.run();
                Answer::GithubCreate { root, ticket, done }
            }
            Work::GithubPrefill(job) => {
                let (root, ticket, prefill) = job.run();
                Answer::GithubPrefill {
                    root,
                    ticket,
                    prefill,
                }
            }
            Work::GithubLogin(job) => {
                let (ticket, result) = job.run();
                Answer::GithubLogin { ticket, result }
            }
            Work::Presences { state, round } => Answer::Presences {
                found: state.presences(git),
                round,
            },
            Work::StartSession {
                id,
                ticket,
                request,
                trust,
            } => match trust {
                TrustGate::Off => Answer::Started {
                    ticket,
                    result: start(&id, request),
                },
                TrustGate::Unavailable(reason) => Answer::Started {
                    ticket,
                    result: Err(reason),
                },
                TrustGate::Store(store) => match sessions::prepare(&id, request) {
                    Ok(prepared) => gate_prepared(&store, ticket, Box::new(prepared)),
                    Err(error) => Answer::Started {
                        ticket,
                        result: Err(error.to_string()),
                    },
                },
            },
            Work::Trust {
                ticket,
                prepared,
                shown,
                store,
            } => match store.record(&shown) {
                // A file changed while the dialog was open is caught here: only an unchanged list starts.
                Ok(()) => gate_prepared(&store, ticket, prepared),
                Err(error) => discarded(ticket, prepared, strings::trust_error(&error)),
            },
            Work::Discard {
                ticket,
                prepared,
                reason,
            } => discarded(ticket, prepared, reason),
            Work::SessionTree { id, root, ticket } => Answer::SessionTree {
                tree: git
                    .files(&root)
                    .map(|files| Tree::new(tree::entries(&root, &files)))
                    .map_err(|error| strings::git_error(&error)),
                id,
                ticket,
            },
            Work::Cleanup {
                root,
                ticket,
                records,
                pulls,
            } => {
                let git = GitCli::default();
                let mut asking = None;
                let rows = records
                    .iter()
                    .filter(|record| record.ended.is_some())
                    .map(|record| {
                        let mut status =
                            status(&git, record).map_err(|error| strings::git_error(&error));
                        // Only a branch git does not find merged is asked about, and GitHub is looked for once.
                        let mut pull = None;
                        if status.as_ref().is_ok_and(|got| got.merged == Merged::No) {
                            let found = asking.get_or_insert_with(|| pulls.resolve(&root));
                            pull = found
                                .as_ref()
                                .and_then(|found| merged_pull_number(&git, record, found));
                            if let (Some(_), Ok(got)) = (pull, status.as_mut()) {
                                got.merged = Merged::Yes;
                            }
                        }
                        CleanupRow {
                            id: record.id.clone(),
                            name: record.name.clone(),
                            branch: record.branch.clone(),
                            base: record
                                .base_branch
                                .clone()
                                .unwrap_or_else(|| record.base_commit.chars().take(7).collect()),
                            status,
                            gone: matches!(record.worktree.try_exists(), Ok(false)),
                            has_worktree: record.worktree.is_dir(),
                            pull,
                        }
                    })
                    .collect();
                Answer::Cleaned {
                    unrecorded: list_unrecorded(&git, &root, &records)
                        .map_err(|error| strings::git_error(&error)),
                    stale: stale_held(&git, &root, &records),
                    rows,
                    root,
                    ticket,
                }
            }
            Work::Remove {
                record,
                forced,
                ticket,
                ended,
                pulls,
            } => {
                let (result, kept) = match removal(&record, forced, ended, &pulls) {
                    Ok((outcome, kept)) => (Ok(outcome), kept),
                    Err(error) => (Err(error), None),
                };
                Answer::Removal {
                    result,
                    kept,
                    record,
                    forced,
                    ticket,
                }
            }
            Work::Forget {
                record,
                ticket,
                ended,
            } => Answer::Forgotten {
                result: forgetting(&record, ended),
                record,
                ticket,
            },
            Work::Unlock {
                root,
                lock,
                created,
                ticket,
            } => Answer::Unlocked {
                result: unlocking(&root, &lock, created),
                root,
                ticket,
            },
            Work::Preview { root, ticket } => {
                let git = GitCli::default();
                Answer::Previewed {
                    suggested: suggested_name(&git, &root),
                    preview: Box::new(preview(&git, &root)),
                    root,
                    ticket,
                }
            }
        })
    }
}

/// The tasks traced for the workspace at `root` and its worktrees.
fn list_traces(root: &Path, data: Option<PathBuf>) -> Result<Tasks, TracesError> {
    let data = data.or_else(traces::data_dir).ok_or(TracesError::NoData)?;
    let names = traces::checkout_names(&GitCli::default(), root).map_err(TracesError::Git)?;
    traces::list(&data, &names).map_err(TracesError::List)
}

/// The status and the branches of the checkout at `root`. A workspace the gate does not let through, or has no gate,
/// is read as untrusted: none of its code runs (Q-263).
fn git_state(root: &Path, gate: &TrustGate) -> GitState {
    let trusted = matches!(
        gate,
        TrustGate::Store(store) if matches!(store.git_gate(root), Ok(GitGate::Trusted(_)))
    );
    let trust = if trusted {
        Trust::Trusted
    } else {
        Trust::Untrusted
    };
    let git = GitCli::default();
    GitState {
        trusted,
        status: repo_status(&git, root, trust).map_err(|error| strings::git_error(&error)),
        branches: list_branches(&git, root).map_err(|error| strings::git_error(&error)),
    }
}

/// The proof an operation on the workspace's own checkout takes, or why there is none.
fn workspace_trust(gate: &TrustGate, root: &Path) -> Result<TrustProof, String> {
    match gate {
        TrustGate::Store(store) => store
            .git_gate(root)
            .map_err(|error| error.to_string())?
            .proof()
            .map_err(|error| strings::git_error(&error)),
        TrustGate::Unavailable(reason) => Err(reason.clone()),
        TrustGate::Off => Err(strings::TRUST_GATE_OFF().to_owned()),
    }
}

/// Runs `action` on the checkout at `root` and waits for its job; an error is why it did not start.
fn git_operation(
    action: GitAction,
    (agreed, mut merging): (Option<(String, String)>, Option<Box<MergeTarget>>),
    root: &Path,
    gate: &TrustGate,
    jobs: &Jobs,
    output: &GitOutput,
) -> Result<GitDone, String> {
    let trust = workspace_trust(gate, root)?;
    let merges = matches!(
        action,
        GitAction::BringIn
            | GitAction::MergeDiverged
            | GitAction::BringInProtected
            | GitAction::MergeSession { .. }
    );
    // An undo that failed (local edits in the way) leaves the merge in place: still undoable.
    let action_undoes = action == GitAction::UndoMerge;
    let git = GitCli::default();
    let lookup = Lookup::from_env();
    let job = match action {
        GitAction::Fetch => {
            fetch(&git, trust, jobs, root, output.handler()).map_err(|error| error.to_string())?
        }
        GitAction::BringIn | GitAction::MergeDiverged => {
            let confirmed = match agreed {
                Some((branch, upstream)) if action == GitAction::MergeDiverged => {
                    Confirmation::Merge { branch, upstream }
                }
                _ => Confirmation::None,
            };
            let brought = bring_in_upstream(
                &git,
                trust,
                jobs,
                root,
                &lookup,
                confirmed,
                output.handler(),
            )
            .map_err(|error| error.to_string())?;
            match brought {
                BringIn::Started(job) => job,
                BringIn::Diverged {
                    ahead,
                    behind,
                    branch,
                    upstream,
                } => {
                    return Ok(GitDone::Diverged(Diverged {
                        ahead,
                        behind,
                        branch,
                        upstream,
                    }));
                }
            }
        }
        GitAction::Push => push(&git, trust, jobs, root, &lookup, output.handler())
            .map_err(|error| error.to_string())?,
        GitAction::AbortMerge => abort_merge(&git, trust, jobs, root, output.handler())
            .map_err(|error| error.to_string())?,
        GitAction::BringInProtected => {
            bring_in_protected(&git, trust, jobs, root, &lookup, output.handler())
                .map_err(|error| error.to_string())?
        }
        GitAction::UndoMerge => undo_merge(&git, trust, jobs, root, output.handler())
            .map_err(|error| error.to_string())?,
        GitAction::Check => run_check(&git, trust, jobs, root, &lookup, output.handler())
            .map_err(|error| error.to_string())?,
        GitAction::MergeSession { message, .. } => {
            let Some(target) = merging.as_deref() else {
                return Err(strings::MERGE_NO_SESSION().to_owned());
            };
            match merge_session(
                &git,
                trust,
                jobs,
                &target.record,
                &lookup,
                &message,
                output.handler(),
            ) {
                Ok(job) => job,
                Err(error @ SessionMergeError::DirtyLedger { .. }) => {
                    return Ok(GitDone::LedgerDirty(error.to_string()));
                }
                Err(error) => return Err(error.to_string()),
            }
        }
        GitAction::CommitLedger { .. } => {
            let Some(target) = merging.as_deref() else {
                return Err(strings::MERGE_NO_SESSION().to_owned());
            };
            // It ends before it returns: the new commit is the whole result.
            let committed = commit_ledger(&git, trust, jobs, &target.record);
            return Ok(GitDone::Ended(
                committed.err().map(|error| error.to_string()),
                false,
            ));
        }
        // The branch operations end before they return: git's own words are the failure.
        GitAction::Switch(name) => {
            return Ok(ended(switch_branch(&git, trust, root, &name)));
        }
        GitAction::SwitchRemote { remote, name } => {
            return Ok(ended(switch_remote_branch(
                &git, trust, root, &remote, &name,
            )));
        }
        GitAction::CreateBranch(name) => {
            // The core creates it without switching to it.
            let created = create_branch(&git, trust, root, &name);
            let switched = match created {
                Ok(()) => switch_branch(&git, workspace_trust(gate, root)?, root, &name),
                Err(error) => Err(error),
            };
            return Ok(ended(switched));
        }
        GitAction::DeleteBranch(name) => {
            return Ok(ended(delete_branch(&git, trust, root, &name)));
        }
    };
    output.attach(&job);
    let failure = job_failure(&job);
    output.detach();
    // A merge that was made and then failed (its check, say) can be taken back.
    let undoable =
        (merges || action_undoes) && failure.is_some() && undoable_merge(&git, jobs, root).is_ok();
    if let Some(target) = merging.as_deref_mut() {
        // However the job ended, a record whose worktree and branch are both gone is forgotten.
        let id = target.record.id.clone();
        let _ = settle_merged_session(&git, &mut target.state, &target.record);
        let forgotten = target.state.session(&id).is_none().then_some(id);
        return Ok(GitDone::Merged(failure, undoable, forgotten));
    }
    Ok(GitDone::Ended(failure, undoable))
}

/// A branch operation's end: its refusal, in git's own words.
fn ended(done: Result<(), BranchError>) -> GitDone {
    GitDone::Ended(done.err().map(|error| error.to_string()), false)
}

/// Waits for `job`; why it failed.
fn job_failure(job: &GitJob) -> Option<String> {
    let result = job.wait();
    if result.success() {
        return None;
    }
    if result.cancelled {
        return Some(strings::JOB_CANCELLED().to_owned());
    }
    // A check that did not run because another holds the lock says whose.
    if let Some(other) = another_check(&result) {
        return Some(other.to_string());
    }
    Some(match auth_failure(&result) {
        Some(auth) => auth.to_string(),
        None => strings::job_failed(&result.last_lines),
    })
}

fn scan(
    git: &dyn Git,
    root: &Path,
    file: Option<PathBuf>,
    gate: &TrustGate,
) -> Result<Box<Scanned>, Unopened> {
    // The core's restore tells a missing repository from a parent one answering for it.
    let mut alone = AppState::default();
    alone.open_workspace(root.to_path_buf());
    let restored = alone.restore(git).pop().expect("the one open workspace");
    let workspace = restored.workspace?;
    let tree = git
        .files(root)
        .map(|files| Tree::new(tree::entries(root, &files)))
        .map_err(|error| strings::git_error(&error));
    let file = file.map(|path| read(root, path));
    let card = workspace
        .uses_workflow
        .then(|| read_card(root, branch_of(&workspace)));
    let git = git_state(root, gate);
    Ok(Box::new(Scanned {
        git,
        workspace,
        tree,
        file,
        card,
    }))
}

fn start(id: &str, request: StartRequest) -> Result<Box<Started>, String> {
    sessions::start_blocking(id, request, SystemTime::now())
        .map(Box::new)
        .map_err(|error| error.to_string())
}

/// Passes the trust gate over the workspace and the prepared session's worktree: starts the agent when the list
/// is trusted, asks otherwise; an error takes the worktree back (fail closed). The started session reads a workspace
/// settings file for rules only while it is the trusted one (Q-232).
fn gate_prepared(store: &TrustStore, ticket: u64, prepared: Box<Prepared>) -> Answer {
    match store.gate_with_worktree(prepared.root(), prepared.worktree()) {
        Ok(Gate::Trusted) => Answer::Started {
            ticket,
            result: sessions::launch_trusted(*prepared, SystemTime::now(), store.clone())
                .map(Box::new)
                .map_err(|error| error.to_string()),
        },
        Ok(Gate::Ask(shown)) => Answer::Gated {
            ticket,
            prepared,
            shown: Box::new(shown),
        },
        Err(error) => discarded(ticket, prepared, strings::trust_error(&error)),
    }
}

/// Takes back a start that did not pass the gate, failing it with `reason` (and why git kept its worktree, if it
/// did).
fn discarded(ticket: u64, prepared: Box<Prepared>, reason: String) -> Answer {
    let result = match sessions::discard(*prepared) {
        Ok(()) => Err(reason),
        Err(kept) => Err(strings::trust_worktree_kept(&reason, &kept)),
    };
    Answer::Started { ticket, result }
}

/// A start the trust gate held back until the person answers the trust dialog.
struct TrustAsk {
    ticket: u64,
    prepared: Box<Prepared>,
    shown: Box<TrustShown>,
    dialog: TrustDialog,
}

fn branch_of(workspace: &Workspace) -> Option<&str> {
    match &workspace.head {
        Head::Branch(name) => Some(name),
        Head::Detached(_) => None,
    }
}

fn read(root: &Path, path: PathBuf) -> OpenFile {
    let content = content::read(root, &path).map_err(|error| strings::read_error(&error));
    OpenFile { path, content }
}

/// The state of the interface.
pub struct Model {
    git: SharedGit,
    state_file: Option<StateFile>,
    state: AppState,
    /// What the state file holds, as far as the model knows.
    saved: AppState,
    /// Whether the terminal panel is open; it starts closed and is not saved.
    terminal_open: bool,
    /// The terminal of each place that was shown, or why it did not start; kept while the panel is closed.
    terminals: HashMap<Place, Result<TerminalHandle, String>>,
    screen: Screen,
    sessions: BTreeMap<PathBuf, OpenWorkspace>,
    presences: BTreeMap<PathBuf, Presence>,
    listings: BTreeMap<PathBuf, RepoListing>,
    folder_errors: BTreeMap<PathBuf, String>,
    notices: Vec<String>,
    /// The stall of each session whose agent has something still to read, by session id.
    stalls: BTreeMap<String, Stall>,
    jobs: Vec<Job>,
    /// The number of the last scan asked for, of any workspace.
    tickets: u64,
    /// The number of the current showing of the welcome screen.
    round: u64,
    /// The sessions whose agent runs in this process.
    live: OpenSessions,
    /// The ids in `live`.
    live_ids: BTreeSet<String>,
    /// The permission requests held for each running session until answered.
    requests: BTreeMap<String, Requests>,
    requests_seen: u64,
    /// The number of the last session start asked for.
    start_tickets: u64,
    /// How each start asked for went; a start is absent until its job answers.
    starts: BTreeMap<u64, StartState>,
    /// The agents whose program was found, for the new-session dialog.
    agents: Vec<Offered>,
    /// The new-session dialog, while it is open.
    new_session: Option<NewSession>,
    /// The session whose pane is open, with its worktree's tree.
    opened: Option<OpenedSession>,
    /// The cleanup view, while it is open.
    cleanup: Option<Cleanup>,
    /// The session whose merge box the cleanup view shows.
    merge_open: Option<String>,
    ledger_offer: Option<String>,
    /// The session being removed: one removal at a time, whatever happens to the view.
    removing: Option<String>,
    /// Whether a stale lock is being undone: one at a time.
    unlocking: bool,
    /// The workspace whose close waits for the person's yes (sessions have a turn running).
    closing: Option<PathBuf>,
    /// The app's exit waits for the person's yes (sessions have a turn running).
    exiting: bool,
    /// Every session ended for the app's exit: the window may close now.
    exit_ready: bool,
    /// Whether a start asks the trust gate first.
    trust: TrustGate,
    /// The start held back by the trust dialog, while it is open.
    trust_ask: Option<TrustAsk>,
    /// The trust dialog opened from the header: its workspace and the list shown.
    git_ask: Option<(PathBuf, Box<TrustShown>, TrustDialog)>,
    /// The git jobs, one per workspace; they outlive a close of it.
    git_jobs: Jobs,
    /// What GitHub says of each workspace (T12).
    github: GithubModel,
    /// The Pull requests view of each workspace (T12 B3a).
    pulls: PullsModel,
    create: CreateModel,
    /// The GitHub dialog (state of the workspace, login), when open (T12 B2).
    github_dialog: Option<Dialog>,
    /// The local providers view, when open (T20).
    providers: Option<Providers>,
    /// The GPU view, when open (T18).
    gpu: Option<GpuView>,
    /// How `gvrun` is run.
    grun: Grun,
    /// The trace view, when open (T19).
    traces: Option<TracesView>,
    /// Where the traces are, instead of the folder the environment says.
    traces_data: Option<PathBuf>,
    /// Where Ollama and `llama-server` are asked.
    provider_addresses: (SocketAddr, SocketAddr),
    login_tickets: u64,
    /// The ticket of the held-back start the exit takes back: the window closes once it is gone.
    exit_discard: Option<u64>,
    changes_epoch: u64,
    /// The session pane is to show its Changes tab: it takes this once.
    changes_asked: bool,
    /// The sessions with an action on their changes on its way.
    acting: HashSet<String>,
    /// The sessions with a reject to undo, and whether they had already ended when it was made.
    undoable: HashMap<String, bool>,
    change_errors: HashMap<String, String>,
    commit_boxes: HashMap<String, CommitBox>,
}

/// What asking to close a workspace came to (T7 done-when 8 and 17).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseRequest {
    /// Nothing is running: it closed at once.
    Closed,
    /// Closing would cut a turn short or leave a permission request unanswered: the person is asked first.
    NeedsConfirm { running: usize },
}

/// What asking to exit the app came to (T7 done-when 8 and 17).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExitRequest {
    /// Nothing was running: every session ended and the app may exit.
    Exit,
    /// Exiting would cut a turn short or leave a permission request unanswered: the person is asked first.
    NeedsConfirm { running: usize },
}

/// The session whose pane is open (T7 done-when 14): its worktree's tree, read off the UI thread.
#[derive(Debug)]
pub struct OpenedSession {
    pub id: String,
    pub tree: TreeState,
    pub tree_error: Option<String>,
    ticket: u64,
}

/// What the pane and the header of a session show.
#[derive(Debug, Clone)]
pub struct SessionView {
    pub record: SessionRecord,
    pub shown: Shown,
    pub transcript: Transcript,
    pub worktree: PathBuf,
    /// Whether the session's agent runs in this process; a session of an earlier run keeps no transcript.
    pub live: bool,
    /// Whether a turn runs: Send waits until it ends.
    pub turn_running: bool,
    /// The permission request in front, when the agent waits for an answer (T7 done-when 16).
    pub permission: Option<PermissionAsk>,
}

/// What sending a prompt from the pane came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sent {
    Sent,
    /// A turn is running: nothing was sent and nothing is queued (the box keeps its text).
    Busy,
    /// Nothing but blank space was typed.
    Empty,
    /// The session does not run in this process.
    NotRunning,
    /// The agent refused it; a notice says why.
    Failed,
}

impl SessionView {
    /// The base the session was cut from: its branch when it had one, and the short hash.
    pub fn base(&self) -> String {
        let hash: String = self.record.base_commit.chars().take(7).collect();
        match &self.record.base_branch {
            Some(branch) => format!("{branch} {hash}"),
            None => hash,
        }
    }

    /// What the pane says instead of a transcript, for a session that does not run here.
    pub fn note(&self) -> Option<&'static str> {
        (!self.live).then_some(strings::SESSION_NOT_RUNNING())
    }

    /// What the session header says of how the agent asks, when it cannot ask before everything (Codex, Q-209).
    pub fn header_note(&self) -> Option<&'static str> {
        offered_with(|_| Some(PathBuf::new()))
            .iter()
            .find(|agent| agent.id == self.record.agent)
            .and_then(|agent| agent.header_note())
    }

    /// The warning the pane shows while the agent is in a mode that approves edits or commands by itself, which the
    /// ADE never selects (T8 done-when 8); a later update to a mode that asks clears it.
    pub fn mode_warning(&self) -> Option<String> {
        let mode = self.transcript.mode().filter(|_| self.live)?;
        // The adapter's own warning is shown whenever it wrote one.
        if let Some(warning) = self.transcript.mode_warning() {
            return Some(warning.to_owned());
        }
        if !is_auto_approve(&self.record.agent, mode) {
            return None;
        }
        // The agent's display name, from the table of every agent the ADE knows (no program is looked for).
        let agents = offered_with(|_| Some(PathBuf::new()));
        let name = agents
            .iter()
            .find(|agent| agent.id == self.record.agent)
            .map_or(self.record.agent.as_str(), |agent| agent.name);
        Some(strings::auto_approve_mode(name, mode))
    }

    /// The running cost as the agent last reported it, or "unknown"; empty for a session that does not run here, as
    /// nothing is known of what it cost.
    pub fn cost(&self) -> String {
        if !self.live {
            return String::new();
        }
        strings::session_cost(
            self.transcript
                .spend()
                .and_then(|spend| spend.cost.as_ref())
                .map(|cost| (cost.amount, cost.currency.as_str())),
        )
    }
}

/// The new-session dialog (T7 done-when 13): what the model knows for it; the name and the prompt are the view's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewSession {
    pub root: PathBuf,
    /// The name it starts with (done-when 2); empty while the preview is [pending](Self::pending).
    pub suggested: String,
    /// The base the session is cut from: the branch HEAD is on and its short hash.
    pub base: String,
    /// What the person should know before creating (done-when 3 and 4).
    pub notices: Vec<String>,
    /// The agents offered: id and name.
    pub agents: Vec<(String, &'static str)>,
    /// The preview job's ticket, while it has not answered.
    preview_ticket: Option<u64>,
    /// The start asked for, while it has not answered.
    ticket: Option<u64>,
    /// Why the last start was refused or failed.
    pub error: Option<String>,
}

impl NewSession {
    /// Whether the name, the base and the notices are still being read.
    pub fn pending(&self) -> bool {
        self.preview_ticket.is_some()
    }

    /// Whether a start is waiting for its answer.
    pub fn starting(&self) -> bool {
        self.ticket.is_some()
    }
}

/// How a session start went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartState {
    /// Its job has not answered.
    Starting,
    /// Started, with the session's id.
    Started(String),
    /// Refused or failed: the reason, for the dialog to show.
    Failed(String),
}

/// A session as the sidebar lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionRow {
    pub id: String,
    pub name: String,
    pub agent: String,
    pub shown: Shown,
}

impl Model {
    /// Loads the state file and starts where the last run ended: on the active workspace, with every open one to be
    /// scanned, or on the welcome screen. With no `state_file` nothing is remembered.
    pub fn load(git: SharedGit, state_file: Option<StateFile>) -> Self {
        let mut notices = Vec::new();
        let mut state = match state_file.as_ref().map(StateFile::load) {
            Some(Ok(loaded)) => {
                notices.extend(loaded.set_aside.as_ref().map(strings::state_set_aside));
                loaded.state
            }
            Some(Err(error)) => {
                notices.push(strings::state_not_loaded(&error));
                AppState::default()
            }
            None => {
                notices.push(strings::NO_CONFIG_FOLDER().to_owned());
                AppState::default()
            }
        };
        // No agent survives a restart (T7 done-when 6); what the file holds is written at the next save.
        let saved = state.clone();
        sessions::end_unfinished(&mut state, SystemTime::now());
        let mut model = Self {
            git,
            state_file,
            saved,
            state,
            terminal_open: false,
            terminals: HashMap::new(),
            screen: Screen::Workspace,
            closing: None,
            exiting: false,
            exit_ready: false,
            trust: TrustGate::Off,
            trust_ask: None,
            git_ask: None,
            git_jobs: Jobs::new(),
            github: GithubModel::default(),
            pulls: PullsModel::default(),
            create: CreateModel::default(),
            github_dialog: None,
            providers: None,
            gpu: None,
            grun: Grun::default(),
            traces: None,
            traces_data: None,
            provider_addresses: (ollama_address(), llama_server_address()),
            login_tickets: 0,
            exit_discard: None,
            sessions: BTreeMap::new(),
            stalls: BTreeMap::new(),
            presences: BTreeMap::new(),
            listings: BTreeMap::new(),
            folder_errors: BTreeMap::new(),
            notices,
            jobs: Vec::new(),
            tickets: 0,
            changes_asked: false,
            changes_epoch: 0,
            acting: HashSet::new(),
            undoable: HashMap::new(),
            change_errors: HashMap::new(),
            commit_boxes: HashMap::new(),
            round: 0,
            live: OpenSessions::new(),
            live_ids: BTreeSet::new(),
            requests: BTreeMap::new(),
            requests_seen: 0,
            start_tickets: 0,
            starts: BTreeMap::new(),
            agents: offered(),
            new_session: None,
            cleanup: None,
            merge_open: None,
            ledger_offer: None,
            removing: None,
            unlocking: false,
            opened: None,
        };
        // The active one is scanned first.
        let active = model.state.active_workspace().map(Path::to_path_buf);
        let mut roots = model.state.open_workspaces().to_vec();
        roots.sort_by_key(|root| Some(root) != active.as_ref());
        for root in roots {
            model.add_session(&root, Status::Loading);
            model.queue_scan(&root);
            model.github.want(&root);
        }
        if model.sessions.is_empty() {
            model.show_welcome();
        }
        // The sessions ended above are written now, not at the next change.
        model.save();
        model
    }

    pub fn screen(&self) -> Screen {
        self.screen
    }

    /// What is remembered: recent list, repos folders and open workspaces.
    pub fn state(&self) -> &AppState {
        &self.state
    }

    /// The open workspaces, in the order they were opened.
    pub fn workspaces(&self) -> impl Iterator<Item = &OpenWorkspace> {
        let open = self.state.open_workspaces().iter();
        open.filter_map(|root| self.sessions.get(root))
    }

    /// The active workspace, also while the welcome screen shows.
    pub fn active(&self) -> Option<&OpenWorkspace> {
        self.sessions.get(self.state.active_workspace()?)
    }

    /// The sections of the welcome screen with what has been read so far; the view filters them.
    pub fn welcome(&self) -> Welcome<'_> {
        Welcome::new(&self.state, &self.presences, &self.listings)
    }

    /// How the reading of the repos folder `folder` stands.
    pub fn folder_report(&self, folder: &Path) -> FolderReport<'_> {
        if let Some(why) = self.folder_errors.get(folder) {
            FolderReport::Failed(why)
        } else if let Some(listing) = self.listings.get(folder) {
            FolderReport::Read {
                broken: &listing.broken,
            }
        } else {
            FolderReport::Reading
        }
    }

    /// What the person has to be told, oldest first.
    pub fn notices(&self) -> &[String] {
        &self.notices
    }

    /// Adds a notice of something a view tried and could not do.
    pub fn notify(&mut self, message: String) {
        self.notices.push(message);
    }

    pub fn dismiss_notice(&mut self, index: usize) {
        if index < self.notices.len() {
            self.remove_notice(index);
        }
    }

    /// The only way a notice goes: the stalls find theirs by position, as two notices can read the same.
    fn remove_notice(&mut self, index: usize) {
        self.notices.remove(index);
        for stall in self.stalls.values_mut() {
            stall.notice = match stall.notice {
                Some(at) if at == index => None,
                Some(at) if at > index => Some(at - 1),
                kept => kept,
            };
        }
    }

    /// Tells what did not reach an agent: a line that waits [`STALL_NOTICE_AFTER`] or a write that failed. Says
    /// whether the notices changed.
    ///
    /// One stall is the wait for one line (Q-342): when the oldest unwritten line changes, or none is left, the agent
    /// read, so the notice goes. A dismissed notice does not come back while the same line waits. The line next in
    /// the queue may be old already: its wait counts from when the read was seen.
    fn sync_prompt_notices(&mut self) -> bool {
        let now = Instant::now();
        let mut changed = false;
        for id in self.live_ids.clone() {
            let record = self.state.session(&id);
            let running = record.is_some_and(|one| one.ended.is_none());
            let name = record.map(|one| one.name.clone()).unwrap_or_default();
            let Some(live) = self.live.get_mut(&id) else {
                continue;
            };
            let waiting = live.waiting_since().filter(|_| running);
            if let Some(why) = live.take_write_failure() {
                self.notices.push(strings::write_failed(&name, &why));
                changed = true;
            }
            let held = self.stalls.get(&id).map(|stall| stall.line);
            if held.is_some() && held != waiting {
                if let Some(at) = self.stalls.get(&id).and_then(|stall| stall.notice) {
                    self.remove_notice(at);
                    changed = true;
                }
                self.stalls.remove(&id);
            }
            let Some(line) = waiting else { continue };
            let stall = self.stalls.entry(id).or_insert(Stall {
                line,
                since: if held.is_some() { now } else { line },
                told: false,
                notice: None,
            });
            if !stall.told && now.saturating_duration_since(stall.since) >= STALL_NOTICE_AFTER {
                stall.told = true;
                stall.notice = Some(self.notices.len());
                self.notices.push(strings::agent_not_reading(&name));
                changed = true;
            }
        }
        changed
    }

    /// Whether there are jobs to take.
    pub fn has_jobs(&self) -> bool {
        !self.jobs.is_empty()
    }

    /// The jobs queued since the last call, to be taken after any action.
    pub fn take_jobs(&mut self) -> Vec<Job> {
        let mut jobs = std::mem::take(&mut self.jobs);
        // Filled in here: the scans queued while loading precede the app setting its gate.
        for job in &mut jobs {
            if let Work::Scan { gate, .. } = &mut job.work {
                *gate = self.trust.clone();
            }
        }
        jobs
    }

    /// Takes in the answer of a job.
    pub fn apply(&mut self, outcome: Outcome) {
        match outcome.0 {
            Answer::Traces { ticket, list } => {
                if let Some(view) = self.traces.as_mut().filter(|view| view.ticket == ticket) {
                    view.list = Some(list);
                }
            }
            Answer::Trace { ticket, trace } => {
                if let Some(view) = self.traces.as_mut().filter(|view| view.ticket == ticket)
                    && let Some(open) = view.open.as_mut()
                {
                    open.trace = Some(trace);
                }
            }
            Answer::Gpu { ticket, state } => {
                if let Some(view) = self.gpu.as_mut().filter(|view| view.ticket == ticket) {
                    view.state = Some(state);
                }
            }
            Answer::Probed {
                provider,
                ticket,
                state,
            } => {
                // An older refresh, or a view closed meanwhile, takes nothing.
                if let Some(view) = self.providers.as_mut().filter(|view| view.ticket == ticket) {
                    match provider {
                        Provider::Ollama => view.ollama = Some(state),
                        Provider::LlamaServer => view.llama_server = Some(state),
                    }
                }
            }
            Answer::Github {
                root,
                ticket,
                result,
            } => self.github_done(&root, ticket, *result),
            Answer::GithubClosed {
                root,
                ticket,
                result,
            } => self.pulls_closed_done(&root, ticket, *result),
            Answer::GithubDetail {
                root,
                ticket,
                result,
            } => self.pulls_detail_done(&root, ticket, *result),
            Answer::GithubCreate { root, ticket, done } => self.create_done(&root, ticket, *done),
            Answer::GithubPrefill {
                root,
                ticket,
                prefill,
            } => {
                let current = self.github_inputs(&root).map(|inputs| inputs.key.branch);
                self.create
                    .finish_prefill(&root, ticket, *prefill, current.as_ref());
            }
            Answer::GithubLogin { ticket, result } => self.login_done(ticket, result),
            Answer::GitDone {
                root,
                ticket,
                action,
                done,
            } => self.git_done(&root, ticket, action, done),
            Answer::GitAsked { root, found } => match found {
                Ok(Some(shown)) => {
                    if self.sessions.contains_key(&root) {
                        let dialog = TrustDialog::of(&shown);
                        self.git_ask = Some((root, shown, dialog));
                    }
                }
                Ok(None) => self.refresh_workspace(&root),
                Err(why) => self.git_refused(&root, None, why),
            },
            Answer::GitRecorded { root, result } => {
                if let Err(why) = result {
                    self.git_refused(&root, None, why);
                }
                self.refresh_workspace(&root);
            }
            Answer::Scan {
                root,
                ticket,
                found,
            } => self.scanned(&root, ticket, found),
            Answer::Written {
                root,
                ticket,
                number,
                written,
            } => self.answered(&root, ticket, number, written),
            Answer::Started { ticket, result } => {
                if self.exit_discard == Some(ticket) {
                    self.exit_discard = None;
                    self.exit_ready = true;
                }
                self.started(ticket, result)
            }
            Answer::Gated {
                ticket,
                prepared,
                shown,
            } => {
                if self.trust_ask.is_some() {
                    self.queue(Work::Discard {
                        ticket,
                        prepared,
                        reason: strings::TRUST_BUSY().to_owned(),
                    });
                } else if !self.sessions.contains_key(prepared.root()) {
                    self.queue(Work::Discard {
                        ticket,
                        prepared,
                        reason: strings::TRUST_CANCELLED().to_owned(),
                    });
                } else {
                    let dialog = TrustDialog::of(&shown);
                    self.trust_ask = Some(TrustAsk {
                        ticket,
                        prepared,
                        shown,
                        dialog,
                    });
                }
            }
            Answer::SessionTree { id, ticket, tree } => {
                if let Some(open) = self.opened.as_mut()
                    && open.id == id
                    && open.ticket == ticket
                {
                    match tree {
                        Ok(tree) => {
                            open.tree.refresh(tree);
                            open.tree_error = None;
                        }
                        Err(why) => open.tree_error = Some(why),
                    }
                }
            }
            Answer::Previewed {
                root,
                ticket,
                suggested,
                preview,
            } => self.previewed(&root, ticket, suggested, &preview),
            Answer::Cleaned {
                root,
                ticket,
                rows,
                unrecorded,
                stale,
            } => {
                if let Some(view) = self
                    .cleanup
                    .as_mut()
                    .filter(|view| view.ticket == ticket && view.root == root)
                {
                    view.loading = false;
                    view.rows = rows;
                    match unrecorded {
                        Ok(found) => view.unrecorded = found,
                        Err(error) => view.error = Some(error),
                    }
                    match stale {
                        Ok(found) => view.stale = found,
                        Err(error) => {
                            view.stale = Vec::new();
                            view.error.get_or_insert(error);
                        }
                    }
                }
            }
            Answer::Removal {
                record,
                forced,
                ticket,
                result,
                kept,
            } => self.removed(&record, forced, ticket, result, kept),
            Answer::Unlocked {
                root,
                ticket,
                result,
            } => self.unlocked(&root, ticket, result),
            Answer::Forgotten {
                record,
                ticket,
                result,
            } => self.forgotten(&record, ticket, result),
            Answer::Card { root, ticket, card } => {
                if let Some(session) = self.sessions.get_mut(&root)
                    && session.card_ticket == ticket
                {
                    session.take_card(Some(*card));
                }
            }
            Answer::Repos {
                folder,
                round,
                listing,
            } if round == self.round && self.state.repos_folders().contains(&folder) => {
                match listing {
                    Ok(listing) => {
                        self.folder_errors.remove(&folder);
                        self.listings.insert(folder, listing);
                    }
                    Err(error) => {
                        self.listings.remove(&folder);
                        self.folder_errors
                            .insert(folder, strings::repos_error(&error));
                    }
                }
            }
            Answer::Presences { found, round } if round == self.round => self.presences = found,
            Answer::Repos { .. } | Answer::Presences { .. } => {}
        }
    }

    /// Opens the repository holding `path`, or switches to it when already open; the message when it cannot be. It
    /// asks git about that one repository, on the caller's thread.
    pub fn open(&mut self, path: &Path) -> Result<(), String> {
        let workspace =
            Workspace::open(&*self.git, path).map_err(|error| strings::open_error(&error))?;
        let root = workspace.root.clone();
        self.state.remember(&workspace, SystemTime::now());
        self.state.open_workspace(root.clone());
        self.cleanup = None;
        self.drop_stale_dialog();
        self.drop_stale_pane();
        let status = Status::Ready(workspace);
        match self.sessions.get_mut(&root) {
            Some(session) => session.status = status,
            None => self.add_session(&root, status),
        }
        self.screen = Screen::Workspace;
        self.queue_scan(&root);
        self.github.want(&root);
        self.save();
        Ok(())
    }

    /// Opens `path` as a repository; when it is not one but some of its direct children are, adds it as a repos folder
    /// instead and says so (T46). The message when it is neither.
    pub fn open_or_add_folder(&mut self, path: &Path) -> Result<(), String> {
        match self.open(path) {
            Ok(()) => Ok(()),
            Err(message) => {
                if !has_repo_children(path) {
                    return Err(message);
                }
                self.add_repos_folder(path.to_path_buf());
                self.notify(strings::folder_added(path));
                Ok(())
            }
        }
    }

    /// Opens a repository the welcome screen lists (recent or of a repos folder) by its root; use it instead of
    /// [`Model::open`], which takes any path inside a repository and so, on a root that lost its `.git`, opens a
    /// parent one (Q-97).
    pub fn open_known(&mut self, root: &Path) -> Result<(), String> {
        match presence_of(&*self.git, root) {
            Presence::Present => self.open(root),
            Presence::Missing => Err(strings::repository_missing(root)),
            Presence::Unverified { reason } => Err(strings::repository_unverified(root, &reason)),
        }
    }

    /// How many sessions of the workspace at `root` have a turn running or a permission request held.
    pub fn sessions_in_the_way(&self, root: &Path) -> usize {
        let mut ids = self.live.would_interrupt(Some(root));
        for record in self.state.sessions() {
            let held = self
                .requests
                .get(&record.id)
                .is_some_and(|r| r.front().is_some());
            if record.workspace_root == root && held && self.live.get(&record.id).is_some() {
                ids.push(record.id.clone());
            }
        }
        ids.sort();
        ids.dedup();
        ids.len()
    }

    /// The decision to close the workspace at `root`, without doing anything.
    pub fn close_workspace_request(&self, root: &Path) -> CloseRequest {
        match self.sessions_in_the_way(root) {
            0 => CloseRequest::Closed,
            running => CloseRequest::NeedsConfirm { running },
        }
    }

    /// Closes the workspace at `root` when nothing is in the way; else keeps everything and waits for
    /// [`Self::confirm_close`] or [`Self::cancel_close`].
    pub fn request_close(&mut self, root: &Path) -> CloseRequest {
        self.pump_sessions();
        let request = self.close_workspace_request(root);
        match request {
            CloseRequest::Closed => self.close(root),
            CloseRequest::NeedsConfirm { .. } => self.closing = Some(root.to_path_buf()),
        }
        request
    }

    /// The workspace waiting for a yes to close, with how many sessions are in the way.
    pub fn pending_close(&self) -> Option<(&Path, usize)> {
        let root = self.closing.as_deref()?;
        self.sessions
            .contains_key(root)
            .then(|| (root, self.sessions_in_the_way(root)))
    }

    /// The person said yes: the workspace closes and its sessions end.
    pub fn confirm_close(&mut self) {
        if let Some(root) = self.closing.take() {
            self.close(&root);
        }
    }

    /// The person said no: everything stays as it was.
    pub fn cancel_close(&mut self) {
        self.closing = None;
    }

    /// How many sessions of any workspace have a turn running or a permission request held.
    fn sessions_in_the_way_anywhere(&self) -> usize {
        let roots: Vec<PathBuf> = self.sessions.keys().cloned().collect();
        roots
            .iter()
            .map(|root| self.sessions_in_the_way(root))
            .sum()
    }

    /// Ends every session for the app's exit when nothing is in the way; else waits for [`Self::confirm_exit`] or
    /// [`Self::cancel_exit`]. Exiting is not closing: the open workspaces are remembered for the next start.
    pub fn request_exit(&mut self) -> ExitRequest {
        self.pump_events();
        match self.sessions_in_the_way_anywhere() {
            0 => {
                self.end_all();
                ExitRequest::Exit
            }
            running => {
                self.exiting = true;
                ExitRequest::NeedsConfirm { running }
            }
        }
    }

    /// The exit waiting for a yes, with how many sessions are in the way.
    pub fn pending_exit(&self) -> Option<usize> {
        self.exiting.then(|| self.sessions_in_the_way_anywhere())
    }

    /// The person said yes: every session ends and the app may exit.
    pub fn confirm_exit(&mut self) {
        if std::mem::take(&mut self.exiting) {
            self.end_all();
        }
    }

    /// The person said no: everything stays as it was.
    pub fn cancel_exit(&mut self) {
        self.exiting = false;
    }

    /// Whether every session ended for the exit: the interface closes the window.
    pub fn exit_ready(&self) -> bool {
        self.exit_ready
    }

    fn end_all(&mut self) {
        let ids: Vec<String> = self.requests.keys().cloned().collect();
        // Held requests are answered `cancelled` while the agent is still alive to hear it.
        for id in &ids {
            self.cancel_permissions(id);
        }
        self.live.close_all(
            &GitCli::default(),
            std::process::id(),
            &mut self.state,
            SystemTime::now(),
        );
        self.sync_prompt_notices();
        self.requests.clear();
        self.end_terminals();
        // The login child runs in its own process group and GitHub reads in their own: they would outlive the window.
        self.close_github_dialog();
        self.github.cancel_all();
        self.pulls.cancel_all();
        self.create.cancel_all();
        self.exiting = false;
        // A start held back by the trust dialog owns a locked worktree and a branch: they go before the window does.
        if let Some(ask) = self.trust_ask.take() {
            self.exit_discard = Some(ask.ticket);
            self.queue(Work::Discard {
                ticket: ask.ticket,
                prepared: ask.prepared,
                reason: strings::TRUST_CANCELLED().to_owned(),
            });
        }
        self.exit_ready = self.exit_discard.is_none();
        self.save();
    }

    /// Closes the workspace at `root` for good, ending its sessions (their worktrees and branches stay); closing
    /// the last workspace shows the welcome screen. The interface asks through [`Self::request_close`].
    pub fn close(&mut self, root: &Path) {
        if self.sessions.remove(root).is_none() {
            return;
        }
        self.github.forget(root);
        self.pulls.forget(root);
        self.create.forget(root);
        let ids: Vec<String> = self
            .state
            .sessions()
            .iter()
            .filter(|one| one.workspace_root == root)
            .map(|one| one.id.clone())
            .collect();
        // Held requests are answered `cancelled` while the agent is still alive to hear it.
        for id in &ids {
            self.cancel_permissions(id);
        }
        self.live.close_workspace(
            root,
            &GitCli::default(),
            std::process::id(),
            &mut self.state,
            SystemTime::now(),
        );
        self.sync_prompt_notices();
        for id in &ids {
            self.requests.remove(id);
        }
        // A start held back by the trust dialog in this workspace does not outlive it: its worktree goes too.
        if self
            .trust_ask
            .as_ref()
            .is_some_and(|ask| ask.prepared.root() == root)
            && let Some(ask) = self.trust_ask.take()
        {
            self.queue(Work::Discard {
                ticket: ask.ticket,
                prepared: ask.prepared,
                reason: strings::TRUST_CANCELLED().to_owned(),
            });
        }
        if self.closing.as_deref() == Some(root) {
            self.closing = None;
        }
        self.state.close_workspace(root);
        self.drop_stale_dialog();
        self.drop_stale_pane();
        if self.sessions.is_empty() {
            self.show_welcome();
        } else if let Some(active) = self.state.active_workspace().map(Path::to_path_buf) {
            // The workspace now shown reads GitHub as a switch to it would.
            self.github.want(&active);
            self.github_start(&active);
        }
        self.save();
    }

    /// Shows the open workspace at `root`; a path that is not open changes nothing.
    pub fn switch(&mut self, root: &Path) {
        if self.sessions.contains_key(root) {
            self.state.activate(root);
            self.drop_stale_dialog();
            self.drop_stale_pane();
            self.show_active();
        }
    }

    /// What GitHub says of the active workspace.
    pub fn github(&self) -> Option<&crate::github::RootGithub> {
        self.github.of(self.state.active_workspace()?)
    }

    /// Reads GitHub again for the active workspace (the header's button; F5 and the window's focus do it through
    /// [`Self::refresh`]). With a read on its way, another follows it.
    pub fn github_refresh(&mut self) {
        if let Some(root) = self.state.active_workspace().map(Path::to_path_buf) {
            self.github.want(&root);
            self.github_start(&root);
        }
    }

    /// Ends the GitHub read of the active workspace that is on its way; what was read stays.
    pub fn github_cancel(&mut self) {
        if let Some(root) = self.state.active_workspace().map(Path::to_path_buf) {
            self.github.cancel(&root);
        }
    }

    /// Opens or closes the list of the CI's checks.
    pub fn toggle_ci_list(&mut self) {
        if let Some(root) = self.state.active_workspace().map(Path::to_path_buf) {
            self.github.toggle_ci(&root);
        }
    }

    /// The Pull requests view of the active workspace, when it has been opened.
    pub fn pulls(&self) -> Option<&crate::github_pulls::RootPulls> {
        self.pulls.of(self.state.active_workspace()?)
    }

    /// Shows the Pull requests view in the place of the file view; the Open list is the one GitHub's read holds.
    pub fn open_pulls_view(&mut self) {
        let Some(root) = self.state.active_workspace().map(Path::to_path_buf) else {
            return;
        };
        if let Some(session) = self.ready() {
            session.changes_requested = false;
        }
        self.pulls.set_open(&root, true);
        // What a workspace in the background could not read is read now.
        self.pulls_reread(&root);
        // With a pull request of the branch (the header's "PR #n"), it opens selected.
        let own = self
            .github
            .of(&root)
            .and_then(|github| github.branch_pull.data.as_ref())
            .and_then(|pull| pull.as_ref())
            .map(|pull| pull.number);
        if let Some(number) = own {
            self.select_pull(Some(number));
        }
    }

    /// Shows the detail of pull request `number`, or none (Back); it is read at once. A pull request chosen takes
    /// the form's place (what was typed stays).
    pub fn select_pull(&mut self, number: Option<u64>) {
        let Some(root) = self.state.active_workspace().map(Path::to_path_buf) else {
            return;
        };
        if number.is_some() {
            self.create.hide(&root);
        }
        self.pulls.select(&root, number);
        self.pulls_detail_start(&root);
    }

    /// Starts the reads the open view of `root` is missing (the Closed list, the detail); a read that is already on
    /// its way for the same branch starts nothing.
    fn pulls_reread(&mut self, root: &Path) {
        let Some(one) = self.pulls.of(root).filter(|one| one.open) else {
            return;
        };
        if one.shown == PullsShown::Closed {
            self.pulls_closed_start(root);
        }
        self.pulls_detail_start(root);
    }

    fn pulls_detail_start(&mut self, root: &Path) {
        let Some(inputs) = self.github_inputs(root) else {
            return;
        };
        if let Some(job) = self.pulls.begin_detail(root, inputs.key, self.github.gh()) {
            self.queue(Work::GithubDetail(Box::new(job)));
        }
    }

    fn pulls_detail_done(&mut self, root: &Path, ticket: u64, result: DetailResult) {
        let current = self.github_inputs(root).map(|inputs| inputs.key);
        if self
            .pulls
            .finish_detail(root, ticket, result, current.as_ref(), SystemTime::now())
        {
            self.pulls_detail_start(root);
        }
    }

    /// The create form of the active workspace, when it has been opened.
    pub fn create_form(&self) -> Option<&crate::github_create::Form> {
        self.create.of(self.state.active_workspace()?)
    }

    /// What the form's refusals are judged on: the checkout's branch, trust and upstream. `None` without a
    /// branch (a detached `HEAD`) or before the git state is read.
    pub fn create_facts(&self) -> Option<gvade_core::github::create::Facts> {
        let root = self.state.active_workspace()?;
        let git = self.sessions.get(root)?.git.as_ref()?;
        let status = git.status.as_ref().ok()?;
        let gvade_core::git::Head::Branch(branch) = &status.head else {
            return None;
        };
        Some(gvade_core::github::create::Facts {
            root: root.to_path_buf(),
            branch: branch.clone(),
            trusted: git.trusted,
            upstream: status.upstream.clone(),
            default_branch: String::new(),
            origin_branches: Vec::new(),
            last_base: None,
        })
    }

    /// Shows the create form where the detail is; it starts with the branch's prefill.
    pub fn open_create_form(&mut self) {
        let Some(root) = self.state.active_workspace().map(Path::to_path_buf) else {
            return;
        };
        let branch = self.github_inputs(&root).map(|inputs| inputs.key.branch);
        let Some(branch) = branch else {
            return;
        };
        self.pulls.set_open(&root, true);
        if let Some(job) = self.create.open(&root, branch) {
            self.queue(Work::GithubPrefill(Box::new(job)));
        }
    }

    /// Hides the form (Back); what was typed stays.
    pub fn close_create_form(&mut self) {
        if let Some(root) = self.state.active_workspace().map(Path::to_path_buf) {
            self.create.hide(&root);
        }
    }

    pub fn set_create_field(&mut self, field: CreateField, text: String) {
        if let Some(root) = self.state.active_workspace().map(Path::to_path_buf) {
            self.create.set(&root, field, text);
        }
    }

    pub fn toggle_create_draft(&mut self) {
        if let Some(root) = self.state.active_workspace().map(Path::to_path_buf) {
            self.create.toggle_draft(&root);
        }
    }

    /// Create: starts the creation, once, unless something is known to refuse it.
    pub fn create_pull(&mut self) {
        let (Some(root), Some(facts)) = (
            self.state.active_workspace().map(Path::to_path_buf),
            self.create_facts(),
        ) else {
            return;
        };
        // The checkout moved to another branch since the form was opened: the form starts again for this one
        // instead of creating with the old branch's text.
        if self
            .create
            .of(&root)
            .is_some_and(|form| !form.is_for(&facts.branch))
        {
            self.open_create_form();
            return;
        }
        let gate = self.trust.clone();
        if let Some(job) = self.create.begin(&root, facts, gate, self.github.gh()) {
            self.queue(Work::GithubCreate(Box::new(job)));
        }
    }

    /// The person confirmed what a guard asked: the command the guards saw runs.
    pub fn confirm_create(&mut self) {
        let (Some(root), Some(facts)) = (
            self.state.active_workspace().map(Path::to_path_buf),
            self.create_facts(),
        ) else {
            return;
        };
        let gate = self.trust.clone();
        if let Some(job) = self
            .create
            .begin_confirmed(&root, facts, gate, self.github.gh())
        {
            self.queue(Work::GithubCreate(Box::new(job)));
        }
    }

    /// The person declined what a guard asked: nothing runs.
    pub fn decline_create(&mut self) {
        if let Some(root) = self.state.active_workspace().map(Path::to_path_buf) {
            self.create.decline(&root);
        }
    }

    /// The branch `root`'s checkout is on, whether or not the workspace is the active one: `None` without a git
    /// state, `Some(None)` on a detached `HEAD`.
    fn checkout_branch(&self, root: &Path) -> Option<Option<String>> {
        let status = self
            .sessions
            .get(root)?
            .git
            .as_ref()?
            .status
            .as_ref()
            .ok()?;
        Some(match &status.head {
            gvade_core::git::Head::Branch(name) => Some(name.clone()),
            gvade_core::git::Head::Detached(_) => None,
        })
    }

    fn create_done(&mut self, root: &Path, ticket: u64, done: CreateDone) {
        // The workspace may have gone to the background meanwhile: its answer still counts, on its own branch.
        let current = self.checkout_branch(root);
        let Some(created) = self.create.finish(root, ticket, done, current.as_ref()) else {
            return;
        };
        // The new pull request opens in the detail pane and the Open list is read again.
        self.pulls.select(root, Some(created.number));
        self.pulls_detail_start(root);
        self.github.want(root);
        self.github_start(root);
    }

    /// Leaves the Pull requests view for the file view.
    pub fn close_pulls_view(&mut self) {
        if let Some(root) = self.state.active_workspace().map(Path::to_path_buf) {
            self.pulls.set_open(&root, false);
        }
    }

    /// Switches the view's list. The Closed one is read on every switch to it; what it held stays shown meanwhile.
    pub fn set_pulls_shown(&mut self, shown: PullsShown) {
        let Some(root) = self.state.active_workspace().map(Path::to_path_buf) else {
            return;
        };
        self.pulls.set_shown(&root, shown);
        if shown == PullsShown::Closed {
            self.pulls_closed_start(&root);
        }
    }

    /// Reads the shown list again: the Open one with GitHub's read, the Closed one with its own.
    pub fn pulls_refresh(&mut self) {
        let Some(root) = self.state.active_workspace().map(Path::to_path_buf) else {
            return;
        };
        match self.pulls.of(&root).map(|one| one.shown) {
            Some(PullsShown::Closed) => self.pulls_closed_start(&root),
            _ => self.github_refresh(),
        }
        self.pulls_detail_start(&root);
    }

    fn pulls_closed_start(&mut self, root: &Path) {
        let Some(inputs) = self.github_inputs(root) else {
            return;
        };
        if let Some(job) = self.pulls.begin(root, inputs.key, self.github.gh()) {
            self.queue(Work::GithubClosed(Box::new(job)));
        }
    }

    fn pulls_closed_done(&mut self, root: &Path, ticket: u64, result: ClosedResult) {
        let current = self.github_inputs(root).map(|inputs| inputs.key);
        if self
            .pulls
            .finish(root, ticket, result, current.as_ref(), SystemTime::now())
        {
            self.pulls_closed_start(root);
        }
    }

    /// The local providers view, when open.
    pub fn providers(&self) -> Option<&Providers> {
        self.providers.as_ref()
    }

    /// Asks Ollama and `llama-server` somewhere else than their default ports.
    pub fn set_provider_addresses(&mut self, ollama: SocketAddr, llama_server: SocketAddr) {
        self.provider_addresses = (ollama, llama_server);
    }

    /// Opens the local providers view and asks both servers.
    pub fn open_providers(&mut self) {
        if self.providers.is_none() {
            self.refresh_providers_as_new();
        }
    }

    /// Asks both servers again; the answers still on their way no longer count.
    pub fn refresh_providers(&mut self) {
        if self.providers.is_some() {
            self.refresh_providers_as_new();
        }
    }

    fn refresh_providers_as_new(&mut self) {
        self.tickets += 1;
        let ticket = self.tickets;
        self.providers = Some(Providers {
            ticket,
            ollama: None,
            llama_server: None,
        });
        let (ollama, llama_server) = self.provider_addresses;
        for (provider, address) in [
            (Provider::Ollama, ollama),
            (Provider::LlamaServer, llama_server),
        ] {
            self.queue(Work::Probe {
                provider,
                address,
                ticket,
            });
        }
    }

    pub fn close_providers(&mut self) {
        self.providers = None;
    }

    /// The GPU view, when open.
    pub fn gpu(&self) -> Option<&GpuView> {
        self.gpu.as_ref()
    }

    /// Runs another program than the `gvrun` on `PATH`.
    pub fn set_gpu_program(&mut self, program: impl Into<PathBuf>) {
        self.grun = Grun::new(program);
    }

    /// Opens the GPU view and asks `gvrun`.
    pub fn open_gpu(&mut self) {
        if self.gpu.is_none() {
            self.refresh_gpu_as_new();
        }
    }

    /// Asks `gvrun` again; an answer still on its way no longer counts.
    pub fn refresh_gpu(&mut self) {
        if self.gpu.is_some() {
            self.refresh_gpu_as_new();
        }
    }

    fn refresh_gpu_as_new(&mut self) {
        self.tickets += 1;
        let ticket = self.tickets;
        self.gpu = Some(GpuView {
            ticket,
            state: None,
        });
        let grun = self.grun.clone();
        self.queue(Work::Gpu { grun, ticket });
    }

    pub fn close_gpu(&mut self) {
        self.gpu = None;
    }

    /// The trace view, when open.
    pub fn traces(&self) -> Option<&TracesView> {
        self.traces.as_ref()
    }

    /// Reads the traces from `dir`, not from the folder the environment says.
    pub fn set_traces_data(&mut self, dir: impl Into<PathBuf>) {
        self.traces_data = Some(dir.into());
    }

    /// Opens the trace view on the active workspace's tasks.
    pub fn open_traces(&mut self) {
        if self.traces.is_none()
            && let Some(root) = self.state.active_workspace().map(Path::to_path_buf)
        {
            self.list_traces_as_new(root);
        }
    }

    /// Chooses the task at `index` of the list and reads its trace.
    pub fn open_trace(&mut self, index: usize) {
        let Some(view) = &self.traces else {
            return;
        };
        let task = match &view.list {
            Some(Ok(list)) => list.tasks.get(index).cloned(),
            _ => None,
        };
        if let Some(task) = task {
            self.read_trace_as_new(task);
        }
    }

    /// Goes back to the list, as it was; a trace still on its way no longer counts.
    pub fn back_to_traces(&mut self) {
        if let Some(view) = self.traces.as_mut() {
            view.open = None;
        }
    }

    /// Reads again what is on screen, the open trace or else the list; an answer still on its way no longer counts.
    pub fn refresh_traces(&mut self) {
        let Some(view) = &self.traces else {
            return;
        };
        match &view.open {
            Some(open) => {
                let task = open.task.clone();
                self.read_trace_as_new(task);
            }
            None => {
                let root = view.root.clone();
                self.list_traces_as_new(root);
            }
        }
    }

    fn list_traces_as_new(&mut self, root: PathBuf) {
        self.tickets += 1;
        let ticket = self.tickets;
        self.traces = Some(TracesView {
            ticket,
            root: root.clone(),
            list: None,
            open: None,
        });
        let data = self.traces_data.clone();
        self.queue(Work::Traces { root, data, ticket });
    }

    fn read_trace_as_new(&mut self, task: Task) {
        let Some(view) = self.traces.as_mut() else {
            return;
        };
        self.tickets += 1;
        let ticket = self.tickets;
        let path = task.path.clone();
        view.ticket = ticket;
        view.open = Some(OpenTrace { task, trace: None });
        self.queue(Work::Trace { path, ticket });
    }

    pub fn close_traces(&mut self) {
        self.traces = None;
    }

    /// The GitHub dialog, when open.
    pub fn github_dialog(&self) -> Option<&Dialog> {
        self.github_dialog.as_ref()
    }

    /// Opens the GitHub dialog: what is wrong with GitHub for this workspace and the login where it applies.
    pub fn open_github_dialog(&mut self) {
        if self.github_dialog.is_none() {
            self.github_dialog = Some(Dialog::default());
        }
    }

    /// Closes the dialog; a login that runs is ended (Esc and Cancel).
    pub fn close_github_dialog(&mut self) {
        if let Some(login) = self.github_dialog.take().and_then(|dialog| dialog.login) {
            login.cancel();
        }
    }

    /// Escape on the dialog: the CI list drawn over it takes the press for itself, so one Escape closes one.
    pub fn escape_github_dialog(&mut self) {
        if !self.github().is_some_and(|github| github.ci_open) {
            self.close_github_dialog();
        }
    }

    /// Ticks or unticks "use this login for git push and fetch too"; it counts from the next login.
    pub fn toggle_login_git(&mut self) {
        if let Some(dialog) = &mut self.github_dialog {
            dialog.git_option = !dialog.git_option;
        }
    }

    /// Starts the login: only while the dialog is open, none runs, and `gh` was not found missing.
    pub fn start_login(&mut self) {
        let missing = self.github().is_some_and(|github| github.gh_missing);
        let Some(dialog) = self.github_dialog.as_mut() else {
            return;
        };
        if missing || dialog.login.as_ref().is_some_and(Login::running) {
            return;
        }
        self.login_tickets += 1;
        let (login, job) = Login::start(self.login_tickets, dialog.git_option, self.github.gh());
        dialog.login = Some(login);
        self.queue(Work::GithubLogin(Box::new(job)));
    }

    /// Ends the running login and goes back to the dialog's state text; its answer is dropped.
    pub fn cancel_login(&mut self) {
        if let Some(dialog) = &mut self.github_dialog
            && let Some(login) = dialog.login.take()
        {
            login.cancel();
        }
    }

    /// The running login printed its code and the model does not hold it yet (the app's tick asks).
    pub fn login_code_ready(&self) -> bool {
        self.github_dialog
            .as_ref()
            .and_then(|dialog| dialog.login.as_ref())
            .is_some_and(Login::code_ready)
    }

    /// Takes in the code the login printed.
    pub fn login_poll(&mut self) {
        if let Some(login) = self
            .github_dialog
            .as_mut()
            .and_then(|dialog| dialog.login.as_mut())
        {
            login.poll();
        }
    }

    fn login_done(&mut self, ticket: u64, result: Result<(), gvade_core::github::LoginError>) {
        let Some(login) = self
            .github_dialog
            .as_mut()
            .and_then(|dialog| dialog.login.as_mut())
            .filter(|login| login.ticket == ticket)
        else {
            return;
        };
        login.poll();
        if login.finish(result) {
            // Who is signed in changed: read GitHub again.
            self.github_refresh();
        }
    }

    /// Uses `gh` instead of the one on `PATH` (tests).
    pub fn set_gh(&mut self, gh: gvade_core::github::Gh) {
        self.github.set_gh(gh);
    }

    /// Whether the CI of the active workspace is pending and due for another look (Q-317): the app asks on its
    /// tick, with whether the window has the focus.
    pub fn github_due(&self, now: std::time::Instant, focused: bool) -> bool {
        self.state.active_workspace().is_some_and(|root| {
            self.github.due(root, now, focused) || self.github.push_window_closed(root, now)
        })
    }

    /// The tick's reading of a pending CI.
    pub fn github_poll(&mut self, now: std::time::Instant, focused: bool) {
        if let Some(root) = self.state.active_workspace().map(Path::to_path_buf) {
            // The two minutes after a push ran out: this write draws the header again without "CI pending".
            self.github.close_push_window(&root, now);
            if self.github.due(&root, now, focused) {
                self.github_refresh();
            }
        }
    }

    /// What a read of `root` depends on, when it is the active workspace and its git state is read.
    fn github_inputs(&self, root: &Path) -> Option<Inputs> {
        if self.state.active_workspace() != Some(root) {
            return None;
        }
        let open = self.sessions.get(root)?;
        let git = open.git.as_ref()?;
        let status = git.status.as_ref().ok()?;
        let branch = match &status.head {
            gvade_core::git::Head::Branch(name) => Some(name.clone()),
            gvade_core::git::Head::Detached(_) => None,
        };
        // Only the branch's own upstream, `origin/<branch>`, counts as pushed (as `gvade_core`'s create says).
        let upstream = status
            .upstream
            .as_ref()
            .filter(|upstream| !upstream.gone)
            .map(|upstream| upstream.name.clone())
            .filter(|name| crate::github::own_upstream(branch.as_deref(), Some(name)));
        Some(Inputs {
            key: Key { branch, upstream },
            trusted: git.trusted,
            workflow: matches!(&open.status, Status::Ready(workspace) if workspace.uses_workflow),
        })
    }

    fn github_start(&mut self, root: &Path) {
        let Some(inputs) = self.github_inputs(root) else {
            return;
        };
        if let Some(job) = self.github.begin(root, inputs) {
            self.queue(Work::Github(Box::new(job)));
        }
    }

    fn github_done(&mut self, root: &Path, ticket: u64, result: ReadResult) {
        let current = self.github_inputs(root).map(|inputs| inputs.key);
        let restart = self.github.finish(
            root,
            ticket,
            result,
            current.as_ref(),
            std::time::Instant::now(),
            SystemTime::now(),
        );
        if restart {
            self.github_start(root);
        }
    }

    /// Shows the next open workspace (Ctrl+Tab).
    pub fn activate_next(&mut self) {
        self.state.activate_next();
        self.drop_stale_dialog();
        self.drop_stale_pane();
        self.show_active();
    }

    /// Shows the previous open workspace (Ctrl+Shift+Tab).
    pub fn activate_previous(&mut self) {
        self.state.activate_previous();
        self.drop_stale_dialog();
        self.drop_stale_pane();
        self.show_active();
    }

    fn show_active(&mut self) {
        if !self.sessions.is_empty() {
            self.screen = Screen::Workspace;
            self.save();
            if let Some(root) = self.state.active_workspace().map(Path::to_path_buf) {
                self.github.want(&root);
                self.github_start(&root);
                self.pulls_reread(&root);
            }
        }
    }

    /// Shows the welcome screen; each time, the repos folders are listed again and the recent list looked at (Q-92).
    pub fn show_welcome(&mut self) {
        self.screen = Screen::Welcome;
        self.cleanup = None;
        // Their dialogs show over a workspace only; left open, they would still take the keyboard.
        self.gpu = None;
        self.traces = None;
        self.round += 1;
        self.listings.clear();
        self.folder_errors.clear();
        self.queue(Work::Presences {
            state: self.state.clone(),
            round: self.round,
        });
        for folder in self.state.repos_folders().to_vec() {
            self.queue_listing(folder);
        }
    }

    /// Looks again at the active workspace (F5 and window focus). While a scan of it is on its way, however often this
    /// is asked, one more follows the answer.
    pub fn refresh(&mut self) {
        let Some(root) = self.state.active_workspace().map(Path::to_path_buf) else {
            self.changes_epoch += 1;
            return;
        };
        self.github.want(&root);
        self.refresh_workspace(&root);
    }

    /// [`Self::refresh`] for the open workspace at `root`: its git state, tree and open file are read again. Every
    /// job that changes a checkout ends by calling this. It does not read GitHub: only opening, switching,
    /// [`Self::refresh`] and a push do (T12 done-when 12).
    pub fn refresh_workspace(&mut self, root: &Path) {
        self.changes_epoch += 1;
        match self.sessions.get_mut(root) {
            Some(session) if session.loading => session.again = true,
            _ => self.queue_scan(root),
        }
    }

    /// Starts `action` on the active workspace; a second one while one runs is refused, saying which.
    pub fn run_git(&mut self, action: GitAction) {
        self.start_git(action, None);
    }

    fn start_git(&mut self, action: GitAction, agreed: Option<(String, String)>) {
        let Some(root) = self.state.active_workspace().map(Path::to_path_buf) else {
            return;
        };
        let Some(session) = self.sessions.get_mut(&root) else {
            return;
        };
        session.actions.diverged = None;
        if let Some(running) = session.actions.running.as_ref() {
            let running = running.job_name().to_owned();
            let why = JobError::Busy { running }.to_string();
            self.git_refused(&root, Some(action), why);
            return;
        }
        // An accept, reject, undo or commit in the same checkout is on its way: a job would race it (finding B2d).
        if self.acting.contains(&Self::workspace_key(&root)) {
            self.git_refused(&root, Some(action), strings::GIT_WAITS_CHANGES().to_owned());
            return;
        }
        let merging = match &action {
            GitAction::MergeSession { id, .. } | GitAction::CommitLedger { id } => {
                match self
                    .state
                    .session(id)
                    .filter(|one| one.workspace_root == root)
                {
                    Some(record) => Some(Box::new(MergeTarget {
                        record: record.clone(),
                        state: self.state.clone(),
                    })),
                    None => {
                        self.git_refused(
                            &root,
                            Some(action),
                            strings::MERGE_NO_SESSION().to_owned(),
                        );
                        return;
                    }
                }
            }
            _ => None,
        };
        if matches!(action, GitAction::MergeSession { .. }) {
            self.ledger_offer = None;
        }
        let Some(session) = self.sessions.get_mut(&root) else {
            return;
        };
        self.tickets += 1;
        let output = GitOutput::default();
        session.actions = GitActions {
            running: Some(action.clone()),
            strip_open: session.actions.strip_open,
            output: output.clone(),
            ticket: self.tickets,
            ..GitActions::default()
        };
        let work = Work::GitRun {
            root,
            ticket: self.tickets,
            action,
            agreed,
            merging,
            gate: self.trust.clone(),
            jobs: self.git_jobs.clone(),
            output,
        };
        self.queue(work);
    }

    /// The last check of the active workspace that said how it went, with the commit it ran on (Q-273).
    pub fn last_check(&self) -> Option<CheckReport> {
        self.git_jobs.last_check(&self.active()?.root)
    }

    /// Whether the terminal panel is open; not remembered between runs.
    pub fn terminal_open(&self) -> bool {
        self.terminal_open
    }

    /// Opens or closes the terminal panel (Ctrl+` and the job strip's button).
    pub fn toggle_terminal(&mut self) {
        self.terminal_open = !self.terminal_open;
    }

    /// The place whose terminal the panel shows, with its name: the open session's worktree, else the active
    /// workspace's root; `None` with neither.
    pub fn terminal_place(&self) -> Option<(Place, &str)> {
        let session = self
            .opened_session()
            .and_then(|open| self.state.session(&open.id));
        if let Some(record) = session {
            return Some((Place::Session(record.worktree.clone()), &record.name));
        }
        let open = self.active()?;
        Some((Place::Workspace(open.root.clone()), &open.name))
    }

    /// The terminal of `place`, or why it did not start; `None` until it is shown for the first time.
    pub fn terminal(&self, place: &Place) -> Option<&Result<TerminalHandle, String>> {
        self.terminals.get(place)
    }

    /// Keeps what starting the terminal of `place` came to.
    pub fn add_terminal(&mut self, place: Place, started: Result<TerminalHandle, String>) {
        self.terminals.insert(place, started);
    }

    /// Whether the shell of session `id`'s terminal is running; its removal or forgetting ends it first (Q-300).
    pub fn session_terminal_alive(&self, id: &str) -> bool {
        self.state.session(id).is_some_and(|record| {
            matches!(
                self.terminals.get(&Place::Session(record.worktree.clone())),
                Some(Ok(handle)) if handle.process_id().is_some()
            )
        })
    }

    /// The pid of the shell of the terminal of the session worktree `worktree`, when it is alive: the job that
    /// removes the worktree ends it, and only once git will not refuse (Q-300).
    fn session_terminal_pid(&self, worktree: &Path) -> Option<u32> {
        let Some(Ok(handle)) = self.terminals.get(&Place::Session(worktree.to_path_buf())) else {
            return None;
        };
        handle.process_id()
    }

    /// Drops the terminal of the session worktree `worktree`, its backend first.
    fn drop_session_terminal(&mut self, worktree: &Path) {
        if let Some(Ok(handle)) = self
            .terminals
            .remove(&Place::Session(worktree.to_path_buf()))
        {
            handle.end();
        }
    }

    /// Ends every terminal without asking (Q-299): all are hung up first, then waited for, killed after the grace.
    fn end_terminals(&mut self) {
        let mut pids = Vec::new();
        for handle in self.terminals.values().filter_map(|one| one.as_ref().ok()) {
            if let Some(pid) = handle.process_id() {
                terminal::hangup(pid);
                pids.push(pid);
            }
            handle.end();
        }
        terminal::end_all(&pids, terminal::GRACE);
    }

    /// Remembers the height of the terminal panel, in logical pixels.
    pub fn set_terminal_height(&mut self, height: u32) {
        self.state.set_terminal_height(height);
        self.save();
    }

    /// Opens or folds the job strip of the active workspace.
    pub fn toggle_job_strip(&mut self) {
        if let Some(session) = self.ready() {
            session.actions.strip_open = !session.actions.strip_open;
        }
    }

    /// Cancels the git job the active workspace runs: its process group is killed and its result says so.
    pub fn cancel_git(&mut self) {
        if let Some(open) = self.active().filter(|open| open.actions.running.is_some()) {
            open.actions.output.cancel();
        }
    }

    /// Whether a running job wrote lines the interface has not been told of.
    pub fn git_output_changed(&self) -> bool {
        self.sessions
            .values()
            .any(|open| open.actions.output.total() != open.actions.shown)
    }

    /// Tells the interface of the lines written since; says whether there were any.
    pub fn pump_git_output(&mut self) -> bool {
        let mut changed = false;
        for open in self.sessions.values_mut() {
            let total = open.actions.output.total();
            if total != open.actions.shown {
                open.actions.shown = total;
                changed = true;
            }
        }
        changed
    }

    /// Opens or closes the branch menu of the active workspace.
    pub fn toggle_branch_menu(&mut self) {
        if let Some(session) = self.ready() {
            session.actions.menu_open = !session.actions.menu_open;
        }
    }

    /// Opens or closes the Git menu of the active workspace.
    pub fn toggle_git_menu(&mut self) {
        if let Some(session) = self.ready() {
            session.actions.git_menu_open = !session.actions.git_menu_open;
        }
    }

    /// The person said yes to merging what diverged.
    pub fn confirm_merge(&mut self) {
        let agreed = self
            .active()
            .and_then(|open| open.actions.diverged.as_ref())
            .map(|found| (found.branch.clone(), found.upstream.clone()));
        if agreed.is_some() {
            self.start_git(GitAction::MergeDiverged, agreed);
        }
    }

    /// The person said no: nothing is merged.
    pub fn cancel_merge(&mut self) {
        if let Some(session) = self.ready() {
            session.actions.diverged = None;
        }
    }

    /// Opens the trust dialog for the active workspace's git operations.
    pub fn ask_git_trust(&mut self) {
        let Some(root) = self.state.active_workspace().map(Path::to_path_buf) else {
            return;
        };
        match self.trust.clone() {
            TrustGate::Store(store) => self.queue(Work::GitAsk { root, store }),
            TrustGate::Unavailable(reason) => self.git_refused(&root, None, reason),
            TrustGate::Off => {
                self.git_refused(&root, None, strings::TRUST_GATE_OFF().to_owned());
            }
        }
    }

    fn git_refused(&mut self, root: &Path, action: Option<GitAction>, why: String) {
        if let Some(session) = self.sessions.get_mut(root) {
            session.actions.result = Some(GitResult {
                action,
                failure: Some(why),
                undoable: false,
            });
        }
    }

    fn git_done(&mut self, root: &Path, ticket: u64, action: GitAction, done: GitDone) {
        if let Some(session) = self.sessions.get_mut(root)
            && session.actions.ticket == ticket
        {
            session.actions.running = None;
            match done {
                GitDone::LedgerDirty(why) => {
                    if let GitAction::MergeSession { id, .. } = &action {
                        self.ledger_offer = Some(id.clone());
                    }
                    session.actions.result = Some(GitResult {
                        action: Some(action),
                        failure: Some(why),
                        undoable: false,
                    });
                }
                GitDone::Ended(failure, undoable) => {
                    if failure.is_none() && matches!(action, GitAction::Push) {
                        self.github.pushed(root, std::time::Instant::now());
                        self.github.want(root);
                    }
                    if failure.is_none() && matches!(action, GitAction::CommitLedger { .. }) {
                        // Merge is pressed again by the person: the offer is spent.
                        self.ledger_offer = None;
                    }
                    session.actions.result = Some(GitResult {
                        action: Some(action),
                        failure,
                        undoable,
                    });
                }
                GitDone::Diverged(found) => {
                    session.actions.result = None;
                    session.actions.diverged = Some(found);
                }
                GitDone::Merged(failure, undoable, forgotten) => {
                    // The box closes once the merge is in; a refusal stays in it for the person to read.
                    if failure.is_none() {
                        self.merge_open = None;
                    }
                    session.actions.result = Some(GitResult {
                        action: Some(action),
                        failure,
                        undoable,
                    });
                    if forgotten.is_some_and(|id| self.state.forget_missing_session(&id)) {
                        self.save();
                        self.drop_stale_pane();
                    }
                    if self.cleanup.as_ref().is_some_and(|view| view.root == root) {
                        self.load_cleanup();
                    }
                }
            }
        }
        self.refresh_workspace(root);
    }

    /// Opens the merge box of session `id` in the cleanup view, or closes it when it is the one open.
    pub fn toggle_merge_box(&mut self, id: &str) {
        self.merge_open = (self.merge_open.as_deref() != Some(id)).then(|| id.to_owned());
        self.ledger_offer = None;
    }

    /// The session whose merge the core refused because the metrics ledger is the only dirty path: its box offers to
    /// commit the ledger.
    pub fn ledger_offer(&self) -> Option<&str> {
        self.ledger_offer.as_deref()
    }

    /// Commits the metrics ledger of the active workspace so that session `id` can be merged, as a git job. It does
    /// not merge: the person presses Merge again.
    pub fn commit_ledger(&mut self, id: &str) {
        self.run_git(GitAction::CommitLedger { id: id.to_owned() });
    }

    /// The session whose merge box the cleanup view shows.
    pub fn merge_open(&self) -> Option<&str> {
        self.merge_open.as_deref()
    }

    /// The message a merge box of session `id` starts with.
    pub fn merge_prefill(&self, id: &str) -> String {
        self.state
            .session(id)
            .map(|record| merge_message(&record.workspace_root, &record.branch))
            .unwrap_or_default()
    }

    /// Merges session `id` into its workspace's checkout with `message`, as a git job.
    pub fn merge_session(&mut self, id: &str, message: String) {
        let id = id.to_owned();
        self.run_git(GitAction::MergeSession { id, message });
    }

    /// Records that the person asked for the active workspace's Changes view.
    pub fn request_changes_view(&mut self) {
        self.close_pulls_view();
        if let Some(session) = self.ready() {
            session.changes_requested = true;
        }
        self.changes_epoch += 1;
    }

    /// Leaves the workspace's Changes view for the file view.
    pub fn close_changes_view(&mut self) {
        if let Some(session) = self.ready() {
            session.changes_requested = false;
        }
    }

    /// The key under which the Changes view of the workspace at `root` keeps its status, commit box and undo, apart
    /// from every session's id.
    pub fn workspace_key(root: &Path) -> String {
        format!("{WORKSPACE_KEY}{}", root.display())
    }

    /// The workspace a [`Self::workspace_key`] names.
    fn workspace_of(id: &str) -> Option<PathBuf> {
        id.strip_prefix(WORKSPACE_KEY).map(PathBuf::from)
    }

    /// Whether a git job (pull, merge, check, switch…) runs in the workspace at `root`: its checkout's changes are
    /// not acted on then.
    fn job_runs(&self, root: &Path) -> bool {
        self.sessions
            .get(root)
            .is_some_and(|open| open.actions.running.is_some())
    }

    /// Whether a turn runs in session `id` (working or needs input): its changes are not acted on then.
    fn turn_runs(&self, id: &str) -> bool {
        self.live.get(id).is_some_and(|live| {
            live.would_interrupt() || self.requests.get(id).and_then(Requests::front).is_some()
        })
    }

    /// What the Changes tab of session `id` needs to know besides the changes (T9 done-when 12-13).
    pub fn changes_status(&self, id: &str) -> ChangesStatus {
        if let Some(root) = Self::workspace_of(id) {
            let trusted = self
                .sessions
                .get(&root)
                .and_then(|open| open.git.as_ref())
                .is_some_and(|git| git.trusted);
            return ChangesStatus {
                epoch: self.changes_epoch,
                blocked: self.job_runs(&root),
                busy: self.acting.contains(id),
                removing: false,
                undo: self.undoable.get(id) == Some(&false),
                error: self.change_errors.get(id).cloned(),
                untrusted: !trusted,
            };
        }
        let ended = self
            .state
            .session(id)
            .is_some_and(|record| record.ended.is_some());
        ChangesStatus {
            epoch: self.changes_epoch,
            blocked: self.turn_runs(id),
            busy: self.acting.contains(id),
            removing: self.removing.as_deref() == Some(id),
            // A reject made while the session ran is forgotten when it ends.
            undo: self.undoable.get(id) == Some(&ended),
            error: self.change_errors.get(id).cloned(),
            untrusted: false,
        }
    }

    /// Claims an action on the changes of session `id` and gives its worktree and name; `None` while a turn runs,
    /// while another action of the session or the removal of its worktree is on its way, or when there is no such
    /// session.
    pub fn begin_change(&mut self, id: &str) -> Option<(PathBuf, String)> {
        if let Some(root) = Self::workspace_of(id) {
            // The workspace's own checkout: no turn runs in it and nothing removes it, but a git job may.
            if self.acting.contains(id) || self.job_runs(&root) {
                return None;
            }
            self.acting.insert(id.to_owned());
            self.change_errors.remove(id);
            return Some((root, String::new()));
        }
        let removing = self.removing.as_deref() == Some(id);
        if self.turn_runs(id) || self.acting.contains(id) || removing {
            return None;
        }
        let record = self.state.session(id)?;
        let target = (record.worktree.clone(), record.name.clone());
        self.acting.insert(id.to_owned());
        self.change_errors.remove(id);
        Some(target)
    }

    /// The trust gate and the workspace of session `id`, for the proof a git operation in its worktree needs
    /// ([`sessions::git_trust`]); the workspace is empty for an unknown session, which the gate then refuses.
    pub fn session_trust(&self, id: &str) -> (TrustGate, PathBuf) {
        if let Some(root) = Self::workspace_of(id) {
            return (self.trust.clone(), root);
        }
        let workspace = self
            .state
            .session(id)
            .map(|record| record.workspace_root.clone())
            .unwrap_or_default();
        (self.trust.clone(), workspace)
    }

    /// Takes in the end of the action claimed by [`Model::begin_change`]. The tab reads the changes again whatever
    /// happened; a change that was out of date says nothing, any other failure is shown.
    pub fn finish_change(&mut self, id: &str, kind: ChangeKind, result: Result<(), ActionError>) {
        self.acting.remove(id);
        self.changes_epoch += 1;
        if let Some(root) = Self::workspace_of(id) {
            // The header's count and the tree's marks follow the checkout.
            self.refresh_workspace(&root);
        }
        match result {
            Ok(()) if kind == ChangeKind::Reject => {
                let ended = self
                    .state
                    .session(id)
                    .is_some_and(|record| record.ended.is_some());
                self.undoable.insert(id.to_owned(), ended);
            }
            Ok(()) if kind == ChangeKind::Undo => {
                self.undoable.remove(id);
            }
            Ok(()) | Err(ActionError::Stale { .. }) => {}
            Err(error) => {
                self.change_errors.insert(id.to_owned(), error.to_string());
            }
        }
    }

    /// The commit box of session `id`.
    pub fn commit_box(&self, id: &str) -> CommitBox {
        self.commit_boxes.get(id).cloned().unwrap_or_default()
    }

    /// What the person wrote in the commit box of session `id`.
    pub fn set_commit_message(&mut self, id: &str, message: String) {
        self.commit_boxes.entry(id.to_owned()).or_default().message = message;
    }

    /// Offers the prefilled message read with the changes: it replaces only a message the person did not edit.
    pub fn offer_commit_message(&mut self, id: &str, prefill: String) {
        let draft = self.commit_boxes.entry(id.to_owned()).or_default();
        if draft.message == draft.prefill && draft.message != prefill {
            draft.message.clone_from(&prefill);
            draft.revision += 1;
        }
        draft.prefill = prefill;
    }

    /// Claims a commit in session `id` like any other action on its changes ([`Model::begin_change`]) and gives its
    /// worktree and the message to commit with; `None` also for a blank message.
    pub fn begin_commit(&mut self, id: &str) -> Option<(PathBuf, String)> {
        let message = self.commit_boxes.get(id)?.message.clone();
        if message.trim().is_empty() {
            return None;
        }
        let (worktree, _) = self.begin_change(id)?;
        let draft = self.commit_boxes.get_mut(id)?;
        draft.committing = true;
        draft.failure = None;
        Some((worktree, message))
    }

    /// Takes in the end of the commit claimed by [`Model::begin_commit`]. The tab reads the changes again; a commit
    /// made empties the box for the next prefill, a failed one keeps the message and says why.
    pub fn finish_commit(&mut self, id: &str, result: Result<(), String>) {
        self.acting.remove(id);
        self.changes_epoch += 1;
        if let Some(root) = Self::workspace_of(id) {
            self.refresh_workspace(&root);
        }
        let draft = self.commit_boxes.entry(id.to_owned()).or_default();
        draft.committing = false;
        match result {
            Ok(()) => {
                draft.message.clear();
                draft.prefill.clear();
                draft.revision += 1;
            }
            Err(output) => draft.failure = Some(output_tail(output)),
        }
    }

    /// Opens or folds the workflow band of the active workspace.
    pub fn toggle_band(&mut self) {
        if let Some(session) = self.ready() {
            session.band_open = !session.band_open;
        }
    }

    /// Answers the open question `number` of the workspace at `root` with `text` (T37). While that question is being
    /// answered, or when the workspace is not open, it does nothing.
    pub fn answer(&mut self, root: &Path, number: u64, text: &str) {
        let Some(session) = self.sessions.get_mut(root) else {
            return;
        };
        if session.is_answering(number) {
            return;
        }
        self.tickets += 1;
        let ticket = self.tickets;
        session.answering.insert(number, Answering::Writing(ticket));
        self.queue(Work::Write {
            root: root.to_path_buf(),
            ticket,
            number,
            text: text.to_owned(),
        });
    }

    /// Selects a visible row of the active tree without opening anything, for the keyboard to move from it.
    pub fn select_row(&mut self, path: &Path) {
        if let Some(session) = self.ready() {
            session.tree.select(path);
        }
    }

    /// A click on a row of the active tree: selects it, then opens or closes a folder, or shows a file.
    pub fn activate_row(&mut self, path: &Path) {
        let Some(session) = self.ready() else { return };
        if !session.tree.select(path) {
            return;
        }
        let rows = session.tree.rows();
        match session.tree.selected_index().map(|row| rows[row].kind) {
            Some(Kind::Folder) => session.tree.toggle(path),
            Some(Kind::File) => {
                // A file asked for is shown where the Changes view was.
                session.changes_requested = false;
                session.show(read(&session.root, path.to_path_buf()));
                self.close_pulls_view();
            }
            None => {}
        }
    }

    /// A keyboard move in the active tree.
    pub fn tree_move(&mut self, movement: Move) {
        let Some(session) = self.ready() else { return };
        if let Some(path) = session.tree.apply(movement) {
            session.show(read(&session.root, path));
        }
    }

    /// Takes a repository out of the recent list; it stays open if it is.
    pub fn remove_recent(&mut self, path: &Path) {
        self.state.remove_recent(path);
        self.save();
    }

    /// Adds a repos folder, once; on the welcome screen it is listed at once.
    pub fn add_repos_folder(&mut self, folder: PathBuf) {
        if self.state.repos_folders().contains(&folder) {
            return;
        }
        self.state.add_repos_folder(folder.clone());
        if self.screen == Screen::Welcome {
            self.queue_listing(folder);
        }
        self.save();
    }

    pub fn remove_repos_folder(&mut self, folder: &Path) {
        self.state.remove_repos_folder(folder);
        self.listings.remove(folder);
        self.folder_errors.remove(folder);
        self.save();
    }

    /// The active workspace, if its tree and files can be used.
    fn ready(&mut self) -> Option<&mut OpenWorkspace> {
        let session = self.sessions.get_mut(self.state.active_workspace()?)?;
        matches!(session.status, Status::Ready(_)).then_some(session)
    }

    fn add_session(&mut self, root: &Path, status: Status) {
        let name = root.file_name().unwrap_or(root.as_os_str());
        let session = OpenWorkspace {
            root: root.to_path_buf(),
            name: name.to_string_lossy().into_owned(),
            status,
            git: None,
            marks: TreeMarks::default(),
            changes_requested: false,
            tree: TreeState::default(),
            tree_error: None,
            file: None,
            file_revision: 0,
            card: None,
            band_open: false,
            actions: GitActions::default(),
            answering: BTreeMap::new(),
            card_ticket: 0,
            loading: false,
            ticket: 0,
            again: false,
        };
        self.sessions.insert(root.to_path_buf(), session);
    }

    fn queue(&mut self, work: Work) {
        self.jobs.push(Job {
            git: Arc::clone(&self.git),
            work,
        });
    }

    fn queue_scan(&mut self, root: &Path) {
        let Some(session) = self.sessions.get_mut(root) else {
            return;
        };
        self.tickets += 1;
        session.ticket = self.tickets;
        session.card_ticket = self.tickets;
        session.loading = true;
        session.again = false;
        let file = session.file.as_ref().map(|file| file.path.clone());
        self.queue(Work::Scan {
            root: root.to_path_buf(),
            ticket: self.tickets,
            file,
            gate: TrustGate::Off,
        });
    }

    fn queue_listing(&mut self, folder: PathBuf) {
        self.queue(Work::Repos {
            folder,
            round: self.round,
        });
    }

    /// An answer was written or refused: a refusal is told, also when its workspace is closed, and the card is read
    /// again.
    fn answered(
        &mut self,
        root: &Path,
        ticket: u64,
        number: u64,
        written: Result<(), AnswerError>,
    ) {
        if let Err(error) = written {
            let name = root.file_name().unwrap_or(root.as_os_str());
            let notice = strings::not_answered(&name.to_string_lossy(), number, &error);
            self.notices.push(notice);
        }
        let Some(session) = self.sessions.get_mut(root) else {
            return;
        };
        // A workspace closed and opened again has none of the answers of before.
        if session.answering.get(&number) == Some(&Answering::Writing(ticket)) {
            session.answering.insert(number, Answering::Rereading);
        }
        if session.card.is_none() {
            // The scan on its way may have read the files before the write.
            session.again |= session.loading;
            session.read_done();
            return;
        }
        let branch = match &session.status {
            Status::Ready(workspace) => branch_of(workspace).map(str::to_owned),
            _ => None,
        };
        self.tickets += 1;
        session.card_ticket = self.tickets;
        self.queue(Work::Card {
            root: root.to_path_buf(),
            ticket: self.tickets,
            branch,
        });
    }

    fn scanned(&mut self, root: &Path, ticket: u64, found: Result<Box<Scanned>, Unopened>) {
        let Some(session) = self.sessions.get_mut(root) else {
            return;
        };
        if session.ticket != ticket {
            return;
        }
        session.loading = false;
        let again = std::mem::take(&mut session.again);
        // A card asked for after this scan is newer than anything it read.
        let newest = ticket >= session.card_ticket;
        // Without a card to wait for, no question is left waiting for this reading.
        if newest && found.is_err() {
            session.read_done();
        }
        match found {
            Ok(scanned) => {
                if newest {
                    session.take_card(scanned.card);
                }
                session.status = Status::Ready(scanned.workspace);
                session.marks = TreeMarks::of(&scanned.git);
                session.git = Some(scanned.git);
                match scanned.tree {
                    Ok(tree) => {
                        session.tree.refresh(tree);
                        session.tree_error = None;
                    }
                    Err(why) => session.tree_error = Some(why),
                }
                // Another file may have been opened meanwhile.
                if let Some(file) = scanned.file
                    && session.file.as_ref().is_some_and(|f| f.path == file.path)
                {
                    session.show(file);
                }
            }
            Err(Unopened::Missing) => {
                session.status = Status::Missing;
                session.git = None;
                session.marks = TreeMarks::default();
            }
            Err(Unopened::Unverified { reason }) => {
                session.status = Status::Unverified(reason);
                session.git = None;
                session.marks = TreeMarks::default();
            }
        }
        if again {
            self.queue_scan(root);
        }
        if self.github.wanted(root) {
            self.github_start(root);
        }
    }

    /// Starts a session off the UI thread: the job that [`Self::take_jobs`] hands over does the blocking work, and
    /// its answer adds the session. Returns the ticket to read the outcome with, [`Self::start_state`].
    pub fn start_session(&mut self, request: StartRequest) -> u64 {
        self.start_tickets += 1;
        let ticket = self.start_tickets;
        self.starts.insert(ticket, StartState::Starting);
        let id = sessions::new_session_id(SystemTime::now());
        let trust = self.trust.clone();
        self.queue(Work::StartSession {
            id,
            ticket,
            request,
            trust,
        });
        ticket
    }

    /// Sets whether starting a session asks the trust gate first; the app sets [`sessions::trust_gate`].
    pub fn set_trust(&mut self, trust: TrustGate) {
        self.trust = trust;
    }

    /// The trust dialog, while a start waits for the person to trust its workspace.
    pub fn trust_dialog(&self) -> Option<&TrustDialog> {
        let start = self.trust_ask.as_ref().map(|ask| &ask.dialog);
        start.or(self.git_ask.as_ref().map(|(_, _, dialog)| dialog))
    }

    /// Whether accepting the trust dialog also starts the session it held back.
    pub fn trust_dialog_starts(&self) -> bool {
        self.trust_ask.is_some()
    }

    /// Trusts exactly the list the dialog showed, then checks again and starts the session it held back (or asks
    /// again, when a file changed meanwhile).
    pub fn trust_workspace(&mut self) {
        let Some(ask) = self.trust_ask.take() else {
            if let Some((root, shown, _)) = self.git_ask.take()
                && let TrustGate::Store(store) = self.trust.clone()
            {
                self.queue(Work::GitRecord { root, shown, store });
            }
            return;
        };
        let open = self.sessions.contains_key(ask.prepared.root());
        let work = match self.trust.clone() {
            // Its workspace was closed meanwhile: nothing starts there.
            TrustGate::Store(store) if open => Work::Trust {
                ticket: ask.ticket,
                prepared: ask.prepared,
                shown: ask.shown,
                store,
            },
            _ => Work::Discard {
                ticket: ask.ticket,
                prepared: ask.prepared,
                reason: strings::TRUST_CANCELLED().to_owned(),
            },
        };
        self.queue(work);
    }

    /// Closes the trust dialog: its session does not start (its worktree and branch are taken back), and those
    /// running go on.
    pub fn cancel_trust(&mut self) {
        if let Some(ask) = self.trust_ask.take() {
            self.queue(Work::Discard {
                ticket: ask.ticket,
                prepared: ask.prepared,
                reason: strings::TRUST_CANCELLED().to_owned(),
            });
        } else {
            self.git_ask = None;
        }
    }

    /// Replaces the agents the dialog offers.
    pub fn set_agents(&mut self, agents: Vec<Offered>) {
        self.agents = agents;
    }

    /// The new-session dialog, when open.
    pub fn new_session(&self) -> Option<&NewSession> {
        self.new_session.as_ref()
    }

    /// Opens the dialog for the workspace at `root`; nothing when it is not a usable workspace or one is open.
    pub fn open_new_session(&mut self, root: &Path) {
        let ready = self
            .sessions
            .get(root)
            .is_some_and(|open| matches!(open.status, Status::Ready(_)));
        if !ready || self.new_session.is_some() {
            return;
        }
        self.tickets += 1;
        let ticket = self.tickets;
        self.new_session = Some(NewSession {
            root: root.to_path_buf(),
            suggested: String::new(),
            base: String::new(),
            notices: Vec::new(),
            agents: self
                .agents
                .iter()
                .map(|agent| (agent.id.to_owned(), agent.name))
                .collect(),
            preview_ticket: Some(ticket),
            ticket: None,
            error: None,
        });
        self.queue(Work::Preview {
            root: root.to_path_buf(),
            ticket,
        });
    }

    fn previewed(&mut self, root: &Path, ticket: u64, suggested: String, seen: &Preview) {
        let Some(dialog) = self
            .new_session
            .as_mut()
            .filter(|dialog| dialog.preview_ticket == Some(ticket) && dialog.root == root)
        else {
            return;
        };
        dialog.preview_ticket = None;
        dialog.suggested = suggested;
        dialog.base = match (&seen.branch, &seen.hash) {
            (Some(branch), Some(hash)) => format!("{branch} ({hash})"),
            (None, Some(hash)) => strings::detached(hash),
            (Some(branch), None) => branch.clone(),
            (None, None) => String::new(),
        };
        dialog.notices = seen.notices.iter().map(ToString::to_string).collect();
    }

    /// The cleanup view, when open.
    pub fn cleanup(&self) -> Option<&Cleanup> {
        self.cleanup.as_ref()
    }

    /// Shows the workspace at `root`, opens its cleanup view and reads its ended sessions in a job; nothing when it is
    /// not a usable workspace. Opened again, it reads again.
    pub fn open_cleanup(&mut self, root: &Path) {
        let ready = self
            .sessions
            .get(root)
            .is_some_and(|open| matches!(open.status, Status::Ready(_)));
        if !ready {
            return;
        }
        self.switch(root);
        self.cleanup = Some(Cleanup {
            root: root.to_path_buf(),
            rows: Vec::new(),
            unrecorded: Vec::new(),
            loading: true,
            error: None,
            confirm: None,
            refused: None,
            stale: Vec::new(),
            ticket: 0,
        });
        self.load_cleanup();
    }

    /// Reads (again) what the open cleanup view shows; an older read in flight is then ignored.
    fn load_cleanup(&mut self) {
        let Some(view) = self.cleanup.as_mut() else {
            return;
        };
        self.tickets += 1;
        let ticket = self.tickets;
        view.ticket = ticket;
        view.loading = true;
        view.error = None;
        let root = view.root.clone();
        let records: Vec<SessionRecord> = self
            .state
            .sessions()
            .iter()
            .filter(|record| record.workspace_root == root)
            .cloned()
            .collect();
        let pulls = self.pull_source(&root);
        self.queue(Work::Cleanup {
            root,
            ticket,
            records,
            pulls,
        });
    }

    /// The `gh` and repo the GitHub model holds for the workspace at `root`.
    fn pull_source(&self, root: &Path) -> crate::github_pulls::PullSource {
        crate::github_pulls::PullSource {
            gh: self.github.gh(),
            repo: self.github.of(root).and_then(|one| one.repo.data.clone()),
        }
    }

    /// Closes the cleanup view.
    pub fn close_cleanup(&mut self) {
        self.merge_open = None;
        self.cleanup = None;
    }

    /// Esc: drops the pending confirmation, else closes the view.
    pub fn escape_cleanup(&mut self) {
        match self.cleanup.as_mut() {
            Some(view) if view.confirm.is_some() => view.confirm = None,
            _ => self.cleanup = None,
        }
    }

    /// Closes the cleanup view and opens the pane of session `id` on its Changes tab, read again (T9 done-when 10).
    pub fn show_changes(&mut self, id: &str) {
        self.close_cleanup();
        self.open_session(id);
        if self.opened_session().is_some_and(|open| open.id == id) {
            self.changes_asked = true;
            self.changes_epoch += 1;
        }
    }

    /// Whether the pane was asked to show its Changes tab and has not taken it.
    pub fn changes_asked(&self) -> bool {
        self.changes_asked
    }

    /// Takes the ask of [`Self::show_changes`].
    pub fn take_changes_ask(&mut self) {
        self.changes_asked = false;
    }

    /// Whether a removal is running.
    pub fn removing(&self) -> bool {
        self.removing.is_some()
    }

    /// Whether an unlock is running.
    pub fn unlocking(&self) -> bool {
        self.unlocking
    }

    /// Forgets the listed session with this id when its worktree is gone: git's entry off the UI thread, then the
    /// record; one at a time, with removals. A worktree that came back is told. Not while its changes are acted on.
    pub fn forget_session(&mut self, id: &str) {
        if self.acting.contains(id) {
            return;
        }
        let (None, Some(view)) = (
            &self.removing,
            self.cleanup.as_mut().filter(|view| view.confirm.is_none()),
        ) else {
            return;
        };
        if !view.rows.iter().any(|row| row.id == id && row.gone) {
            return;
        }
        let Some(record) = self.state.session(id).filter(|one| one.ended.is_some()) else {
            return;
        };
        view.refused = None;
        let ticket = view.ticket;
        let record = Box::new(record.clone());
        let ended = self.session_terminal_pid(&record.worktree);
        self.removing = Some(id.to_owned());
        self.queue(Work::Forget {
            record,
            ticket,
            ended,
        });
    }

    /// The record goes only after git's entry is gone (or was never there); a refusal or an error keeps it.
    fn forgotten(
        &mut self,
        record: &SessionRecord,
        ticket: u64,
        result: Result<ForgetOutcome, String>,
    ) {
        self.removing = None;
        let root = &record.workspace_root;
        let told = match result {
            Ok(ForgetOutcome::Forgotten) if self.state.forget_missing_session(&record.id) => {
                self.drop_session_terminal(&record.worktree);
                self.save();
                self.drop_stale_pane();
                if let Some(view) = self.cleanup.as_mut().filter(|view| &view.root == root) {
                    view.rows.retain(|row| row.id != record.id);
                }
                None
            }
            // A refusal reaches only the view that asked for it; an error, the view of that workspace.
            Ok(ForgetOutcome::Locked { reason }) => {
                let stale = self.cleanup.as_ref().is_some_and(|view| {
                    view.stale
                        .iter()
                        .any(|lock| same_worktree(&lock.worktree, &record.worktree))
                });
                Some((
                    strings::cleanup_forget_locked(&record.name, reason.as_deref(), stale),
                    true,
                ))
            }
            Ok(_) => Some((strings::cleanup_not_forgotten(&record.name), true)),
            Err(error) => Some((error, false)),
        };
        match self.cleanup.as_mut().filter(|view| &view.root == root) {
            Some(view) => {
                if let Some((text, refusal)) = told
                    && (!refusal || view.ticket == ticket)
                {
                    view.refused = Some(text);
                }
                self.load_cleanup();
            }
            None => self
                .notices
                .extend(told.filter(|(_, refusal)| !refusal).map(|(text, _)| text)),
        }
    }

    /// Unlocks the stale lock listed for this worktree, off the UI thread; one at a time.
    pub fn unlock_stale_lock(&mut self, worktree: &Path) {
        if self.unlocking {
            return;
        }
        let Some(view) = self.cleanup.as_mut().filter(|view| view.confirm.is_none()) else {
            return;
        };
        let Some(lock) = view
            .stale
            .iter()
            .find(|lock| lock.worktree == worktree)
            .cloned()
        else {
            return;
        };
        view.refused = None;
        let (root, ticket) = (view.root.clone(), view.ticket);
        self.unlocking = true;
        let created = self.state.session(&lock.session_id).map(|one| one.created);
        self.queue(Work::Unlock {
            root,
            lock,
            created,
            ticket,
        });
    }

    /// An unlock's answer reaches only the view that asked for it; the list is read again either way.
    fn unlocked(&mut self, root: &Path, ticket: u64, result: Result<UnlockOutcome, String>) {
        self.unlocking = false;
        let Some(view) = self
            .cleanup
            .as_mut()
            .filter(|view| view.ticket == ticket && view.root == root)
        else {
            return;
        };
        match result {
            Ok(UnlockOutcome::Unlocked | UnlockOutcome::NotLocked) => {}
            Ok(UnlockOutcome::HeldByOther { reason }) => {
                view.refused = Some(strings::cleanup_unlock_refused(reason.as_deref()));
            }
            Err(error) => view.refused = Some(error),
        }
        self.load_cleanup();
    }

    /// Removes the listed session with this id; refused, the view asks before forcing it.
    pub fn remove_session(&mut self, id: &str) {
        let listed = self
            .cleanup
            .as_ref()
            .is_some_and(|view| view.confirm.is_none() && view.rows.iter().any(|row| row.id == id));
        if listed {
            self.queue_removal(id, false);
        }
    }

    /// The forced removal, only of the session the confirmation on screen names.
    pub fn confirm_removal(&mut self, id: &str) {
        let asked = self
            .cleanup
            .as_ref()
            .and_then(|view| view.confirm.as_ref())
            .is_some_and(|ask| ask.id == id);
        if asked {
            self.queue_removal(id, true);
        }
    }

    /// Not while an action or a commit runs in the session's worktree: the question on screen, if any, stays.
    fn queue_removal(&mut self, id: &str, forced: bool) {
        if self.acting.contains(id) {
            return;
        }
        let (None, Some(view)) = (&self.removing, self.cleanup.as_mut()) else {
            return;
        };
        let Some(record) = self.state.session(id).filter(|one| one.ended.is_some()) else {
            return;
        };
        view.confirm = None;
        view.refused = None;
        let ticket = view.ticket;
        let record = Box::new(record.clone());
        let ended = self.session_terminal_pid(&record.worktree);
        self.removing = Some(id.to_owned());
        let pulls = self.pull_source(&record.workspace_root);
        self.queue(Work::Remove {
            record,
            forced,
            ticket,
            ended,
            pulls,
        });
    }

    /// A done removal always reaches the records; a refusal only the view that asked for it.
    fn removed(
        &mut self,
        record: &SessionRecord,
        forced: bool,
        ticket: u64,
        result: Result<RemoveOutcome, String>,
        kept: Option<String>,
    ) {
        self.removing = None;
        let root = &record.workspace_root;
        match result {
            Ok(RemoveOutcome::Removed) => {
                self.state.forget_missing_session(&record.id);
                self.drop_session_terminal(&record.worktree);
                self.save();
                self.drop_stale_pane();
                if let Some(view) = self.cleanup.as_mut().filter(|view| &view.root == root) {
                    view.rows.retain(|row| row.id != record.id);
                    if let Some(reason) = &kept {
                        view.refused = Some(strings::cleanup_branch_kept(&record.name, reason));
                    }
                    self.load_cleanup();
                } else if let Some(reason) = &kept {
                    self.notices
                        .push(strings::cleanup_branch_kept(&record.name, reason));
                }
            }
            Ok(RemoveOutcome::Refused(reasons)) => {
                let Some(view) = self.cleanup.as_mut().filter(|view| view.ticket == ticket) else {
                    return;
                };
                let locked = reasons
                    .iter()
                    .any(|one| matches!(one, Refusal::Locked { .. }));
                if forced || locked {
                    view.refused = Some(strings::cleanup_refused(&record.name, &reasons));
                } else {
                    view.confirm = Some(CleanupConfirm {
                        id: record.id.clone(),
                        text: strings::cleanup_confirm(&record.name, &reasons),
                    });
                }
            }
            // It may have stopped half way: the list is read again.
            Err(error) => match self.cleanup.as_mut().filter(|view| &view.root == root) {
                Some(view) => {
                    view.refused = Some(error);
                    self.load_cleanup();
                }
                None => self.notices.push(error),
            },
        }
    }

    /// Drops the dialog when the workspace it is for is not the one shown.
    fn drop_stale_dialog(&mut self) {
        let shown = self.state.active_workspace();
        // The merge confirmation of a workspace that is not shown is forgotten, never shown again stale.
        for (root, session) in &mut self.sessions {
            if shown != Some(root.as_path()) {
                session.actions.diverged = None;
            }
        }
        // The traces of one workspace are never shown over another.
        if self
            .traces
            .as_ref()
            .is_some_and(|view| shown != Some(view.root.as_path()))
        {
            self.traces = None;
        }
        if self
            .cleanup
            .as_ref()
            .is_some_and(|view| shown != Some(view.root.as_path()))
        {
            self.cleanup = None;
        }
        if self
            .new_session
            .as_ref()
            .is_some_and(|dialog| shown != Some(dialog.root.as_path()))
        {
            self.new_session = None;
        }
    }

    /// Closes the dialog; nothing while a start waits, so its refusal or failure is seen.
    pub fn close_new_session(&mut self) {
        if self.new_session.as_ref().is_some_and(NewSession::starting) {
            return;
        }
        self.new_session = None;
    }

    /// Asks to start the session the dialog describes; nothing while a start waits. A refusal comes back in the
    /// dialog's `error`, and the dialog closes when the session has started.
    pub fn submit_new_session(&mut self, name: &str, agent: &str, prompt: &str) {
        let Some(dialog) = self
            .new_session
            .as_mut()
            .filter(|dialog| !dialog.starting() && !dialog.pending())
        else {
            return;
        };
        if !self.sessions.contains_key(&dialog.root) {
            self.new_session = None;
            return;
        }
        let Some(offered) = self.agents.iter().find(|one| one.id == agent).cloned() else {
            dialog.error = Some(strings::NO_AGENT().to_owned());
            return;
        };
        dialog.error = None;
        let root = dialog.root.clone();
        let request = StartRequest {
            root,
            name: name.trim().to_owned(),
            agent: offered.id.to_owned(),
            make_agent: Box::new(move || offered.agent()),
            prompt: Some(prompt.trim().to_owned()).filter(|text| !text.is_empty()),
        };
        let ticket = self.start_session(request);
        if let Some(dialog) = self.new_session.as_mut() {
            dialog.ticket = Some(ticket);
        }
    }

    /// How the start with this ticket stands.
    pub fn start_state(&self, ticket: u64) -> Option<&StartState> {
        self.starts.get(&ticket)
    }

    fn started(&mut self, ticket: u64, result: Result<Box<Started>, String>) {
        let shown = self
            .new_session
            .as_mut()
            .filter(|d| d.ticket == Some(ticket));
        match (shown, &result) {
            (Some(_), Ok(_)) => self.new_session = None,
            (Some(dialog), Err(reason)) => {
                dialog.ticket = None;
                dialog.error = Some(reason.clone());
            }
            // The dialog is gone (its workspace closed): the failure is told as a notice.
            (None, Err(reason)) => self.notices.push(reason.clone()),
            (None, Ok(_)) => {}
        }
        match result {
            Ok(started) => {
                let Started {
                    record,
                    live,
                    prompt,
                    requests,
                } = *started;
                let id = record.id.clone();
                self.requests.insert(id.clone(), requests);
                self.add_live_session(record, live);
                if let Some(text) = prompt
                    && let Some(live) = self.live.get_mut(&id)
                {
                    match live.prompt(&text, &mut self.state, SystemTime::now()) {
                        Ok(()) => live.note_user(&text),
                        Err(error) => self.notices.push(strings::first_prompt_not_sent(&error)),
                    }
                }
                self.starts.insert(ticket, StartState::Started(id));
                self.save();
            }
            Err(reason) => {
                self.starts.insert(ticket, StartState::Failed(reason));
            }
        }
    }

    /// Adds a session whose agent runs in this process.
    pub fn add_live_session(&mut self, record: SessionRecord, live: LiveSession) {
        self.live_ids.insert(record.id.clone());
        self.state.add_session(record);
        self.live.add(live);
        // The pump saves only when it changed something: the new record is written now.
        self.save();
    }

    /// Opens the pane of a session: it takes the file view's place and the tree shows its worktree.
    pub fn open_session(&mut self, id: &str) {
        let Some(record) = self.state.session(id) else {
            return;
        };
        let (root, worktree) = (record.workspace_root.clone(), record.worktree.clone());
        if self.state.active_workspace() != Some(root.as_path()) {
            return;
        }
        self.tickets += 1;
        let ticket = self.tickets;
        self.opened = Some(OpenedSession {
            id: id.to_owned(),
            tree: TreeState::default(),
            tree_error: None,
            ticket,
        });
        self.queue(Work::SessionTree {
            id: id.to_owned(),
            root: worktree,
            ticket,
        });
    }

    /// Closes the pane: the file view and the workspace's tree come back (Esc).
    /// A request still unanswered stays held (the sidebar shows the session needs input): it is cancelled only by
    /// Stop ([`Self::cancel_turn`]) or when the session ends, never by the pane changing.
    pub fn close_session_pane(&mut self) {
        self.opened = None;
    }

    /// The requests of a session, to start its agent with the policy that holds them. A session added with
    /// [`Self::add_live_session`] has them from the first call.
    pub fn requests(&mut self, id: &str) -> Requests {
        self.requests.entry(id.to_owned()).or_default().clone()
    }

    /// Answers the request the person saw (`ask_version`, from [`PermissionAsk::version`]) with its option number
    /// `index` (from 0), the key `index + 1`. An option that does not exist, a request that changed since, or one
    /// the agent no longer waits for answers nothing: false, and a notice for the last.
    pub fn answer_permission(&mut self, id: &str, ask_version: u64, index: usize) -> bool {
        let Some(held) = self.requests.get(id) else {
            return false;
        };
        let before = held.version();
        let delivered = held.answer_seen(ask_version, index);
        if !delivered && held.version() != before {
            // The request left the queue but the agent had stopped waiting for it.
            self.notices
                .push(strings::answer_not_delivered().to_owned());
        }
        delivered
    }

    /// Answers the request the person saw "Always" (T8 done-when 12): the agent gets its allow-once option and the
    /// request's rule goes to the person's own rules file; a rule that could not be written is told in a notice.
    /// False when nothing was answered or the agent no longer waited for it.
    pub fn answer_permission_always(&mut self, id: &str, ask_version: u64) -> bool {
        let Some(answer) = self
            .requests
            .get(id)
            .and_then(|held| held.answer_always_seen(ask_version))
        else {
            return false;
        };
        if let Some(Err(error)) = &answer.saved {
            self.notices
                .push(strings::always_not_saved(&answer.rule, error));
        }
        if !answer.delivered {
            self.notices
                .push(strings::answer_not_delivered().to_owned());
        }
        answer.delivered
    }

    /// [`Self::answer_permission`] for a digit key: nothing while a dialog or the cleanup view covers the box. The
    /// key after the agent's options (`index` equal to their count) is "Always" when the box shows it (Q-233).
    pub fn answer_permission_key(&mut self, id: &str, ask_version: u64, index: usize) -> bool {
        if self.cleanup.is_some()
            || self.new_session.is_some()
            || self.closing.is_some()
            || self.exiting
        {
            return false;
        }
        let always_index = self
            .requests
            .get(id)
            .and_then(Requests::front)
            .filter(|ask| ask.version == ask_version && ask.always.is_some())
            .map(|ask| ask.options.len());
        if always_index == Some(index) {
            return self.answer_permission_always(id, ask_version);
        }
        self.answer_permission(id, ask_version, index)
    }

    /// How many sessions hold a request queue (an ended session's goes once the pump saw it end).
    pub fn held_queues(&self) -> usize {
        self.requests.len()
    }

    /// Answers every request of a session `cancelled`.
    pub fn cancel_permissions(&mut self, id: &str) {
        if let Some(held) = self.requests.get(id) {
            held.cancel_all();
        }
    }

    /// The session whose pane is open.
    pub fn opened_session(&self) -> Option<&OpenedSession> {
        // Only a session of the active workspace that still exists: the pane never outlives either.
        self.opened.as_ref().filter(|open| {
            self.state.session(&open.id).is_some_and(|record| {
                self.state.active_workspace() == Some(record.workspace_root.as_path())
            })
        })
    }

    /// Forgets the open pane when its session or workspace is not the one shown.
    fn drop_stale_pane(&mut self) {
        if self.opened_session().is_none() {
            self.opened = None;
        }
    }

    /// What the pane and the header show of the session with this id.
    pub fn session_view(&self, id: &str) -> Option<SessionView> {
        let record = self.state.session(id)?.clone();
        let live = self.live.get(id);
        Some(SessionView {
            shown: Shown::of(&record),
            transcript: live
                .map(|live| live.transcript().clone())
                .unwrap_or_default(),
            live: live.is_some(),
            turn_running: live.is_some_and(LiveSession::would_interrupt),
            permission: live.and(self.requests.get(id)).and_then(Requests::front),
            worktree: record.worktree.clone(),
            record,
        })
    }

    /// Reads what the running sessions sent and records their states; the interface calls it a few times a second.
    ///
    /// Says whether anything changed: a tick that found nothing must not notify, or the pane redraws for nothing.
    pub fn pump_sessions(&mut self) -> bool {
        let mut changed = self.pump_events();
        changed |= self.sync_prompt_notices();
        // The dialog asked because something was in the way; when that ends (the turn finished, the request was
        // answered) there is nothing left to confirm: the workspace closes as the person asked.
        let waiting = self
            .closing
            .clone()
            .filter(|root| self.sessions.contains_key(root) && self.sessions_in_the_way(root) == 0);
        if let Some(root) = &waiting {
            self.close(root);
        }
        // Not `else`: a close that ended the last live sessions must not leave a pending exit with no tick left.
        if self.exiting && self.sessions_in_the_way_anywhere() == 0 {
            self.end_all();
            return true;
        }
        changed || waiting.is_some()
    }

    fn pump_events(&mut self) -> bool {
        // A session that ended (its agent is gone) leaves no request waiting: fail closed. The pump answers nothing
        // else; a request is the person's to answer.
        let ended: Vec<String> = self
            .requests
            .keys()
            .filter(|id| {
                self.state.session(id).is_none_or(|record| {
                    record.ended.is_some()
                        || matches!(
                            record.state,
                            Some(SessionState::Ended | SessionState::Failed)
                        )
                })
            })
            .cloned()
            .collect();
        // What the rules resolved without the person, taken before an ended session's queue goes so its last lines
        // are kept; written after the agent's events below, so a line lands under the tool call it is about.
        let resolved: Vec<(String, Vec<String>)> = self
            .requests
            .iter()
            .map(|(id, requests)| (id.clone(), requests.take_resolved()))
            .filter(|(_, lines)| !lines.is_empty())
            .collect();
        // What the rules could not use, taken in the same pass so an ended session's last notices are kept.
        let notices: Vec<String> = self
            .requests
            .values()
            .flat_map(Requests::take_notices)
            .collect();
        for id in ended {
            self.cancel_permissions(&id);
            // Nothing more can arrive: the empty queue goes too.
            self.requests.remove(&id);
        }
        // What the rules could not use, told once per session and never twice while it is still shown.
        let mut told = false;
        for notice in notices {
            if !self.notices.contains(&notice) {
                self.notices.push(notice);
                told = true;
            }
        }
        let seen: u64 = self
            .requests
            .values()
            .map(|requests| requests.version() + requests.resolved_version())
            .sum();
        let arrived = std::mem::replace(&mut self.requests_seen, seen) != seen || told;
        if !self.has_live_sessions() {
            return arrived;
        }
        let mut changed = self.live.pump(&mut self.state, SystemTime::now()) || arrived;
        // Into the transcript, in the order the rules resolved them (T8 done-when 11).
        for (id, lines) in resolved {
            if let Some(live) = self.live.get_mut(&id) {
                for line in lines {
                    live.note(&line);
                }
                changed = true;
            }
        }
        if changed {
            self.save();
        }
        changed
    }

    /// Sends what the person typed, as typed, to a running session (T7 done-when 15, 18). Never while a turn runs.
    pub fn send_prompt(&mut self, id: &str, text: &str) -> Sent {
        let now = SystemTime::now();
        let Some(live) = self.live.get_mut(id) else {
            return Sent::NotRunning;
        };
        if text.trim().is_empty() {
            return Sent::Empty;
        }
        // The turn's last events first, so a turn that already ended does not make Send wait.
        live.pump(&mut self.state, now);
        if live.would_interrupt() {
            self.sync_prompt_notices();
            return Sent::Busy;
        }
        // The agent's prompt call returns at once (the turn ends with an event), so it does not block the UI thread.
        // Only the person's own words are sent, with no wrapper (Q-190); the transcript notes them here because no
        // adapter echoes the user's message in a live turn.
        let result = live.prompt(text, &mut self.state, now);
        let sent = match result {
            Ok(()) => {
                live.note_user(text);
                Sent::Sent
            }
            Err(error) => {
                // This error says why the agent is gone, the failed write included: not told again.
                if matches!(error, AgentError::Ended(_)) {
                    live.take_write_failure();
                }
                self.notices.push(strings::prompt_not_sent(&error));
                Sent::Failed
            }
        };
        self.sync_prompt_notices();
        self.save();
        sent
    }

    /// Cancels the turn of a session; false when there is none to cancel.
    pub fn cancel_turn(&mut self, id: &str) -> bool {
        let now = SystemTime::now();
        let Some(live) = self.live.get_mut(id) else {
            return false;
        };
        live.pump(&mut self.state, now);
        if !live.would_interrupt() {
            self.sync_prompt_notices();
            return false;
        }
        let result = live.cancel(&mut self.state, now);
        if let Err(error) = result {
            self.notices.push(strings::turn_not_cancelled(&error));
            return false;
        }
        // The agent is told `cancelled` for what it asked: no dead request stays in the box.
        self.cancel_permissions(id);
        self.save();
        true
    }

    /// Whether some session's agent runs in this process.
    pub fn has_live_sessions(&self) -> bool {
        self.state
            .sessions()
            .iter()
            .any(|one| one.ended.is_none() && self.live_ids.contains(&one.id))
    }

    /// The sessions of the workspace at `root`, oldest first.
    pub fn session_rows(&self, root: &Path) -> Vec<SessionRow> {
        self.state
            .sessions()
            .iter()
            .filter(|one| one.workspace_root == root)
            .map(row_of)
            .collect()
    }

    /// How many sessions of the workspace at `root` have not ended.
    pub fn running_sessions(&self, root: &Path) -> usize {
        self.state
            .sessions()
            .iter()
            .filter(|one| one.workspace_root == root && Shown::of(one).running())
            .count()
    }

    /// How many sessions, in any workspace, wait for the person.
    pub fn needing_input(&self) -> usize {
        self.state
            .sessions()
            .iter()
            .filter(|one| Shown::of(one) == Shown::NeedsInput)
            .count()
    }

    /// The window's title: the app's name, with how many sessions need input when some do.
    pub fn window_title(&self) -> String {
        strings::window_title(gvade_core::app_name(), self.needing_input())
    }

    /// Writes the state if it differs from what was last written; a failure is told, and the next change tries again.
    fn save(&mut self) {
        let Some(file) = &self.state_file else { return };
        if self.state == self.saved {
            return;
        }
        let notice = match file.save(&self.state) {
            Ok(set_aside) => {
                self.saved = self.state.clone();
                set_aside.as_ref().map(strings::state_set_aside)
            }
            Err(error) => Some(strings::state_not_saved(&error)),
        };
        if let Some(notice) = notice
            && !self.notices.contains(&notice)
        {
            self.notices.push(notice);
        }
    }
}

/// How long a line waits for the agent to read it before the person is told (Q-342).
const STALL_NOTICE_AFTER: Duration = Duration::from_secs(10);

/// The wait for one line an agent has not read.
struct Stall {
    /// The line, as [`LiveSession::waiting_since`] names it.
    line: Instant,
    /// From when its wait counts.
    since: Instant,
    /// Whether its notice was added, dismissed since or not.
    told: bool,
    /// Where its notice is in the notices, while there.
    notice: Option<usize>,
}

/// The job's order when a worktree goes (T10 done-when 15): with a live terminal `pid`, `check` first, and what it
/// answers or its error is the result, with nothing ended and `act` not called; else the shell is ended, then `act`.
/// `act` checks again: going on after a refusal could take the worktree with the shell alive.
fn ending_first<T>(
    pid: Option<u32>,
    check: impl FnOnce() -> Result<Option<T>, String>,
    act: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    if let Some(pid) = pid {
        if let Some(refused) = check()? {
            return Ok(refused);
        }
        terminal::end(pid, terminal::GRACE);
    }
    act()
}

/// Runs the removal, once the session's terminal `shell` is ended. Before a forced one only another's lock is looked
/// for: nothing else refuses it.
fn removal(
    record: &SessionRecord,
    forced: bool,
    shell: Option<u32>,
    pulls: &crate::github_pulls::PullSource,
) -> Result<(RemoveOutcome, Option<String>), String> {
    let git = GitCli::default();
    let pid = std::process::id();
    let told = |error| strings::git_error(&error);
    // A branch merged by a pull request (Q-318) goes the way of `remove_with_pulls`; when GitHub cannot be read, or
    // git itself finds the branch merged, it is the plain removal.
    // No `git status` here: it would read the worktree before the terminal check below does.
    let asking = if forced {
        None
    } else {
        pulls
            .resolve(&record.workspace_root)
            .filter(|asking| merged_pull_number(&git, record, asking).is_some())
    };
    if let Some(asking) = asking {
        let kept = std::cell::RefCell::new(None);
        let outcome = ending_first(
            shell,
            || {
                // Everything but "not merged" still refuses, and another's lock before all.
                let reasons: Vec<Refusal> = removal_refusals(&git, record, pid)
                    .map_err(told)?
                    .into_iter()
                    .filter(|one| !matches!(one, Refusal::NotMerged))
                    .collect();
                if reasons.is_empty() {
                    return Ok(None);
                }
                refused(&git, record, reasons).map(Some)
            },
            || match remove_with_pulls(&git, record, pid, &asking.0, &asking.1, &Cancel::new())
                .map_err(told)?
            {
                PullRemoval::Removed => Ok(RemoveOutcome::Removed),
                PullRemoval::BranchKept { reason } => {
                    *kept.borrow_mut() = Some(reason);
                    Ok(RemoveOutcome::Removed)
                }
                PullRemoval::Refused(reasons) => refused(&git, record, reasons),
            },
        )?;
        return Ok((outcome, kept.into_inner()));
    }
    ending_first(
        shell,
        || {
            if forced {
                let lock = others_lock(&git, record)?;
                return Ok(lock.map(|lock| RemoveOutcome::Refused(vec![lock])));
            }
            let reasons = removal_refusals(&git, record, pid).map_err(told)?;
            if reasons.is_empty() {
                return Ok(None);
            }
            refused(&git, record, reasons).map(Some)
        },
        || {
            if forced {
                return remove_forced(&git, record, pid).map_err(told);
            }
            match remove(&git, record, pid).map_err(told)? {
                RemoveOutcome::Removed => Ok(RemoveOutcome::Removed),
                RemoveOutcome::Refused(reasons) => refused(&git, record, reasons),
            }
        },
    )
    .map(|outcome| (outcome, None))
}

/// Drops git's entry of a worktree whose folder is gone, once the session's terminal `shell` is ended.
fn forgetting(record: &SessionRecord, shell: Option<u32>) -> Result<ForgetOutcome, String> {
    let git = GitCli::default();
    let told = |error| strings::git_error(&error);
    ending_first(
        shell,
        || forget_refusal(&git, record).map_err(told),
        || forget(&git, record).map_err(told),
    )
}

/// The refusal of a removal that is not forced. Core looks at the lock only after the plain refusals, so another's
/// lock is looked for here too: a locked worktree is never offered to force.
fn refused(
    git: &GitCli,
    record: &SessionRecord,
    reasons: Vec<Refusal>,
) -> Result<RemoveOutcome, String> {
    let reasons = match others_lock(git, record)? {
        Some(lock) => vec![lock],
        None => reasons,
    };
    Ok(RemoveOutcome::Refused(reasons))
}

/// The lock on the session's worktree that is not this process's for this session, as a refusal.
fn others_lock(git: &GitCli, record: &SessionRecord) -> Result<Option<Refusal>, String> {
    let real = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let ours = lock_reason(std::process::id(), &record.id);
    Ok(locked_worktrees(git, &record.workspace_root)
        .map_err(|error| strings::git_error(&error))?
        .into_iter()
        .find(|lock| {
            real(&lock.worktree) == real(&record.worktree)
                && lock.reason.as_deref() != Some(ours.as_str())
        })
        .map(|lock| Refusal::Locked {
            reason: lock.reason,
        }))
}

/// The locks that name a `gvade` that no longer holds them: its pid is not running, or a process that started after
/// the session has it (the same judgement as the start's, `sessions::lock_holder_running`).
fn stale_held(
    git: &GitCli,
    root: &Path,
    records: &[SessionRecord],
) -> Result<Vec<StaleLock>, String> {
    let all = stale_locks(git, root, &|_| false).map_err(|error| strings::git_error(&error))?;
    Ok(all
        .into_iter()
        .filter(|lock| {
            let created = records
                .iter()
                .find(|one| one.id == lock.session_id)
                .map(|one| one.created);
            !sessions::lock_holder_running(lock.pid, created)
        })
        .collect())
}

/// Undoes a stale lock: its holder is judged again first, so a `gvade` that runs again keeps its lock, and core
/// undoes only the very lock that was listed.
/// The same worktree whatever form git or the record print it in.
fn same_worktree(left: &Path, right: &Path) -> bool {
    // The folder may be gone: its parent is made canonical and the leaf joined back.
    let real = |path: &Path| match (path.parent(), path.file_name()) {
        (Some(parent), Some(leaf)) => parent
            .canonicalize()
            .map(|parent| parent.join(leaf))
            .unwrap_or_else(|_| path.to_path_buf()),
        _ => path.to_path_buf(),
    };
    left == right || real(left) == real(right)
}

fn unlocking(
    root: &Path,
    lock: &StaleLock,
    created: Option<SystemTime>,
) -> Result<UnlockOutcome, String> {
    if sessions::lock_holder_running(lock.pid, created) {
        return Err(strings::cleanup_holder_running(lock.pid));
    }
    unlock_stale(&GitCli::default(), root, lock).map_err(|error| strings::git_error(&error))
}

fn row_of(record: &SessionRecord) -> SessionRow {
    SessionRow {
        id: record.id.clone(),
        name: record.name.clone(),
        agent: record.agent.clone(),
        shown: Shown::of(record),
    }
}

impl Drop for Model {
    /// The app is going: no request is left unanswered (the agent holds the policy too, so the queue alone would
    /// outlive the model).
    fn drop(&mut self) {
        for held in self.requests.values() {
            held.cancel_all();
        }
    }
}

/// Whether a direct child of `folder` is a repository (its `.git` is a folder), as the repos folder listing reads them.
fn has_repo_children(folder: &Path) -> bool {
    std::fs::read_dir(folder).is_ok_and(|children| {
        children
            .filter_map(Result::ok)
            .any(|child| child.path().join(".git").is_dir())
    })
}
