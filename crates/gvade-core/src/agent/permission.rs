//! Permission requests (Q-142): a [`PermissionPolicy`] answers each one, at once or later, and the
//! [`PermissionDesk`] of a session makes sure each is answered exactly once, `cancelled` when its turn is cancelled.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, Weak};
use std::thread::{self, ThreadId};

use super::acp::{
    CurrentModeUpdate, PermissionOptionId, RequestPermissionOutcome, RequestPermissionRequest,
    SelectedPermissionOutcome,
};

/// The `_meta` key of a [`CurrentModeUpdate`] whose mode lets the agent approve its own edits or commands, which the
/// ADE never selects (done-when 8 of T8); its value is the warning to show.
pub const AUTO_APPROVE_WARNING: &str = "gvade/autoApproveWarning";

/// The warning a mode update carries, when its mode lets the agent approve its own calls.
pub fn auto_approve_warning(update: &CurrentModeUpdate) -> Option<&str> {
    update.meta.as_ref()?.get(AUTO_APPROVE_WARNING)?.as_str()
}

/// The modes in which `claude` approves calls by itself (done-when 8 of T8), with what each lets through unasked. The
/// ask rules the adapter injects still send Edit, Write, MultiEdit, NotebookEdit and Bash to the ADE in every mode
/// (ask rules come before the mode, and `bypassPermissions` honours them). Source: Claude Code's permission docs as
/// summarised in `docs/research/approvals.md`, Q1 "Order of evaluation" and "Modes", read 2026-12-07.
pub(crate) const CLAUDE_AUTO_APPROVE_MODES: [(&str, &str); 3] = [
    (
        "acceptEdits",
        "would approve edits and file commands without asking; the ADE's ask rules still send them here",
    ),
    (
        "bypassPermissions",
        "approves every tool but edits and commands without asking: MCP tools, web fetches and reads",
    ),
    (
        "auto",
        "lets a classifier approve every tool but edits and commands without asking: MCP tools, web fetches and reads",
    ),
];

/// The modes in which Gemini CLI approves calls by itself: `auto_edit` (edits) and `yolo` (everything). Source:
/// `packages/cli/src/acp/acpUtils.ts` (`buildAvailableModes`) of <https://github.com/google-gemini/gemini-cli>, main
/// branch, as summarised in `docs/research/approvals.md` "Gemini CLI", read 2026-12-07.
const GEMINI_AUTO_APPROVE_MODES: [&str; 2] = ["auto_edit", "yolo"];

/// The modes in which codex-acp approves calls by itself: `workspace-write` (runs commands inside its sandbox without
/// asking, Q-235), `agent` (its default; a reviewer approves) and `agent-full-access` (never asks). Source:
/// `src/AgentMode.ts` of <https://github.com/agentclientprotocol/codex-acp>, main branch, as summarised in
/// `docs/research/approvals.md` "codex-acp", read 2026-12-07.
const CODEX_AUTO_APPROVE_MODES: [&str; 3] = ["workspace-write", "agent", "agent-full-access"];

/// Whether `mode_id` is a mode in which `agent` (its id in the offered list) approves edits or commands by itself:
/// the ADE never selects one, and a session that reports one is warned of (done-when 8 of T8). Another agent, or
/// another mode, is not one.
pub fn is_auto_approve(agent: &str, mode_id: &str) -> bool {
    match agent {
        "claude" => CLAUDE_AUTO_APPROVE_MODES
            .iter()
            .any(|(mode, _)| *mode == mode_id),
        "gemini" => GEMINI_AUTO_APPROVE_MODES.contains(&mode_id),
        "codex" => CODEX_AUTO_APPROVE_MODES.contains(&mode_id),
        _ => false,
    }
}

/// Decides on permission requests. It is called on the thread that reads the agent, so it must not block: a
/// decision that takes time keeps the [`PermissionReply`] and uses it later. Dropping the reply leaves the request
/// pending until the turn is cancelled.
pub trait PermissionPolicy: Send + Sync {
    fn decide(&self, request: &RequestPermissionRequest, reply: PermissionReply);
}

impl<F> PermissionPolicy for F
where
    F: Fn(&RequestPermissionRequest, PermissionReply) + Send + Sync,
{
    fn decide(&self, request: &RequestPermissionRequest, reply: PermissionReply) {
        self(request, reply);
    }
}

/// Names a request on its desk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PermissionTicket(u64);

type Answer = Box<dyn FnOnce(RequestPermissionOutcome) + Send>;

#[derive(Default)]
struct Pending {
    next: u64,
    cancelled: bool,
    waiting: BTreeMap<u64, Answer>,
    /// The threads running an answer a [`PermissionReply`] took.
    answering: Vec<ThreadId>,
}

#[derive(Default)]
struct Shared {
    pending: Mutex<Pending>,
    /// Told each time such an answer is done.
    answered: Condvar,
}

fn lock(shared: &Shared) -> MutexGuard<'_, Pending> {
    shared
        .pending
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

/// An answer the current thread is running, until dropped: also when the answer panics.
struct Answering<'a>(&'a Shared);

impl Drop for Answering<'_> {
    fn drop(&mut self) {
        let me = thread::current().id();
        let mut pending = lock(self.0);
        if let Some(index) = pending.answering.iter().position(|id| *id == me) {
            pending.answering.swap_remove(index);
        }
        drop(pending);
        self.0.answered.notify_all();
    }
}

/// The one use of the answer to a pending request.
pub struct PermissionReply {
    desk: Weak<Shared>,
    ticket: PermissionTicket,
}

impl PermissionReply {
    /// Answers the request; `false` when it no longer waits (cancelled, withdrawn, or the session is gone).
    pub fn answer(self, outcome: RequestPermissionOutcome) -> bool {
        let Some(desk) = self.desk.upgrade() else {
            return false;
        };
        let answer = {
            let mut pending = lock(&desk);
            let answer = pending.waiting.remove(&self.ticket.0);
            // Under the same lock, so a cancel sees the request either waiting or being answered.
            if answer.is_some() {
                pending.answering.push(thread::current().id());
            }
            answer
        };
        let Some(answer) = answer else {
            return false;
        };
        let _answering = Answering(&desk);
        answer(outcome);
        true
    }

    /// Answers `selected` with one of the request's options.
    pub fn select(self, option: impl Into<PermissionOptionId>) -> bool {
        self.answer(RequestPermissionOutcome::Selected(
            SelectedPermissionOutcome::new(option),
        ))
    }

    /// Answers `cancelled`.
    pub fn cancel(self) -> bool {
        self.answer(RequestPermissionOutcome::Cancelled)
    }
}

impl fmt::Debug for PermissionReply {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("PermissionReply")
            .field(&self.ticket)
            .finish()
    }
}

/// The permission requests of one session. Clones share it.
#[derive(Clone)]
pub struct PermissionDesk {
    policy: Arc<dyn PermissionPolicy>,
    pending: Arc<Shared>,
}

impl PermissionDesk {
    pub fn new(policy: Arc<dyn PermissionPolicy>) -> Self {
        Self {
            policy,
            pending: Arc::default(),
        }
    }

    /// Puts a request to the policy; `answer` writes the outcome to the agent and is called at most once. After
    /// [`PermissionDesk::cancel_turn`] it is called `cancelled` at once, without asking the policy.
    pub fn ask(
        &self,
        request: &RequestPermissionRequest,
        answer: impl FnOnce(RequestPermissionOutcome) + Send + 'static,
    ) -> PermissionTicket {
        let mut pending = lock(&self.pending);
        let ticket = PermissionTicket(pending.next);
        pending.next += 1;
        if pending.cancelled {
            drop(pending);
            answer(RequestPermissionOutcome::Cancelled);
        } else {
            pending.waiting.insert(ticket.0, Box::new(answer));
            drop(pending);
            let reply = PermissionReply {
                desk: Arc::downgrade(&self.pending),
                ticket,
            };
            self.policy.decide(request, reply);
        }
        ticket
    }

    /// A new turn: requests go to the policy again.
    pub fn begin_turn(&self) {
        lock(&self.pending).cancelled = false;
    }

    /// Answers every pending request `cancelled`, oldest first, and any that still arrives for this turn.
    pub fn cancel_turn(&self) {
        self.cancel_turn_after(|| ());
    }

    /// [`PermissionDesk::cancel_turn`], with `tell` run in between: when it runs no pending request can be answered
    /// by the policy any more, the answers the policy had already started on other threads are done, and no pending
    /// request has been answered `cancelled` yet. For telling the agent of the cancel first.
    pub fn cancel_turn_after<T>(&self, tell: impl FnOnce() -> T) -> T {
        let waiting = {
            let mut pending = lock(&self.pending);
            pending.cancelled = true;
            let waiting = std::mem::take(&mut pending.waiting);
            // An answer of this very thread is not waited for: it is the one cancelling.
            let me = thread::current().id();
            let done = self.pending.answered.wait_while(pending, |pending| {
                pending.answering.iter().any(|id| *id != me)
            });
            drop(done.unwrap_or_else(PoisonError::into_inner));
            waiting
        };
        let told = tell();
        for answer in waiting.into_values() {
            answer(RequestPermissionOutcome::Cancelled);
        }
        told
    }

    /// Forgets a request the agent abandoned, without answering it; `false` when it no longer waits.
    pub fn withdraw(&self, ticket: PermissionTicket) -> bool {
        // Bound first, so the closure is dropped after the lock is released.
        let answer = lock(&self.pending).waiting.remove(&ticket.0);
        answer.is_some()
    }

    /// How many requests wait for an answer.
    pub fn pending(&self) -> usize {
        lock(&self.pending).waiting.len()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::super::acp::{ToolCallUpdate, ToolCallUpdateFields};
    use super::*;

    #[test]
    fn while_the_agent_is_told_of_a_cancel_the_policy_can_no_longer_answer() {
        let (asked, replies) = mpsc::channel();
        let asked = Mutex::new(asked);
        let desk = PermissionDesk::new(Arc::new(
            move |_: &RequestPermissionRequest, reply: PermissionReply| {
                let _ = asked.lock().expect("the sender").send(reply);
            },
        ));
        let call = ToolCallUpdate::new("call", ToolCallUpdateFields::new());
        let request = RequestPermissionRequest::new("session", call, Vec::new());
        let (answered, outcomes) = mpsc::channel();
        desk.ask(&request, move |outcome| {
            let _ = answered.send(outcome);
        });
        let reply = replies.try_recv().expect("the reply");
        desk.cancel_turn_after(|| {
            assert!(!reply.select("allow"), "answered during the cancel");
            assert!(
                outcomes.try_recv().is_err(),
                "answered before the agent was told"
            );
        });
        assert_eq!(outcomes.try_recv(), Ok(RequestPermissionOutcome::Cancelled));
    }
}
