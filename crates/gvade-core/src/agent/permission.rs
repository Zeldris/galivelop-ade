//! Permission requests (Q-142): a [`PermissionPolicy`] answers each one, at once or later, and the
//! [`PermissionDesk`] of a session makes sure each is answered exactly once, `cancelled` when its turn is cancelled.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use super::acp::{
    PermissionOptionId, RequestPermissionOutcome, RequestPermissionRequest,
    SelectedPermissionOutcome,
};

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
}

type Shared = Mutex<Pending>;

fn lock(shared: &Shared) -> MutexGuard<'_, Pending> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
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
        let answer = lock(&desk).waiting.remove(&self.ticket.0);
        answer.map(|answer| answer(outcome)).is_some()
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
        let waiting = {
            let mut pending = lock(&self.pending);
            pending.cancelled = true;
            std::mem::take(&mut pending.waiting)
        };
        for answer in waiting.into_values() {
            answer(RequestPermissionOutcome::Cancelled);
        }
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
