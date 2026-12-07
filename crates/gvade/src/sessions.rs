//! The agent sessions of the interface (T7): the ids they get, the blocking work of starting one, and what the
//! views read of them. Starting a session can block (the worktree, the lock, and the agent's own version check,
//! which for Claude Code waits up to 10 s), so [`start_blocking`] only runs inside a model [`Job`](crate::model::Job).

use std::collections::{HashSet, VecDeque};
use std::ffi::OsString;
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::process;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use gvade_core::agent::permission::{PermissionPolicy, PermissionReply};
use gvade_core::agent::{Agent, AgentError, acp};
use gvade_core::approval::{Decision, PersonReason, RuleSet, append_allow, config_dir};
use gvade_core::git::GitCli;
use gvade_core::session::cleanup::remove_forced;
use gvade_core::session::lock::{
    lock_worktree, locked_worktrees, parse_lock_reason, process_alive, process_start,
    unlock_worktree,
};
use gvade_core::session::{
    CreatedSession, LiveSession, SessionError, SessionRecord, SessionState, create_session,
};
use gvade_core::state::{AppState, StateFile};
use gvade_core::tokens::{OSCURO, Rgba};
use gvade_core::trust::{Change, Shown as TrustShown, Status, TrustStore, WORKTREE};

use crate::strings;

/// Makes the agent on the thread that starts the session.
pub type AgentMaker = Box<dyn FnOnce() -> Box<dyn Agent> + Send>;

/// What a new session needs.
pub struct StartRequest {
    /// The workspace's root.
    pub root: PathBuf,
    /// The name of the session, which is also its worktree's folder.
    pub name: String,
    /// The agent's name, as the record keeps it.
    pub agent: String,
    pub make_agent: AgentMaker,
    /// Sent as the first prompt when there is one.
    pub prompt: Option<String>,
}

/// The ADE's id for a new session: unique across the sessions of this process and of any other running at once.
pub fn new_session_id(now: SystemTime) -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let seconds = now
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    format!(
        "s{seconds:x}-{}-{}",
        process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    )
}

/// Why a session did not start.
#[derive(Debug)]
pub enum StartError {
    /// The name, git or the disk.
    Session(SessionError),
    /// The worktree could not be locked.
    Lock(String),
    /// The agent could not be started; its worktree stays, unlocked, and the cleanup view finds it.
    Agent(AgentError),
}

impl fmt::Display for StartError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Session(error) => write!(out, "{error}"),
            Self::Lock(reason) => write!(out, "the worktree could not be locked: {reason}"),
            Self::Agent(error) => write!(out, "the agent did not start: {error:?}"),
        }
    }
}

/// A started session on its way back from the thread that started it.
pub struct Started {
    pub(crate) record: SessionRecord,
    pub(crate) live: LiveSession,
    pub(crate) prompt: Option<String>,
    pub(crate) requests: Requests,
}

/// One permission request as the pane shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermissionAsk {
    /// What the agent wants to do: the tool call's title, or its id when it has none.
    pub title: String,
    /// The options the agent offered, as `(id, name)`, in its order; the keys 1..n pick them.
    pub options: Vec<(String, String)>,
    /// How many more requests wait behind this one.
    pub queued: usize,
    /// The queue's version when this request was in front: an answer carries it, so it lands only on what was seen.
    pub version: u64,
    /// The rule "Always" would add to the person's own rules (T8 done-when 12); `None` hides it: the request has no
    /// rule for itself alone (a command with `*`, several calls, no path), the agent offers no allow-once option, or
    /// the rules could not be read.
    pub always: Option<String>,
    /// Why the request reached the person and was not resolved before (T8 done-when 11).
    pub reason: AskReason,
}

/// Why a permission request reaches the person (T8 done-when 11).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AskReason {
    /// No rule matches it.
    NoRule,
    /// An `ask` rule matches it: its text.
    AskRule(String),
    /// An allow rule matches it, but the agent offered no allow-once option to answer it with: the rule's text.
    NoAllowOnce(String),
    /// Its kind has no shape the rules can read.
    Unmapped,
    /// Rules and guards were not checked: the shell command is not known, or no rules could be read.
    NotChecked,
}

/// What resolved a request without the person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resolver {
    /// A rule: its text.
    Rule(String),
    // Chunk B adds `Guard { name, message }` here (`strings::denied_by_guard`).
}

/// Where a permission request goes: rules first, then (chunk B) the guards, then the person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Route {
    Allow(Resolver),
    Deny(Resolver),
    Person(AskReason),
}

/// Routes `request` by the rules (`None`: they could not be read, so nothing is checked and the person decides).
pub fn route(rules: Option<&RuleSet>, request: &acp::RequestPermissionRequest) -> Route {
    let Some(rules) = rules else {
        return Route::Person(AskReason::NotChecked);
    };
    let by_rules = match rules.decide_request(request) {
        Decision::Allow(rule) => Route::Allow(Resolver::Rule(rule.text)),
        Decision::Deny(rule) => Route::Deny(Resolver::Rule(rule.text)),
        Decision::Ask(rule) => Route::Person(AskReason::AskRule(rule.text)),
        Decision::Person(PersonReason::NoRule) => Route::Person(AskReason::NoRule),
        Decision::Person(PersonReason::Unmapped) => Route::Person(AskReason::Unmapped),
        Decision::Person(PersonReason::NotChecked) => Route::Person(AskReason::NotChecked),
    };
    // Chunk B: the guards run here, between the rules and the person; a guard's deny or ask overrides this route.
    by_rules
}

/// Reads the rules for each request, fresh, so a rule written since applies; `None` when they cannot be read.
pub type RulesLoader = Arc<dyn Fn() -> Option<RuleSet> + Send + Sync>;

/// The rules of a session: the workspace root's files and the person's own, matched against its worktree (Q-220).
/// With no config folder nothing is read and every request goes to the person, not checked (fail closed). With a
/// trust store, a workspace settings file whose content differs from the trusted one is skipped (Q-232).
pub fn session_rules(root: &Path, worktree: &Path, trust: Option<TrustStore>) -> RulesLoader {
    rules_loader_in(config_dir(), root, worktree, trust)
}

/// [`session_rules`] with the config folder given (`None`: there is none, and nothing is read).
pub fn rules_loader_in(
    config: Option<PathBuf>,
    root: &Path,
    worktree: &Path,
    trust: Option<TrustStore>,
) -> RulesLoader {
    let (root, worktree) = (root.to_path_buf(), worktree.to_path_buf());
    Arc::new(move || {
        config.as_ref().map(|dir| {
            match &trust {
                Some(store) => RuleSet::load_trusted(&root, dir, store),
                None => RuleSet::load(&root, dir),
            }
            .with_worktree(&worktree)
        })
    })
}

/// Adds an "Always" rule to the person's own rules file of a session's workspace; `Ok(false)` when it was there.
pub type RuleWriter = Arc<dyn Fn(&str) -> io::Result<bool> + Send + Sync>;

/// The writer of a session's "Always" rules: the personal rules file of the workspace at `root`, never the repo's.
pub fn session_rule_writer(root: &Path) -> RuleWriter {
    rule_writer_in(config_dir(), root)
}

/// [`session_rule_writer`] with the config folder given (`None`: there is none, and every write fails).
pub fn rule_writer_in(config: Option<PathBuf>, root: &Path) -> RuleWriter {
    let root = root.to_path_buf();
    Arc::new(move |rule| match &config {
        Some(dir) => append_allow(dir, &root, rule),
        None => Err(io::Error::new(
            io::ErrorKind::NotFound,
            "no config folder to hold personal rules",
        )),
    })
}

/// What picking "Always" did ([`Requests::answer_always_seen`]).
#[derive(Debug)]
pub struct AlwaysAnswer {
    /// Whether the agent still waited for the allow-once answer.
    pub delivered: bool,
    /// The rule written.
    pub rule: String,
    /// How writing it went: `Ok(false)` when it was already there; `None`, not written, when the agent no longer
    /// waited, so a withdrawn request leaves no lasting allow.
    pub saved: Option<Result<bool, String>>,
}

type Held = (
    acp::RequestPermissionRequest,
    PermissionReply,
    AskReason,
    Option<String>,
);

#[derive(Default)]
struct Queue {
    waiting: VecDeque<Held>,
    version: u64,
    /// The rules requests are routed by; with none, each goes to the person, not checked.
    rules: Option<RulesLoader>,
    /// Transcript lines of requests resolved without the person, not yet taken by the model.
    resolved: Vec<String>,
    /// How many requests were resolved without the person: its own counter, so a request the person never saw does
    /// not make their answer to the one they see stale ([`Requests::answer_seen`]).
    resolved_count: u64,
    /// Where "Always" writes its rule; with none, writing it fails with a notice.
    writer: Option<RuleWriter>,
    /// Notices about the rules not yet taken by the model ([`Requests::take_notices`]).
    notices: Vec<String>,
    /// Every rules notice queued so far: each is told once, not on every request.
    told: HashSet<String>,
}

impl Drop for Queue {
    /// Fail closed: a request nobody answered is answered `cancelled` when its session goes away.
    fn drop(&mut self) {
        for (_, reply, _, _) in self.waiting.drain(..) {
            reply.cancel();
        }
    }
}

/// The permission requests of one session, held until the person answers (Q-174, Q-189). A second request while one
/// is pending is queued and shown after it, in order. Clones share the queue.
#[derive(Clone, Default)]
pub struct Requests(Arc<Mutex<Queue>>);

impl Requests {
    fn queue(&self) -> std::sync::MutexGuard<'_, Queue> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Routes the requests by `rules` from now on.
    pub fn set_rules(&self, rules: RulesLoader) {
        self.queue().rules = Some(rules);
    }

    /// Writes the rules "Always" adds with `writer` from now on.
    pub fn set_writer(&self, writer: RuleWriter) {
        self.queue().writer = Some(writer);
    }

    /// The policy to start the agent with: a request an allow or deny rule settles is answered with the agent's
    /// allow-once or reject-once option and leaves a transcript line ([`Self::take_resolved`]); any other is held
    /// for the person with the reason.
    pub fn policy(&self) -> Arc<dyn PermissionPolicy> {
        let requests = self.clone();
        Arc::new(
            move |request: &acp::RequestPermissionRequest, reply: PermissionReply| {
                let loader = requests.queue().rules.clone();
                // Read outside the lock: the files are read on each request.
                let rules = loader.and_then(|load| load());
                if let Some(rules) = &rules {
                    requests.tell(rules.notices().iter().map(strings::rules_notice));
                }
                let reason = match route(rules.as_ref(), request) {
                    Route::Allow(by) => {
                        match option_of(request, acp::PermissionOptionKind::AllowOnce) {
                            Some(option) => {
                                requests.resolve(strings::allowed_by(&by, &title(request)));
                                reply.select(option);
                                return;
                            }
                            None => match by {
                                Resolver::Rule(text) => AskReason::NoAllowOnce(text),
                            },
                        }
                    }
                    Route::Deny(by) => {
                        requests.resolve(strings::denied_by(&by, &title(request)));
                        match option_of(request, acp::PermissionOptionKind::RejectOnce) {
                            Some(option) => reply.select(option),
                            None => reply.cancel(),
                        };
                        return;
                    }
                    Route::Person(reason) => reason,
                };
                // "Always" only where its rule is for this call alone and allow-once can answer it (Q-226).
                let always = rules
                    .as_ref()
                    .filter(|_| option_of(request, acp::PermissionOptionKind::AllowOnce).is_some())
                    // An `ask` rule wins over any allow: the saved rule would never apply.
                    .filter(|_| !matches!(reason, AskReason::AskRule(_)))
                    .and_then(|rules| rules.always_rule_request(request).ok());
                let mut queue = requests.queue();
                queue
                    .waiting
                    .push_back((request.clone(), reply, reason, always));
                queue.version += 1;
            },
        )
    }

    fn resolve(&self, line: String) {
        let mut queue = self.queue();
        queue.resolved.push(line);
        queue.resolved_count += 1;
    }

    /// Queues each notice of the rules just read that was not told before. A notice the rules no longer give is
    /// forgotten, so it is told again if it comes back (a file edited, reverted and edited again).
    fn tell(&self, notices: impl Iterator<Item = String>) {
        let notices: Vec<String> = notices.collect();
        let mut queue = self.queue();
        queue.told.retain(|told| notices.contains(told));
        for notice in notices {
            if queue.told.insert(notice.clone()) {
                queue.notices.push(notice);
            }
        }
    }

    /// The rules notices not taken yet, each told once per session.
    pub fn take_notices(&self) -> Vec<String> {
        std::mem::take(&mut self.queue().notices)
    }

    /// Answers the request the person saw (`version`) "Always": the agent gets its allow-once option, then, only if
    /// it still waited, the rule goes to the person's own rules file; a write that fails still leaves the allow-once. `None`, answering nothing,
    /// when the queue changed since or the request has no "Always".
    pub fn answer_always_seen(&self, version: u64) -> Option<AlwaysAnswer> {
        let mut queue = self.queue();
        if queue.version != version {
            return None;
        }
        let (request, _, _, always) = queue.waiting.front()?;
        let rule = always.clone()?;
        let option = option_of(request, acp::PermissionOptionKind::AllowOnce)?;
        let (_, reply, _, _) = queue.waiting.pop_front()?;
        queue.version += 1;
        let writer = queue.writer.clone();
        drop(queue);
        let delivered = reply.select(option);
        let saved = delivered.then(|| match writer {
            Some(write) => write(&rule).map_err(|error| error.to_string()),
            None => Err("no personal rules file for this session".to_owned()),
        });
        Some(AlwaysAnswer {
            delivered,
            rule,
            saved,
        })
    }

    /// Changes each time a request is resolved without the person.
    pub fn resolved_version(&self) -> u64 {
        self.queue().resolved_count
    }

    /// The transcript lines of the requests resolved without the person since the last call, oldest first.
    pub fn take_resolved(&self) -> Vec<String> {
        std::mem::take(&mut self.queue().resolved)
    }

    /// The request in front, if any.
    pub fn front(&self) -> Option<PermissionAsk> {
        let queue = self.queue();
        let (request, _, reason, always) = queue.waiting.front()?;
        Some(PermissionAsk {
            title: title(request),
            options: request
                .options
                .iter()
                .map(|one| (one.option_id.to_string(), one.name.clone()))
                .collect(),
            queued: queue.waiting.len() - 1,
            version: queue.version,
            always: always.clone(),
            reason: reason.clone(),
        })
    }

    /// Answers the request in front with its option number `index` (from 0). Nothing is answered, and false is
    /// returned, when there is no request or no such option.
    pub fn answer(&self, index: usize) -> bool {
        let mut queue = self.queue();
        let Some((request, _, _, _)) = queue.waiting.front() else {
            return false;
        };
        let Some(option) = request.options.get(index) else {
            return false;
        };
        let option = option.option_id.clone();
        let Some((_, reply, _, _)) = queue.waiting.pop_front() else {
            return false;
        };
        queue.version += 1;
        drop(queue);
        reply.select(option)
    }

    /// Like [`Self::answer`], but only when the queue is still the one the person saw (`version`, from
    /// [`PermissionAsk::version`]): a request that arrived or left since is not answered with an unseen option.
    pub fn answer_seen(&self, version: u64, index: usize) -> bool {
        let mut queue = self.queue();
        if queue.version != version {
            return false;
        }
        let Some((request, _, _, _)) = queue.waiting.front() else {
            return false;
        };
        let Some(option) = request.options.get(index) else {
            return false;
        };
        let option = option.option_id.clone();
        let Some((_, reply, _, _)) = queue.waiting.pop_front() else {
            return false;
        };
        queue.version += 1;
        drop(queue);
        reply.select(option)
    }

    /// Answers every held request `cancelled`.
    pub fn cancel_all(&self) {
        let held: Vec<Held> = {
            let mut queue = self.queue();
            if !queue.waiting.is_empty() {
                queue.version += 1;
            }
            queue.waiting.drain(..).collect()
        };
        for (_, reply, _, _) in held {
            reply.cancel();
        }
    }

    /// Changes each time a request arrives or leaves.
    pub fn version(&self) -> u64 {
        self.queue().version
    }

    /// Whether any request waits.
    pub fn pending(&self) -> bool {
        !self.queue().waiting.is_empty()
    }
}

/// What the agent wants to do: the tool call's title, or its id when it has none.
fn title(request: &acp::RequestPermissionRequest) -> String {
    request
        .tool_call
        .fields
        .title
        .clone()
        .unwrap_or_else(|| request.tool_call.tool_call_id.to_string())
}

/// The id of the first option of `kind` the agent offered.
fn option_of(
    request: &acp::RequestPermissionRequest,
    kind: acp::PermissionOptionKind,
) -> Option<acp::PermissionOptionId> {
    request
        .options
        .iter()
        .find(|option| option.kind == kind)
        .map(|option| option.option_id.clone())
}

/// Starts a session: its branch and worktree, the worktree locked for this process, then the agent in it. Blocks.
/// Permission requests are held in the returned [`Requests`] until the person answers them (Q-189).
pub fn start_blocking(
    id: &str,
    request: StartRequest,
    now: SystemTime,
) -> Result<Started, StartError> {
    launch(prepare(id, request)?, now)
}

/// A session whose worktree is made and locked by this process, and whose agent has not been started: what the
/// trust gate looks at before the agent runs.
pub struct Prepared {
    id: String,
    root: PathBuf,
    agent: String,
    make_agent: AgentMaker,
    prompt: Option<String>,
    created: CreatedSession,
    pid: u32,
}

impl Prepared {
    /// The workspace's root.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The session's worktree, where the agent will run.
    pub fn worktree(&self) -> &Path {
        &self.created.worktree
    }

    fn record(&self, now: SystemTime) -> SessionRecord {
        SessionRecord {
            id: self.id.clone(),
            name: self.created.name.clone(),
            agent: self.agent.clone(),
            workspace_root: self.root.clone(),
            worktree: self.created.worktree.clone(),
            branch: self.created.branch.clone(),
            base_commit: self.created.base_commit.clone(),
            base_branch: self.created.base_branch.clone(),
            created: now,
            ended: None,
            state: None,
            agent_session_id: None,
        }
    }
}

/// Makes the session's worktree and locks it; the agent is not started.
pub fn prepare(id: &str, request: StartRequest) -> Result<Prepared, StartError> {
    let git = GitCli::default();
    let StartRequest {
        root,
        name,
        agent,
        make_agent,
        prompt,
    } = request;
    let created = create_session(&git, &root, &name).map_err(StartError::Session)?;
    let pid = process::id();
    lock_worktree(&git, &root, &created.worktree, pid, id)
        .map_err(|error| StartError::Lock(error.to_string()))?;
    Ok(Prepared {
        id: id.to_owned(),
        root,
        agent,
        make_agent,
        prompt,
        created,
        pid,
    })
}

/// Starts the agent of a prepared session, its rules read without a trust check (no gate).
pub fn launch(prepared: Prepared, now: SystemTime) -> Result<Started, StartError> {
    launch_with(prepared, now, None)
}

/// [`launch`] for a session that passed the gate of `store`: a workspace settings file changed since it was trusted
/// is not read for rules (Q-232).
pub fn launch_trusted(
    prepared: Prepared,
    now: SystemTime,
    store: TrustStore,
) -> Result<Started, StartError> {
    launch_with(prepared, now, Some(store))
}

fn launch_with(
    prepared: Prepared,
    now: SystemTime,
    trust: Option<TrustStore>,
) -> Result<Started, StartError> {
    let git = GitCli::default();
    let record = prepared.record(now);
    let Prepared {
        id,
        root,
        make_agent,
        prompt,
        created,
        pid,
        ..
    } = prepared;
    let mut agent_box = make_agent();
    let requests = Requests::default();
    requests.set_rules(session_rules(&root, &created.worktree, trust));
    requests.set_writer(session_rule_writer(&root));
    let events = match agent_box.start_session(&created.worktree, requests.policy()) {
        Ok(events) => events,
        Err(error) => {
            let _ = unlock_worktree(&git, &root, &created.worktree, pid, &id);
            return Err(StartError::Agent(error));
        }
    };
    let live = LiveSession::new(&id, &root, &created.worktree, agent_box, events)
        .with_lock_owner(git, pid);
    Ok(Started {
        record,
        live,
        prompt,
        requests,
    })
}

/// Takes back a prepared session whose agent never ran (the trust dialog was cancelled or failed): its worktree
/// and its branch are removed. Fails with the reason when git refuses.
pub fn discard(prepared: Prepared) -> Result<(), String> {
    let record = prepared.record(SystemTime::now());
    remove_forced(&GitCli::default(), &record, prepared.pid)
        .map(|_| ())
        .map_err(|error| error.to_string())
}

/// On start: ends every unfinished session of the file (no agent survives a restart), except one whose worktree is
/// locked by another gvade that is still running, which is that one's. Returns how many were ended.
pub fn end_unfinished(state: &mut AppState, now: SystemTime) -> usize {
    let git = GitCli::default();
    let kept: Vec<SessionRecord> = state
        .sessions()
        .iter()
        .filter(|one| one.ended.is_none() && held_by_another(&git, one))
        .cloned()
        .collect();
    let ended = state.end_unfinished_sessions(now);
    let kept_count = kept.len();
    for record in kept {
        state.add_session(record);
    }
    ended - kept_count
}

fn held_by_another(git: &GitCli, session: &SessionRecord) -> bool {
    let Ok(locks) = locked_worktrees(git, &session.workspace_root) else {
        return false;
    };
    locks
        .iter()
        .filter(|lock| same_folder(&lock.worktree, &session.worktree))
        .filter_map(|lock| lock.reason.as_deref().and_then(parse_lock_reason))
        .any(|(pid, id)| {
            id == session.id
                && pid != process::id()
                && process_alive(pid)
                && !pid_reused(pid, session.created)
        })
}

/// Whether the live process with this pid started after the session was made: the gvade that locked the worktree was
/// running then, so a process that began later only has the pid of one that died.
fn pid_reused(pid: u32, created: SystemTime) -> bool {
    started_after(process_start(pid), created)
}

/// Whether a process that started at `started` began after a session made at `created`. A start that cannot be told
/// counts as not after (a lock is never called stale on a guess). The slack covers the clocks' granularity.
pub fn started_after(started: Option<SystemTime>, created: SystemTime) -> bool {
    const SLACK: Duration = Duration::from_secs(5);
    started.is_some_and(|started| started > created + SLACK)
}

/// Whether the `gvade` a session lock names may still hold it: this process, or a running one that is not a later
/// process with the dead one's pid. `created` is the session's, when it is recorded (without it only the pid is
/// asked). The same judgement as the start's (`end_unfinished`).
pub fn lock_holder_running(pid: u32, created: Option<SystemTime>) -> bool {
    pid == process::id()
        || (process_alive(pid) && !created.is_some_and(|created| pid_reused(pid, created)))
}

fn same_folder(left: &Path, right: &Path) -> bool {
    left == right || matches!((left.canonicalize(), right.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

/// How a session shows in the sidebar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shown {
    Working,
    NeedsInput,
    Idle,
    Ended,
    Failed,
}

impl Shown {
    /// What the record shows: no state yet is an idle session that has not been given a turn.
    pub fn of(record: &SessionRecord) -> Self {
        match (record.ended.is_some(), record.state) {
            (true, Some(SessionState::Failed)) => Self::Failed,
            (true, _) => Self::Ended,
            (false, Some(SessionState::Working)) => Self::Working,
            (false, Some(SessionState::NeedsInput)) => Self::NeedsInput,
            (false, Some(SessionState::Failed)) => Self::Failed,
            (false, _) => Self::Idle,
        }
    }

    /// The icon, none for an ended session (docs/marca.md: the icon is never the only sign: the label says it too).
    pub fn glyph(self) -> Option<&'static str> {
        match self {
            Self::Working => Some("\u{25cf}"),
            Self::NeedsInput => Some("\u{25ec}"),
            Self::Idle => Some("\u{2713}"),
            Self::Ended => None,
            Self::Failed => Some("\u{2717}"),
        }
    }

    /// The state colour of the dark theme.
    pub fn color(self) -> Rgba {
        match self {
            Self::Working => OSCURO.estado.trabajando,
            Self::NeedsInput => OSCURO.estado.esperando,
            Self::Idle => OSCURO.estado.hecho,
            Self::Ended => OSCURO.estado.cancelado,
            Self::Failed => OSCURO.estado.fallido,
        }
    }

    /// Whether the session still runs.
    pub fn running(self) -> bool {
        matches!(self, Self::Working | Self::NeedsInput | Self::Idle)
    }
}

/// Whether starting a session asks the trust gate first (T8 done-when 10).
#[derive(Clone)]
pub enum TrustGate {
    /// No gate: the headless tests that are not about trust start sessions straight away.
    Off,
    /// The trust file and the settings the gate reads.
    Store(Arc<TrustStore>),
    /// The trust file could not be placed: no session starts (fail closed); the reason.
    Unavailable(String),
}

/// Gemini CLI's system settings file (Q-229): `GEMINI_CLI_SYSTEM_SETTINGS_PATH` when set, otherwise the one of `os`
/// (as [`std::env::consts::OS`] names it).
pub fn gemini_system_settings(os: &str, env: Option<OsString>) -> PathBuf {
    if let Some(path) = env.filter(|path| !path.is_empty()) {
        return PathBuf::from(path);
    }
    match os {
        "macos" => PathBuf::from("/Library/Application Support/GeminiCli/settings.json"),
        "windows" => PathBuf::from(r"C:\ProgramData\gemini-cli\settings.json"),
        _ => PathBuf::from("/etc/gemini-cli/settings.json"),
    }
}

/// The app's gate: `trust.json` beside the state file, reading the user's home settings and Gemini's system
/// settings; [`TrustGate::Unavailable`] when there is no state file or no home folder.
pub fn trust_gate(state_file: Option<&StateFile>) -> TrustGate {
    let Some(folder) = state_file.and_then(|file| file.path().parent()) else {
        return TrustGate::Unavailable(strings::TRUST_NO_CONFIG.to_owned());
    };
    let Some(home) = std::env::home_dir() else {
        return TrustGate::Unavailable(strings::TRUST_NO_HOME.to_owned());
    };
    let system = gemini_system_settings(
        std::env::consts::OS,
        std::env::var_os("GEMINI_CLI_SYSTEM_SETTINGS_PATH"),
    );
    TrustGate::Store(Arc::new(
        TrustStore::at(folder.join("trust.json"))
            .with_home(home)
            .with_gemini_settings(vec![system]),
    ))
}

/// One file of the trust dialog: its path, how it differs from the trusted list, and its notes (an outside link's
/// message, a hook script outside the workspace).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrustLine {
    pub path: String,
    pub change: Option<Change>,
    pub notes: Vec<String>,
}

/// What the trust dialog shows, read from the gate's [`TrustShown`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrustDialog {
    pub workspace: PathBuf,
    /// Whether something was trusted before (the list changed) or nothing was.
    pub changed: bool,
    /// Each agent with files in the workspace, and its files.
    pub agents: Vec<(String, Vec<TrustLine>)>,
    /// The same, in the session's worktree (checked out from `HEAD`), paths without the [`WORKTREE`] prefix.
    pub worktree: Vec<(String, Vec<TrustLine>)>,
    /// The trusted workspace files that are gone.
    pub gone: Vec<String>,
    /// The trusted worktree files that are gone, without the prefix.
    pub worktree_gone: Vec<String>,
    /// Why the trust file counted as empty, if it did.
    pub warning: Option<String>,
}

impl TrustDialog {
    pub fn of(shown: &TrustShown) -> Self {
        let mut agents = Vec::new();
        let mut worktree = Vec::new();
        for agent in shown.list() {
            let (mut own, mut theirs) = (Vec::new(), Vec::new());
            for file in &agent.files {
                let line = |path: &str| TrustLine {
                    path: path.to_owned(),
                    change: shown.change(&file.path),
                    notes: file
                        .outside
                        .iter()
                        .map(|outside| outside.message())
                        .chain(file.note.clone())
                        .collect(),
                };
                match file.path.strip_prefix(WORKTREE) {
                    Some(path) => theirs.push(line(path)),
                    None => own.push(line(&file.path)),
                }
            }
            if !own.is_empty() {
                agents.push((agent.agent.clone(), own));
            }
            if !theirs.is_empty() {
                worktree.push((agent.agent.clone(), theirs));
            }
        }
        let (mut gone, mut worktree_gone) = (Vec::new(), Vec::new());
        let changed = match shown.status() {
            Status::Changed(changes) => {
                for (path, change) in changes {
                    if *change != Change::Gone {
                        continue;
                    }
                    match path.strip_prefix(WORKTREE) {
                        Some(path) => worktree_gone.push(path.to_owned()),
                        None => gone.push(path.clone()),
                    }
                }
                true
            }
            _ => false,
        };
        Self {
            workspace: shown.workspace().to_path_buf(),
            changed,
            agents,
            worktree,
            gone,
            worktree_gone,
            warning: shown.error().map(strings::trust_file_unusable),
        }
    }
}
