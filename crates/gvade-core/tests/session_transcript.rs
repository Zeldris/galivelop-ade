//! Done-when 14 and 17 of T7 (core side): a live session keeps what its agent said and did, and the spend it reported.

use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::time::UNIX_EPOCH;

use gvade_core::agent::acp::{
    ContentChunk, Cost, Plan, PlanEntry, PlanEntryPriority, PlanEntryStatus, SessionUpdate,
    StopReason, ToolCall, ToolCallStatus, ToolCallUpdate, ToolCallUpdateFields, ToolKind,
};
use gvade_core::agent::permission::PermissionPolicy;
use gvade_core::agent::{Agent, AgentError, AgentEvent, Spend};
use gvade_core::session::transcript::{Entry, ToolEntry};
use gvade_core::session::{LiveSession, OpenSessions};
use gvade_core::state::AppState;

struct Fake;

impl Agent for Fake {
    fn start_session(
        &mut self,
        _: &Path,
        _: Arc<dyn PermissionPolicy>,
    ) -> Result<Receiver<AgentEvent>, AgentError> {
        Err(AgentError::AlreadyStarted)
    }
    fn session_id(&self) -> Option<gvade_core::agent::acp::SessionId> {
        None
    }
    fn prompt(&mut self, _: &str) -> Result<(), AgentError> {
        Ok(())
    }
    fn cancel(&mut self) -> Result<(), AgentError> {
        Ok(())
    }
    fn close(&mut self) -> Result<(), AgentError> {
        Ok(())
    }
}

fn update(update: SessionUpdate) -> AgentEvent {
    AgentEvent::Update(Box::new(update))
}

fn text(chunk: &str) -> ContentChunk {
    ContentChunk::new(chunk.to_owned().into())
}

fn plan(done: bool) -> SessionUpdate {
    let status = if done {
        PlanEntryStatus::Completed
    } else {
        PlanEntryStatus::Pending
    };
    SessionUpdate::Plan(Plan::new(vec![PlanEntry::new(
        "write it",
        PlanEntryPriority::Medium,
        status,
    )]))
}

fn live(events: Vec<AgentEvent>) -> OpenSessions {
    let (sender, receiver) = mpsc::channel();
    for event in events {
        sender.send(event).expect("sent");
    }
    let mut open = OpenSessions::new();
    open.add(LiveSession::new(
        "one",
        "/r",
        "/r/w",
        Box::new(Fake),
        receiver,
    ));
    let mut app = AppState::default();
    open.pump(&mut app, UNIX_EPOCH);
    open
}

#[test]
fn chunks_join_tool_calls_update_in_place_and_the_plan_is_replaced() {
    let call = ToolCall::new("t1", "Read a.rs").kind(ToolKind::Read);
    let done = ToolCallUpdateFields::new()
        .status(ToolCallStatus::Completed)
        .title("Read a.rs (12 lines)".to_owned());
    let open = live(vec![
        update(SessionUpdate::AgentThoughtChunk(text("hm, "))),
        update(SessionUpdate::AgentThoughtChunk(text("ok"))),
        update(SessionUpdate::AgentMessageChunk(text("Hel"))),
        update(SessionUpdate::AgentMessageChunk(text("lo"))),
        update(SessionUpdate::ToolCall(call)),
        update(plan(false)),
        update(SessionUpdate::ToolCallUpdate(ToolCallUpdate::new(
            "t1", done,
        ))),
        update(plan(true)),
    ]);
    let entries = open.get("one").expect("live").transcript().entries();
    assert_eq!(entries.len(), 4, "{entries:?}");
    assert_eq!(entries[0], Entry::Thought("hm, ok".to_owned()));
    assert_eq!(entries[1], Entry::Agent("Hello".to_owned()));
    assert_eq!(
        entries[2],
        Entry::Tool(ToolEntry {
            id: "t1".to_owned(),
            kind: ToolKind::Read,
            title: "Read a.rs (12 lines)".to_owned(),
            status: ToolCallStatus::Completed,
        })
    );
    assert_eq!(
        entries[3],
        Entry::Plan(vec![("write it".to_owned(), PlanEntryStatus::Completed)])
    );
}

#[test]
fn the_spend_is_the_last_one_reported_and_unknown_before() {
    let ended = |cost: Option<Cost>| AgentEvent::TurnEnded {
        stop_reason: StopReason::EndTurn,
        spend: Spend { cost, usage: None },
    };
    let none = live(vec![ended(None)]);
    assert!(
        none.get("one")
            .expect("live")
            .transcript()
            .spend()
            .is_none()
    );
    let open = live(vec![
        ended(Some(Cost::new(0.5, "USD"))),
        ended(None),
        ended(Some(Cost::new(1.25, "USD"))),
    ]);
    let spend = open.get("one").expect("live").transcript().spend().cloned();
    assert_eq!(spend.and_then(|s| s.cost).map(|c| c.amount), Some(1.25));
}

#[test]
fn a_later_turn_with_usage_but_no_cost_keeps_the_known_cost() {
    use gvade_core::agent::acp::Usage;
    let open = live(vec![
        AgentEvent::TurnEnded {
            stop_reason: StopReason::EndTurn,
            spend: Spend {
                cost: Some(Cost::new(2.0, "USD")),
                usage: None,
            },
        },
        AgentEvent::TurnEnded {
            stop_reason: StopReason::EndTurn,
            spend: Spend {
                cost: None,
                usage: Some(Usage::new(30, 10, 20)),
            },
        },
    ]);
    let spend = open
        .get("one")
        .expect("live")
        .transcript()
        .spend()
        .cloned()
        .expect("spend");
    assert_eq!(spend.cost.map(|c| c.amount), Some(2.0));
    assert_eq!(spend.usage.map(|u| u.total_tokens), Some(30));
}
