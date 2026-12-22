//! Done-when 7 of T7: the state of a session follows its agent's events; what is not known stays unknown.
#![cfg_attr(not(unix), allow(dead_code, unused_imports))]

use gvade_core::agent::acp::{
    ContentChunk, RequestPermissionRequest, SessionUpdate, StopReason, ToolCallUpdate,
    ToolCallUpdateFields,
};
use gvade_core::agent::process::ProcessEnd;
use gvade_core::agent::{AgentError, AgentEvent, Spend};
use gvade_core::session::{SessionState, StateTracker};

fn permission() -> AgentEvent {
    let call = ToolCallUpdate::new("call", ToolCallUpdateFields::new());
    AgentEvent::Permission(Box::new(RequestPermissionRequest::new(
        "s",
        call,
        Vec::new(),
    )))
}

fn turn_ended() -> AgentEvent {
    AgentEvent::TurnEnded {
        stop_reason: StopReason::EndTurn,
        spend: Spend::default(),
    }
}

fn chunk() -> AgentEvent {
    AgentEvent::Update(Box::new(SessionUpdate::AgentMessageChunk(
        ContentChunk::new("hi".to_owned().into()),
    )))
}

fn process_end(code: Option<i32>, killed: bool) -> AgentEvent {
    #[cfg(unix)]
    let status = code.map(|code| std::os::unix::process::ExitStatusExt::from_raw(code << 8));
    #[cfg(not(unix))]
    let status = {
        let _ = code;
        None
    };
    AgentEvent::Ended(ProcessEnd {
        status,
        killed,
        stderr_tail: String::new(),
        write_failed: None,
    })
}

fn working() -> StateTracker {
    let mut tracker = StateTracker::new();
    tracker.prompt_sent();
    tracker
}

#[test]
fn nothing_known_is_unknown_and_chunks_do_not_guess() {
    let mut tracker = StateTracker::new();
    assert_eq!(tracker.state(), None);
    assert_eq!(tracker.event(&chunk()), None);
    assert_eq!(tracker.state(), None);
    assert!(!tracker.turn_running());
}

#[test]
fn a_prompt_makes_it_work_and_a_chunk_changes_nothing() {
    let mut tracker = StateTracker::new();
    assert_eq!(tracker.prompt_sent(), Some(SessionState::Working));
    assert_eq!(tracker.event(&chunk()), None);
    assert_eq!(tracker.state(), Some(SessionState::Working));
    assert!(tracker.turn_running());
}

#[test]
fn a_permission_request_while_working_needs_input_and_the_answer_resumes() {
    let mut tracker = working();
    assert_eq!(tracker.event(&permission()), Some(SessionState::NeedsInput));
    assert!(tracker.turn_running());
    assert_eq!(tracker.permission_answered(), Some(SessionState::Working));
    assert_eq!(tracker.state(), Some(SessionState::Working));
}

#[test]
fn it_needs_input_until_every_pending_request_is_answered() {
    let mut tracker = working();
    tracker.event(&permission());
    assert_eq!(tracker.event(&permission()), None);
    assert_eq!(tracker.pending_permissions(), 2);
    assert_eq!(tracker.permission_answered(), None);
    assert_eq!(tracker.state(), Some(SessionState::NeedsInput));
    assert_eq!(tracker.permission_answered(), Some(SessionState::Working));
    // An answer nobody asked for does nothing.
    assert_eq!(tracker.permission_answered(), None);
    assert_eq!(tracker.state(), Some(SessionState::Working));
}

#[test]
fn a_turn_end_is_idle_also_with_a_request_unanswered() {
    let mut tracker = working();
    tracker.event(&permission());
    assert_eq!(tracker.event(&turn_ended()), Some(SessionState::Idle));
    assert_eq!(tracker.pending_permissions(), 0);
    assert!(!tracker.turn_running());
    assert_eq!(tracker.prompt_sent(), Some(SessionState::Working));
}

#[test]
fn a_failed_turn_is_failed_and_a_new_prompt_works_again() {
    let mut tracker = working();
    let error = AgentEvent::Error(AgentError::TurnInProgress);
    assert_eq!(tracker.event(&error), Some(SessionState::Failed));
    assert!(!tracker.turn_running());
    assert_eq!(tracker.prompt_sent(), Some(SessionState::Working));
}

#[cfg(unix)]
#[test]
fn the_process_ending_during_a_turn_is_failed_even_with_a_clean_exit() {
    for asking in [false, true] {
        let mut tracker = working();
        if asking {
            tracker.event(&permission());
        }
        assert_eq!(
            tracker.event(&process_end(Some(0), false)),
            Some(SessionState::Failed)
        );
        assert!(tracker.is_over());
    }
}

#[cfg(unix)]
#[test]
fn the_process_ending_outside_a_turn_is_ended_or_failed_by_how_it_exited() {
    let mut tracker = StateTracker::new();
    tracker.event(&turn_ended());
    assert_eq!(
        tracker.event(&process_end(Some(0), false)),
        Some(SessionState::Ended)
    );
    let mut tracker = StateTracker::new();
    tracker.event(&turn_ended());
    assert_eq!(
        tracker.event(&process_end(Some(3), false)),
        Some(SessionState::Failed)
    );
    // Killed by the ADE's close: ended, not failed.
    let mut tracker = StateTracker::new();
    tracker.event(&turn_ended());
    assert_eq!(
        tracker.event(&process_end(Some(1), true)),
        Some(SessionState::Ended)
    );
}

#[test]
fn a_failure_is_kept_when_the_process_ends_after() {
    let mut tracker = working();
    tracker.event(&AgentEvent::Error(AgentError::Protocol(
        "bad line 3".into(),
    )));
    assert_eq!(tracker.event(&process_end(None, false)), None);
    assert_eq!(tracker.state(), Some(SessionState::Failed));
    assert!(tracker.is_over());
}

#[test]
fn events_after_the_end_are_ignored() {
    let mut tracker = StateTracker::new();
    tracker.event(&turn_ended());
    tracker.event(&process_end(None, false));
    assert_eq!(tracker.state(), Some(SessionState::Ended));
    assert_eq!(tracker.event(&permission()), None);
    assert_eq!(tracker.event(&turn_ended()), None);
    assert_eq!(tracker.prompt_sent(), None);
    assert_eq!(tracker.permission_answered(), None);
    assert_eq!(tracker.state(), Some(SessionState::Ended));
}

#[test]
fn closing_ends_it_during_a_turn_and_keeps_a_failure() {
    let mut tracker = working();
    assert_eq!(tracker.close(), Some(SessionState::Ended));
    assert_eq!(tracker.close(), None);
    let mut tracker = working();
    tracker.event(&AgentEvent::Error(AgentError::TurnInProgress));
    assert_eq!(tracker.close(), None);
    assert_eq!(tracker.state(), Some(SessionState::Failed));
}
