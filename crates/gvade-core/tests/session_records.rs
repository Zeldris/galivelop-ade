//! Done-when 6 of T7: session records in the app state file (`gvade.recent/2`).

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use common::*;
use gvade_core::session::{SessionRecord, SessionState};
use gvade_core::state::{AppState, SCHEMA, StateFile};

fn at(seconds: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(seconds)
}

fn record(id: &str) -> SessionRecord {
    SessionRecord {
        id: id.to_owned(),
        name: format!("T7-{id} ñ"),
        agent: "claude-code".to_owned(),
        workspace_root: PathBuf::from("/work/p"),
        worktree: PathBuf::from("/work/p/.claude/worktrees/s1"),
        branch: "agent/s1".to_owned(),
        base_commit: "a".repeat(40),
        base_branch: Some("main".to_owned()),
        created: at(100),
        ended: Some(at(200)),
        state: Some(SessionState::Failed),
        agent_session_id: Some("sess-9".to_owned()),
    }
}

fn file_in(dir: &Path) -> StateFile {
    StateFile::at(dir.join("recent.json"))
}

fn json_of(file: &StateFile) -> serde_json::Value {
    serde_json::from_slice(&fs::read(file.path()).expect("the file")).expect("JSON")
}

#[test]
fn the_schema_is_two() {
    assert_eq!(SCHEMA, "gvade.recent/2");
}

#[test]
fn a_record_with_every_field_survives_the_file() {
    let scratch = scratch();
    let file = file_in(scratch.path());
    let mut state = AppState::default();
    let full = record("one");
    let sparse = SessionRecord {
        base_branch: None,
        ended: None,
        state: None,
        agent_session_id: None,
        ..record("two")
    };
    state.add_session(full.clone());
    state.add_session(sparse.clone());
    file.save(&state).expect("saved");
    let loaded = file.load().expect("loaded");
    assert!(loaded.set_aside.is_none());
    assert_eq!(loaded.state.sessions(), &[full, sparse]);
}

#[test]
fn the_file_holds_the_fields_and_the_five_states_by_name() {
    let scratch = scratch();
    let file = file_in(scratch.path());
    let mut state = AppState::default();
    state.add_session(record("one"));
    file.save(&state).unwrap();
    let json = json_of(&file);
    assert_eq!(json["schema"], "gvade.recent/2");
    let session = &json["sessions"][0];
    assert_eq!(session["id"], "one");
    assert_eq!(session["agent"], "claude-code");
    assert_eq!(session["workspace_root"], "/work/p");
    assert_eq!(session["worktree"], "/work/p/.claude/worktrees/s1");
    assert_eq!(session["branch"], "agent/s1");
    assert_eq!(session["base_branch"], "main");
    assert_eq!(session["created"], 100);
    assert_eq!(session["ended"], 200);
    assert_eq!(session["state"], "failed");
    assert_eq!(session["agent_session_id"], "sess-9");
    for (state, name) in [
        (SessionState::Working, "working"),
        (SessionState::NeedsInput, "needs_input"),
        (SessionState::Idle, "idle"),
        (SessionState::Ended, "ended"),
        (SessionState::Failed, "failed"),
    ] {
        assert_eq!(serde_json::to_value(state).unwrap(), name);
    }
}

#[test]
fn a_schema_one_file_reads_as_two_with_no_sessions_and_is_not_set_aside() {
    let scratch = scratch();
    write(
        scratch.path(),
        "recent.json",
        r#"{"schema":"gvade.recent/1","recent":[{"path":"/a","name":"a","last_opened":5,"uses_workflow":true}],"repos_folders":["/r"],"open_workspaces":["/a"],"active_workspace":"/a"}"#,
    );
    let file = file_in(scratch.path());
    let loaded = file.load().expect("a state");
    assert!(loaded.set_aside.is_none());
    assert!(loaded.state.sessions().is_empty());
    assert_eq!(loaded.state.recent().len(), 1);
    assert_eq!(loaded.state.open_workspaces().len(), 1);
    // Nothing moved aside, and the next save writes the new schema.
    assert_eq!(fs::read_dir(scratch.path()).unwrap().count(), 1);
    file.save(&loaded.state).unwrap();
    let json = json_of(&file);
    assert_eq!(json["schema"], "gvade.recent/2");
    assert_eq!(json["sessions"], serde_json::json!([]));
}

#[test]
fn an_unknown_schema_is_still_set_aside_and_names_it() {
    for schema in ["gvade.recent/3", "gvade.recent/0", "other/2"] {
        let scratch = scratch();
        write(
            scratch.path(),
            "recent.json",
            &format!(r#"{{"schema":"{schema}","recent":[]}}"#),
        );
        let loaded = file_in(scratch.path()).load().expect("loads");
        let aside = loaded.set_aside.expect("set aside");
        assert!(aside.reason.contains(schema), "{}", aside.reason);
        assert!(loaded.state.sessions().is_empty());
        assert!(aside.moved_to.exists());
    }
}

fn corrupt(sessions: &str, reason: &str) {
    let scratch = scratch();
    write(
        scratch.path(),
        "recent.json",
        &format!(
            r#"{{"schema":"gvade.recent/2","recent":[],"repos_folders":[],"open_workspaces":[],"active_workspace":null,"sessions":{sessions}}}"#
        ),
    );
    let loaded = file_in(scratch.path()).load().expect("loads");
    let aside = loaded.set_aside.expect("set aside");
    assert!(aside.reason.contains(reason), "{}", aside.reason);
    assert!(loaded.state.sessions().is_empty());
}

fn record_json() -> serde_json::Value {
    let scratch = scratch();
    let file = file_in(scratch.path());
    let mut state = AppState::default();
    state.add_session(record("one"));
    file.save(&state).unwrap();
    json_of(&file)["sessions"][0].clone()
}

#[test]
fn a_corrupt_record_sets_the_file_aside_with_the_reason() {
    corrupt(r#"[{"id":"x"}]"#, "missing field");
    corrupt("7", "invalid type");
    let mut bad_time = record_json();
    bad_time["created"] = u64::MAX.into();
    corrupt(&format!("[{bad_time}]"), "time");
}

#[test]
fn on_start_every_session_not_ended_is_recorded_as_ended() {
    let mut state = AppState::default();
    let running = SessionRecord {
        ended: None,
        state: Some(SessionState::Working),
        ..record("run")
    };
    let unknown = SessionRecord {
        ended: None,
        state: None,
        ..record("unk")
    };
    let done = record("done");
    state.add_session(running);
    state.add_session(unknown);
    state.add_session(done.clone());
    assert_eq!(state.end_unfinished_sessions(at(500)), 2);
    for id in ["run", "unk"] {
        let one = state.session(id).unwrap();
        assert_eq!(one.ended, Some(at(500)));
        assert_eq!(one.state, Some(SessionState::Ended));
    }
    // One that had ended keeps its time and last state (here a failure).
    assert_eq!(state.session("done"), Some(&done));
    assert_eq!(state.end_unfinished_sessions(at(900)), 0);
}

#[test]
fn a_session_is_updated_by_its_id() {
    let mut state = AppState::default();
    state.add_session(SessionRecord {
        ended: None,
        state: None,
        agent_session_id: None,
        ..record("a")
    });
    assert!(state.set_session_state("a", SessionState::NeedsInput));
    assert!(state.set_agent_session_id("a", "from-agent"));
    assert!(!state.set_session_state("missing", SessionState::Idle));
    let one = state.session("a").unwrap();
    assert_eq!(one.state, Some(SessionState::NeedsInput));
    assert_eq!(one.agent_session_id.as_deref(), Some("from-agent"));
    assert!(state.end_session("a", at(7)));
    let one = state.session("a").unwrap();
    assert_eq!(one.ended, Some(at(7)));
    assert_eq!(one.state, Some(SessionState::Ended));
    // Ending twice keeps the first time.
    assert!(state.end_session("a", at(9)));
    assert_eq!(state.session("a").unwrap().ended, Some(at(7)));
}

#[test]
fn adding_a_record_with_a_known_id_replaces_it() {
    let mut state = AppState::default();
    state.add_session(record("a"));
    state.add_session(SessionRecord {
        branch: "agent/other".to_owned(),
        ..record("a")
    });
    assert_eq!(state.sessions().len(), 1);
    assert_eq!(state.session("a").unwrap().branch, "agent/other");
}

#[test]
fn an_unknown_state_reads_as_none_and_the_file_is_not_set_aside() {
    let scratch = scratch();
    let mut json = record_json();
    json["state"] = "sleeping".into();
    write(
        scratch.path(),
        "recent.json",
        &format!(
            r#"{{"schema":"gvade.recent/2","recent":[],"repos_folders":[],"open_workspaces":[],"active_workspace":null,"sessions":[{json}]}}"#
        ),
    );
    let loaded = file_in(scratch.path()).load().expect("loads");
    assert!(loaded.set_aside.is_none());
    assert_eq!(loaded.state.sessions().len(), 1);
    assert_eq!(loaded.state.sessions()[0].state, None);
    assert_eq!(loaded.state.sessions()[0].id, "one");
}

#[test]
fn a_schema_one_file_with_a_stray_sessions_value_is_not_set_aside() {
    for stray in ["7", r#""text""#, r#"[{"id":"x"}]"#, "null"] {
        let scratch = scratch();
        write(
            scratch.path(),
            "recent.json",
            &format!(
                r#"{{"schema":"gvade.recent/1","recent":[],"repos_folders":[],"open_workspaces":[],"active_workspace":null,"sessions":{stray}}}"#
            ),
        );
        let loaded = file_in(scratch.path()).load().expect("loads");
        assert!(loaded.set_aside.is_none(), "{stray}");
        assert!(loaded.state.sessions().is_empty(), "{stray}");
    }
}

#[test]
fn ending_a_failed_session_keeps_the_failure() {
    let mut state = AppState::default();
    for id in ["a", "b"] {
        state.add_session(SessionRecord {
            ended: None,
            state: Some(SessionState::Failed),
            ..record(id)
        });
    }
    assert!(state.end_session("a", at(5)));
    assert_eq!(state.session("a").unwrap().ended, Some(at(5)));
    assert_eq!(
        state.session("a").unwrap().state,
        Some(SessionState::Failed)
    );
    assert_eq!(state.end_unfinished_sessions(at(6)), 1);
    assert_eq!(state.session("b").unwrap().ended, Some(at(6)));
    assert_eq!(
        state.session("b").unwrap().state,
        Some(SessionState::Failed)
    );
}
