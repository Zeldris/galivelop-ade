//! Running sessions and closing them (T7, Q-180): closing a workspace or the app ends its sessions with
//! [`Agent::close`], after the caller was told which of them are in a turn. Worktrees and branches stay.

use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::time::{Instant, SystemTime};

use crate::agent::permission::PermissionDesk;
use crate::agent::{Agent, AgentError, AgentEvent};
use crate::git::GitCli;
use crate::state::AppState;

use super::SessionState;
use super::lock::{UnlockOutcome, unlock_worktree};
use super::recorder::{Recorder, repo_id};
use super::states::StateTracker;
use super::store::Store;
use super::transcript::Transcript;

/// A session whose agent is running in this process: its agent, its events and its followed state.
pub struct LiveSession {
    id: String,
    workspace_root: PathBuf,
    worktree: PathBuf,
    agent: Box<dyn Agent>,
    events: Receiver<AgentEvent>,
    tracker: StateTracker,
    transcript: Transcript,
    recorder: Option<Recorder>,
    closed: bool,
    /// Why a write to the agent failed, read from its end and not yet taken.
    write_failure: Option<String>,
    desk: Option<PermissionDesk>,
    owner: Option<(GitCli, u32)>,
    unlock: Option<Result<UnlockOutcome, String>>,
}

/// What closing one session did.
#[derive(Debug)]
pub struct CloseReport {
    /// The ADE's id of the session.
    pub id: String,
    /// False when it was closed already: nothing was done.
    pub did_close: bool,
    /// Why the agent could not be closed cleanly; the session is recorded as ended anyway.
    pub agent_error: Option<AgentError>,
    /// What became of the worktree's lock: `None` when nothing was tried (closed already), `Err` when git failed,
    /// `Ok(HeldByOther)` when a lock that is not ours was left alone.
    pub unlock: Option<Result<UnlockOutcome, String>>,
}

impl Drop for LiveSession {
    /// Whatever the transcript still holds back reaches the store; the recorder's own drop writes the queue.
    fn drop(&mut self) {
        if let Some(rec) = &mut self.recorder {
            rec.settle(&self.transcript);
        }
    }
}

impl LiveSession {
    /// A session with `agent` started, `events` the channel its `start_session` returned and `id` its record's id.
    pub fn new(
        id: impl Into<String>,
        workspace_root: impl Into<PathBuf>,
        worktree: impl Into<PathBuf>,
        agent: Box<dyn Agent>,
        events: Receiver<AgentEvent>,
    ) -> Self {
        let desk = agent.permission_desk();
        Self {
            id: id.into(),
            workspace_root: workspace_root.into(),
            worktree: worktree.into(),
            agent,
            events,
            tracker: StateTracker::new(),
            transcript: Transcript::new(),
            recorder: None,
            closed: false,
            write_failure: None,
            desk,
            owner: None,
            unlock: None,
        }
    }

    /// Uses another permission desk than the agent's own (for agents that do not hand theirs out).
    pub fn with_desk(mut self, desk: PermissionDesk) -> Self {
        self.desk = Some(desk);
        self
    }

    /// Whose lock this session's worktree carries: with it, the worktree is unlocked as soon as the agent process
    /// ends by itself, not only on [`Self::close`].
    pub fn with_lock_owner(mut self, git: GitCli, pid: u32) -> Self {
        self.owner = Some((git, pid));
        self
    }

    /// Writes the transcript to `store` as it grows, under the repo id [`repo_id`] gives for the workspace root and
    /// this session's id. Pass `Store::in_data_dir()` as it is: when it fails the reason is in
    /// [`Self::record_problem`]. Not on by default, so tests and tools do not write to the user's data folder.
    pub fn with_store(mut self, store: Result<Store, super::store::StoreError>) -> Self {
        self.recorder = Some(Recorder::new(
            store,
            &repo_id(&self.workspace_root),
            &self.id,
        ));
        self
    }

    /// The first problem recording the transcript had, once: the store could not be opened, or a write failed.
    pub fn record_problem(&self) -> Option<String> {
        let rec = self.recorder.as_ref()?;
        rec.take_error()
            .map(|e| e.to_string())
            .or_else(|| rec.unavailable().map(ToString::to_string))
    }

    fn record_transcript(&mut self) {
        let settled = !self.tracker.turn_running();
        if let Some(rec) = &mut self.recorder {
            if settled || self.closed {
                rec.settle(&self.transcript);
            } else {
                rec.record(&self.transcript);
            }
        }
    }

    fn release(&mut self, git: &GitCli, pid: u32) {
        if self.unlock.is_none() {
            self.unlock = Some(
                unlock_worktree(git, &self.workspace_root, &self.worktree, pid, &self.id)
                    .map_err(|error| error.to_string()),
            );
        }
    }

    /// The ADE's id of the session.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// The workspace it belongs to.
    pub fn workspace_root(&self) -> &Path {
        &self.workspace_root
    }

    /// The state followed so far.
    pub fn state(&self) -> Option<SessionState> {
        self.tracker.state()
    }

    /// Whether closing now would cut a turn short. Call [`Self::pump`] first so it is current.
    pub fn would_interrupt(&self) -> bool {
        !self.closed && self.tracker.turn_running()
    }

    fn record(&self, app: &mut AppState, now: SystemTime, changed: Option<SessionState>) {
        if let Some(state) = changed {
            app.set_session_state(&self.id, state);
        }
        if self.tracker.is_over() {
            app.end_session(&self.id, now);
        }
    }

    /// What the session said and did so far.
    pub fn transcript(&self) -> &Transcript {
        &self.transcript
    }

    /// Since when the oldest line not yet written to the agent waits ([`Agent::waiting_since`]); `None` once closed.
    pub fn waiting_since(&self) -> Option<Instant> {
        if self.closed {
            return None;
        }
        self.agent.waiting_since()
    }

    /// Why writing to the agent failed, once: known when a pump reads the end of its process. `None` for a session
    /// that was closed, whose broken writes are expected.
    pub fn take_write_failure(&mut self) -> Option<String> {
        if self.closed {
            return None;
        }
        self.write_failure.take()
    }

    /// Records what the person sent in the transcript.
    pub fn note_user(&mut self, text: &str) {
        self.transcript.push_user(text);
        self.record_transcript();
    }

    /// Records a line of the ADE's own in the transcript ([`crate::session::transcript::Entry::Note`]).
    pub fn note(&mut self, text: &str) {
        self.transcript.push_note(text);
        self.record_transcript();
    }

    /// Reads every event waiting and records the state it leads to in `app`. Returns the state now.
    pub fn pump(&mut self, app: &mut AppState, now: SystemTime) -> Option<SessionState> {
        self.pump_changes(app, now);
        self.tracker.state()
    }

    /// [`Self::pump`], saying whether it changed anything: the transcript, a record or the worktree's lock.
    pub fn pump_changes(&mut self, app: &mut AppState, now: SystemTime) -> bool {
        let mut changed_any = false;
        while let Ok(event) = self.events.try_recv() {
            changed_any = true;
            if let AgentEvent::Ended(end) = &event {
                self.write_failure.clone_from(&end.write_failed);
            }
            self.transcript.apply(&event);
            let changed = self.tracker.event(&event);
            self.record(app, now, changed);
        }
        if changed_any {
            self.record_transcript();
        }
        if let Some(desk) = &self.desk {
            let changed = self.tracker.sync_pending(desk.pending());
            changed_any |= changed.is_some();
            self.record(app, now, changed);
        }
        if let Some(id) = self.agent.session_id()
            && app
                .session(&self.id)
                .is_some_and(|one| one.agent_session_id.is_none())
        {
            app.set_agent_session_id(&self.id, &id.to_string());
            changed_any = true;
        }
        if self.tracker.is_over()
            && let Some((git, pid)) = self.owner.clone()
        {
            changed_any |= self.unlock.is_none();
            self.release(&git, pid);
        }
        changed_any
    }

    /// Sends a prompt; the session is working until its turn ends.
    pub fn prompt(
        &mut self,
        text: &str,
        app: &mut AppState,
        now: SystemTime,
    ) -> Result<(), AgentError> {
        // The previous turn's last events first, or they would end this one.
        self.pump(app, now);
        self.agent.prompt(text)?;
        let changed = self.tracker.prompt_sent();
        self.record(app, now, changed);
        Ok(())
    }

    /// Cancels the turn: every pending request is answered `cancelled`.
    pub fn cancel(&mut self, app: &mut AppState, now: SystemTime) -> Result<(), AgentError> {
        self.agent.cancel()?;
        let changed = self.tracker.pending_cancelled();
        self.record(app, now, changed);
        Ok(())
    }

    /// One permission request of this session was answered or withdrawn.
    pub fn permission_answered(&mut self, app: &mut AppState, now: SystemTime) {
        let changed = match &self.desk {
            Some(desk) => self.tracker.sync_pending(desk.pending()),
            None => self.tracker.permission_answered(),
        };
        self.record(app, now, changed);
    }

    /// Ends the session: `close()` of the agent, the worktree unlocked, the record ended. Does nothing the second
    /// time. The caller asked the person first when [`Self::would_interrupt`] said so.
    pub fn close(
        &mut self,
        git: &GitCli,
        pid: u32,
        app: &mut AppState,
        now: SystemTime,
    ) -> CloseReport {
        if self.closed {
            return CloseReport {
                id: self.id.clone(),
                did_close: false,
                agent_error: None,
                unlock: None,
            };
        }
        // What the agent already said is still true: read it first, so a failure is kept.
        self.pump(app, now);
        self.closed = true;
        self.record_transcript();
        let agent_error = self.agent.close().err();
        let changed = self.tracker.close();
        self.record(app, now, changed);
        self.release(git, pid);
        CloseReport {
            id: self.id.clone(),
            did_close: true,
            agent_error,
            unlock: self.unlock.clone(),
        }
    }
}

/// The sessions running in this process.
#[derive(Default)]
pub struct OpenSessions {
    sessions: Vec<LiveSession>,
}

impl OpenSessions {
    /// No sessions.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a running session.
    pub fn add(&mut self, session: LiveSession) {
        self.sessions.push(session);
    }

    /// The session with this ADE id, to read.
    pub fn get(&self, id: &str) -> Option<&LiveSession> {
        self.sessions.iter().find(|one| one.id == id)
    }

    /// The session with this ADE id.
    pub fn get_mut(&mut self, id: &str) -> Option<&mut LiveSession> {
        self.sessions.iter_mut().find(|one| one.id == id)
    }

    /// Reads the waiting events of every session into `app`; says whether anything changed.
    pub fn pump(&mut self, app: &mut AppState, now: SystemTime) -> bool {
        let mut changed = false;
        for session in &mut self.sessions {
            changed |= session.pump_changes(app, now);
        }
        changed
    }

    /// The ids of the sessions of `workspace` (all of them when `None`) that closing would cut in a turn: what
    /// the UI asks the person about first. Reads nothing new: call [`Self::pump`] first.
    pub fn would_interrupt(&self, workspace: Option<&Path>) -> Vec<String> {
        self.sessions
            .iter()
            .filter(|one| workspace.is_none_or(|root| one.workspace_root == root))
            .filter(|one| one.would_interrupt())
            .map(|one| one.id.clone())
            .collect()
    }

    /// Closes the sessions of the workspace at `root`.
    pub fn close_workspace(
        &mut self,
        root: &Path,
        git: &GitCli,
        pid: u32,
        app: &mut AppState,
        now: SystemTime,
    ) -> Vec<CloseReport> {
        self.close_where(Some(root), git, pid, app, now)
    }

    /// Closes every session: the app is closing.
    pub fn close_all(
        &mut self,
        git: &GitCli,
        pid: u32,
        app: &mut AppState,
        now: SystemTime,
    ) -> Vec<CloseReport> {
        self.close_where(None, git, pid, app, now)
    }

    fn close_where(
        &mut self,
        workspace: Option<&Path>,
        git: &GitCli,
        pid: u32,
        app: &mut AppState,
        now: SystemTime,
    ) -> Vec<CloseReport> {
        self.sessions
            .iter_mut()
            .filter(|one| workspace.is_none_or(|root| one.workspace_root == root))
            .map(|one| one.close(git, pid, app, now))
            .collect()
    }
}
