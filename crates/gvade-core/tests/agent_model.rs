//! The shared agent model: the `Agent` trait, its events and the permission policy, without a child process.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use gvade_core::agent::acp::{
    ContentChunk, Cost, PermissionOption, PermissionOptionKind, RequestPermissionOutcome,
    RequestPermissionRequest, SelectedPermissionOutcome, SessionId, SessionUpdate, StopReason,
    ToolCallUpdate, ToolCallUpdateFields, Usage,
};
use gvade_core::agent::permission::{PermissionDesk, PermissionPolicy, PermissionReply};
use gvade_core::agent::{Agent, AgentError, AgentEvent, Spend};

const WAIT: Duration = Duration::from_secs(20);

fn request(call: &str) -> RequestPermissionRequest {
    RequestPermissionRequest::new(
        "session",
        ToolCallUpdate::new(call.to_owned(), ToolCallUpdateFields::new()),
        vec![
            PermissionOption::new("yes", "Allow", PermissionOptionKind::AllowOnce),
            PermissionOption::new("no", "Reject", PermissionOptionKind::RejectOnce),
        ],
    )
}

fn choose(kind: PermissionOptionKind) -> Arc<dyn PermissionPolicy> {
    Arc::new(
        move |request: &RequestPermissionRequest, reply: PermissionReply| {
            let option = request
                .options
                .iter()
                .find(|option| option.kind == kind)
                .expect("an option of the kind");
            reply.select(option.option_id.clone());
        },
    )
}

fn allow() -> Arc<dyn PermissionPolicy> {
    choose(PermissionOptionKind::AllowOnce)
}

fn deny() -> Arc<dyn PermissionPolicy> {
    choose(PermissionOptionKind::RejectOnce)
}

fn never() -> Arc<dyn PermissionPolicy> {
    Arc::new(|_: &RequestPermissionRequest, _: PermissionReply| {})
}

fn selected(option: &'static str) -> RequestPermissionOutcome {
    RequestPermissionOutcome::Selected(SelectedPermissionOutcome::new(option))
}

type Answer = (String, RequestPermissionOutcome);

fn answers() -> (Sender<Answer>, Receiver<Answer>) {
    mpsc::channel()
}

fn record(
    sender: &Sender<Answer>,
    call: &str,
) -> impl FnOnce(RequestPermissionOutcome) + Send + 'static {
    let (sender, call) = (sender.clone(), call.to_owned());
    move |outcome| {
        let _ = sender.send((call, outcome));
    }
}

fn answer(call: &str, outcome: RequestPermissionOutcome) -> Answer {
    (call.to_owned(), outcome)
}

#[test]
fn an_allow_policy_selects_the_allow_option() {
    let (sender, receiver) = answers();
    let desk = PermissionDesk::new(allow());
    desk.ask(&request("a"), record(&sender, "a"));
    assert_eq!(receiver.try_recv(), Ok(answer("a", selected("yes"))));
    assert_eq!(desk.pending(), 0);
}

#[test]
fn a_deny_policy_selects_the_reject_option() {
    let (sender, receiver) = answers();
    PermissionDesk::new(deny()).ask(&request("a"), record(&sender, "a"));
    assert_eq!(receiver.try_recv(), Ok(answer("a", selected("no"))));
}

#[test]
fn cancelling_the_turn_answers_every_pending_request_cancelled() {
    let (sender, receiver) = answers();
    let desk = PermissionDesk::new(never());
    desk.ask(&request("a"), record(&sender, "a"));
    desk.ask(&request("b"), record(&sender, "b"));
    assert_eq!(desk.pending(), 2);
    assert!(receiver.try_recv().is_err());
    desk.cancel_turn();
    assert_eq!(
        receiver.try_iter().collect::<Vec<_>>(),
        [
            answer("a", RequestPermissionOutcome::Cancelled),
            answer("b", RequestPermissionOutcome::Cancelled),
        ]
    );
    assert_eq!(desk.pending(), 0);
}

#[test]
fn a_request_that_arrives_after_the_cancel_is_cancelled_until_the_next_turn() {
    let (sender, receiver) = answers();
    let desk = PermissionDesk::new(allow());
    desk.cancel_turn();
    desk.ask(&request("late"), record(&sender, "late"));
    assert_eq!(
        receiver.try_recv(),
        Ok(answer("late", RequestPermissionOutcome::Cancelled))
    );
    desk.begin_turn();
    desk.ask(&request("next"), record(&sender, "next"));
    assert_eq!(receiver.try_recv(), Ok(answer("next", selected("yes"))));
}

/// A policy that hands the reply to the test, as a UI would keep it until the person answers.
fn keep() -> (Arc<dyn PermissionPolicy>, Receiver<PermissionReply>) {
    let (sender, receiver) = mpsc::channel();
    let sender = Mutex::new(sender);
    let policy = move |_: &RequestPermissionRequest, reply: PermissionReply| {
        let _ = sender.lock().expect("the sender").send(reply);
    };
    (Arc::new(policy), receiver)
}

#[test]
fn a_reply_may_come_later_from_another_thread() {
    let (sender, receiver) = answers();
    let (policy, replies) = keep();
    let desk = PermissionDesk::new(policy);
    desk.ask(&request("a"), record(&sender, "a"));
    let reply = replies.try_recv().expect("the reply");
    let delivered = thread::spawn(move || reply.select("no"))
        .join()
        .expect("done");
    assert!(delivered);
    assert_eq!(receiver.recv_timeout(WAIT), Ok(answer("a", selected("no"))));
}

#[test]
fn a_reply_after_the_cancel_changes_nothing() {
    let (sender, receiver) = answers();
    let (policy, replies) = keep();
    let desk = PermissionDesk::new(policy);
    desk.ask(&request("a"), record(&sender, "a"));
    desk.cancel_turn();
    assert!(!replies.try_recv().expect("the reply").select("yes"));
    assert_eq!(
        receiver.try_iter().collect::<Vec<_>>(),
        [answer("a", RequestPermissionOutcome::Cancelled)]
    );
}

#[test]
fn a_withdrawn_request_is_never_answered() {
    let (sender, receiver) = answers();
    let (policy, replies) = keep();
    let desk = PermissionDesk::new(policy);
    let ticket = desk.ask(&request("a"), record(&sender, "a"));
    assert!(desk.withdraw(ticket));
    assert!(!desk.withdraw(ticket));
    assert!(!replies.try_recv().expect("the reply").cancel());
    desk.cancel_turn();
    assert!(receiver.try_recv().is_err());
}

/// The least an agent does: a turn that sends a chunk, asks a permission and ends when it is answered.
#[derive(Default)]
struct Scripted {
    session: Option<(PathBuf, Sender<AgentEvent>, PermissionDesk)>,
}

impl Agent for Scripted {
    fn start_session(
        &mut self,
        cwd: &Path,
        policy: Arc<dyn PermissionPolicy>,
    ) -> Result<Receiver<AgentEvent>, AgentError> {
        let (sender, receiver) = mpsc::channel();
        self.session = Some((cwd.to_owned(), sender, PermissionDesk::new(policy)));
        Ok(receiver)
    }

    fn session_id(&self) -> Option<SessionId> {
        self.session.as_ref().map(|_| SessionId::new("session"))
    }

    fn prompt(&mut self, text: &str) -> Result<(), AgentError> {
        let (_, events, desk) = self.session.as_ref().ok_or(AgentError::NotStarted)?;
        desk.begin_turn();
        let chunk = ContentChunk::new(text.to_owned().into());
        let _ = events.send(AgentEvent::Update(Box::new(
            SessionUpdate::AgentMessageChunk(chunk),
        )));
        let request = request("a");
        let _ = events.send(AgentEvent::Permission(Box::new(request.clone())));
        let events = events.clone();
        desk.ask(&request, move |outcome| {
            let stop_reason = match outcome {
                RequestPermissionOutcome::Cancelled => StopReason::Cancelled,
                _ => StopReason::EndTurn,
            };
            let spend = Spend {
                cost: Some(Cost::new(0.25, "USD")),
                usage: Some(Usage::new(30, 10, 20)),
            };
            let _ = events.send(AgentEvent::TurnEnded { stop_reason, spend });
        });
        Ok(())
    }

    fn cancel(&mut self) -> Result<(), AgentError> {
        let (_, _, desk) = self.session.as_ref().ok_or(AgentError::NotStarted)?;
        desk.cancel_turn();
        Ok(())
    }

    fn close(&mut self) -> Result<(), AgentError> {
        self.session = None;
        Ok(())
    }
}

#[test]
fn an_agent_is_driven_through_the_trait_and_answers_on_its_channel() {
    let mut agent: Box<dyn Agent> = Box::new(Scripted::default());
    let error = agent.prompt("hi").expect_err("no session yet");
    assert!(error.to_string().contains("no session"), "{error}");
    let events = agent
        .start_session(Path::new("."), never())
        .expect("a session");
    assert_eq!(agent.session_id(), Some(SessionId::new("session")));
    agent.prompt("hi").expect("a turn");
    assert!(matches!(
        events.try_recv(),
        Ok(AgentEvent::Update(update)) if matches!(*update, SessionUpdate::AgentMessageChunk(_))
    ));
    assert!(matches!(events.try_recv(), Ok(AgentEvent::Permission(_))));
    assert!(events.try_recv().is_err(), "the turn waits for the answer");
    agent.cancel().expect("cancelled");
    let Ok(AgentEvent::TurnEnded { stop_reason, spend }) = events.try_recv() else {
        panic!("the end of the turn");
    };
    assert_eq!(stop_reason, StopReason::Cancelled);
    assert_eq!(spend.cost.expect("a cost").amount, 0.25);
    assert_eq!(spend.usage.expect("a usage").total_tokens, 30);
    agent.close().expect("closed");
    assert!(events.recv_timeout(WAIT).is_err(), "the channel is closed");
}
