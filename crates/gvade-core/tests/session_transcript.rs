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

fn tool_call(id: &str) -> AgentEvent {
    update(SessionUpdate::ToolCall(ToolCall::new(
        id.to_owned(),
        format!("call {id}"),
    )))
}

#[test]
fn a_long_history_is_cut_behind_a_marker_and_stays_within_its_cap() {
    use gvade_core::session::transcript::{KEEP_ENTRIES, MAX_ENTRIES, Transcript};
    let mut transcript = Transcript::new();
    let total = MAX_ENTRIES * 3;
    for n in 0..total {
        transcript.push_user(&format!("m{n}"));
        // Chunks of another sort in between keep each message its own entry.
        transcript.apply(&update(SessionUpdate::AgentMessageChunk(text("a"))));
    }
    let entries = transcript.entries();
    assert!(entries.len() <= MAX_ENTRIES, "{}", entries.len());
    assert!(entries.len() >= KEEP_ENTRIES);
    let Entry::Trimmed(dropped) = entries[0] else {
        panic!("no marker: {:?}", entries[0]);
    };
    assert_eq!(dropped + entries.len() - 1, total * 2);
    assert_eq!(
        entries.last(),
        Some(&Entry::Agent("a".to_owned())),
        "the newest is kept"
    );
}

#[test]
fn a_tool_update_after_the_history_was_cut_finds_its_call_or_is_ignored() {
    use gvade_core::session::transcript::{MAX_ENTRIES, Transcript};
    let mut transcript = Transcript::new();
    transcript.apply(&tool_call("old"));
    for n in 0..MAX_ENTRIES {
        transcript.apply(&tool_call(&format!("t{n}")));
    }
    let done = ToolCallUpdateFields::new().status(ToolCallStatus::Completed);
    // The first call was dropped: its late update changes nothing and does not panic.
    let before = transcript.entries().to_vec();
    transcript.apply(&update(SessionUpdate::ToolCallUpdate(ToolCallUpdate::new(
        "old".to_owned(),
        done.clone(),
    ))));
    assert_eq!(transcript.entries(), before.as_slice());
    // A call that was kept is updated in place, and no other.
    let last = format!("t{}", MAX_ENTRIES - 1);
    transcript.apply(&update(SessionUpdate::ToolCallUpdate(ToolCallUpdate::new(
        last.clone(),
        done,
    ))));
    let completed: Vec<_> = transcript
        .entries()
        .iter()
        .filter_map(|e| match e {
            Entry::Tool(tool) if tool.status == ToolCallStatus::Completed => Some(tool.id.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(completed, vec![last]);
    // The plan is still found after a cut: it is replaced, not added again.
    for _ in 0..MAX_ENTRIES {
        transcript.apply(&update(plan(false)));
        transcript.apply(&tool_call("again"));
    }
    transcript.apply(&update(plan(true)));
    let plans = transcript
        .entries()
        .iter()
        .filter(|e| matches!(e, Entry::Plan(_)))
        .count();
    assert_eq!(plans, 1);
}

#[test]
fn a_huge_message_is_cut_with_a_marker() {
    use gvade_core::session::transcript::{CUT_TEXT, MAX_TEXT_BYTES, Transcript};
    let mut transcript = Transcript::new();
    let piece = "é".repeat(MAX_TEXT_BYTES / 2 + 10);
    for _ in 0..3 {
        transcript.apply(&update(SessionUpdate::AgentMessageChunk(text(&piece))));
    }
    let Entry::Agent(words) = &transcript.entries()[0] else {
        panic!("not a message");
    };
    assert!(words.len() <= MAX_TEXT_BYTES + CUT_TEXT.len());
    assert!(words.ends_with(CUT_TEXT));
}

/// T8 done-when 8: the modes in which an agent approves edits or commands by itself, and the ones that ask.
#[test]
fn auto_approve_modes_are_classified_per_agent() {
    use gvade_core::agent::permission::is_auto_approve;
    let table = [
        ("claude", "acceptEdits", true),
        ("claude", "bypassPermissions", true),
        ("claude", "auto", true),
        ("claude", "default", false),
        ("claude", "plan", false),
        ("gemini", "auto_edit", true),
        ("gemini", "yolo", true),
        ("gemini", "default", false),
        ("gemini", "plan", false),
        ("codex", "agent", true),
        ("codex", "agent-full-access", true),
        ("codex", "read-only", false),
        // A mode id is only auto-approve for the agent that has it.
        ("gemini", "bypassPermissions", false),
        ("opencode", "yolo", false),
    ];
    for (agent, mode, expected) in table {
        assert_eq!(is_auto_approve(agent, mode), expected, "{agent} {mode}");
    }
}

/// Q-235: Codex's `workspace-write` runs commands inside its sandbox without asking, so it is warned of too.
#[test]
fn codex_workspace_write_is_auto_approve() {
    use gvade_core::agent::permission::is_auto_approve;
    assert!(is_auto_approve("codex", "workspace-write"));
    assert!(!is_auto_approve("codex", "read-only"));
}

/// The transcript keeps the mode the agent last reported.
#[test]
fn the_transcript_keeps_the_last_mode() {
    use gvade_core::agent::acp::CurrentModeUpdate;
    use gvade_core::session::transcript::Transcript;
    let mut transcript = Transcript::new();
    assert_eq!(transcript.mode(), None);
    for mode in ["yolo", "default"] {
        transcript.apply(&update(SessionUpdate::CurrentModeUpdate(
            CurrentModeUpdate::new(mode.to_owned()),
        )));
        assert_eq!(transcript.mode(), Some(mode));
    }
}
