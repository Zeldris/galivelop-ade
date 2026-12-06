//! The state of a running session, followed from what its agent sends (T7, Q-187). UI-free: it only reads
//! [`AgentEvent`]s and says what the state is now; recording it is [`super::closing::LiveSession`]'s.

use crate::agent::AgentEvent;

use super::SessionState;

/// Follows one session's state. What it was not told stays `None`: nothing is guessed.
///
/// - A prompt sent: working.
/// - A permission request: needs input, until every request that came has been answered
///   ([`Self::permission_answered`]), then working again.
/// - A turn ended: idle. A turn that failed ([`AgentEvent::Error`]): failed, until the next prompt.
/// - The process ended during a turn: failed. Outside a turn: failed when it exited with an error it was not asked
///   for, ended otherwise (a close, a clean exit, or an exit the system could not describe).
/// - Chunks, tool calls and plans ([`AgentEvent::Update`]) say nothing about the state and leave it as it is.
/// - Once the session is over (process ended, or [`Self::close`]) every event is ignored.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StateTracker {
    state: Option<SessionState>,
    pending: usize,
    over: bool,
}

impl StateTracker {
    /// A session whose state is not known yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// The state now; `None` while none was learned.
    pub fn state(&self) -> Option<SessionState> {
        self.state
    }

    /// Whether the session is over: its process ended or it was closed.
    pub fn is_over(&self) -> bool {
        self.over
    }

    /// Whether a turn is running: working, or waiting for an answer.
    pub fn turn_running(&self) -> bool {
        !self.over
            && matches!(
                self.state,
                Some(SessionState::Working | SessionState::NeedsInput)
            )
    }

    /// How many permission requests wait for an answer.
    pub fn pending_permissions(&self) -> usize {
        self.pending
    }

    fn set(&mut self, state: SessionState) -> Option<SessionState> {
        (self.state != Some(state)).then(|| {
            self.state = Some(state);
            state
        })
    }

    /// A prompt was sent: working. Returns the new state when it changed.
    pub fn prompt_sent(&mut self) -> Option<SessionState> {
        if self.over {
            return None;
        }
        self.pending = 0;
        self.set(SessionState::Working)
    }

    /// One pending permission request was answered (or withdrawn). Working again when none is left.
    pub fn permission_answered(&mut self) -> Option<SessionState> {
        if self.over || self.pending == 0 {
            return None;
        }
        self.pending -= 1;
        if self.pending == 0 && self.state == Some(SessionState::NeedsInput) {
            return self.set(SessionState::Working);
        }
        None
    }

    /// The session's own count of waiting requests (its `PermissionDesk`): the truth when known, since requests also
    /// stop waiting with no event (withdrawn, or answered at once by the policy). Only touches a running turn.
    pub fn sync_pending(&mut self, waiting: usize) -> Option<SessionState> {
        if !self.turn_running() {
            return None;
        }
        self.pending = waiting;
        self.set(if waiting == 0 {
            SessionState::Working
        } else {
            SessionState::NeedsInput
        })
    }

    /// Every pending request was answered `cancelled` by a cancel: working until the turn ends.
    pub fn pending_cancelled(&mut self) -> Option<SessionState> {
        self.sync_pending(0)
    }

    /// The session was closed by the ADE: ended, whatever came before (a failure is kept).
    pub fn close(&mut self) -> Option<SessionState> {
        if self.over {
            return None;
        }
        self.over = true;
        self.pending = 0;
        if self.state == Some(SessionState::Failed) {
            return None;
        }
        self.set(SessionState::Ended)
    }

    /// Follows one event. Returns the new state when it changed.
    pub fn event(&mut self, event: &AgentEvent) -> Option<SessionState> {
        if self.over {
            return None;
        }
        match event {
            AgentEvent::Update(_) => None,
            AgentEvent::Permission(_) => {
                self.pending += 1;
                self.set(SessionState::NeedsInput)
            }
            AgentEvent::TurnEnded { .. } => {
                self.pending = 0;
                self.set(SessionState::Idle)
            }
            AgentEvent::Error(_) => {
                self.pending = 0;
                self.set(SessionState::Failed)
            }
            AgentEvent::Ended(end) => {
                let in_turn = self.turn_running();
                let failed_exit = !end.killed && end.status.is_some_and(|status| !status.success());
                self.over = true;
                self.pending = 0;
                if self.state == Some(SessionState::Failed) {
                    return None;
                }
                self.set(if in_turn || failed_exit {
                    SessionState::Failed
                } else {
                    SessionState::Ended
                })
            }
        }
    }
}
