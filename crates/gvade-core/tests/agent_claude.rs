//! The Claude Code adapter against a fake `claude`: this binary run again, replaying a script. A script is a recording
//! (see `fixtures/claude/README.md`) or hand-made lines in the same format: `in` lines are waited for and checked,
//! `out` lines are written as they are (`raw` instead of `line` writes text that need not be JSON), and `exit` ends the
//! fake with that status. `arriving` waits until the adapter's next line has begun to arrive, without reading it, and
//! `pause_ms` waits that long.

mod harness;

use std::collections::HashMap;
use std::env;
use std::fs;
use std::io::{self, BufRead};
use std::path::{Path, PathBuf};
use std::process;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use gvade_core::agent::acp::{
    ContentBlock, PermissionOptionKind, Plan, PlanEntryPriority, PlanEntryStatus,
    RequestPermissionRequest, SessionUpdate, StopReason, ToolCall, ToolCallContent, ToolCallStatus,
    ToolCallUpdate, ToolKind,
};
use gvade_core::agent::claude::ClaudeAgent;
use gvade_core::agent::permission::{PermissionPolicy, PermissionReply, auto_approve_warning};
use gvade_core::agent::process::ProcessEnd;
use gvade_core::agent::{Agent, AgentError, AgentEvent, Spend};
use gvade_core::approval::{Mapped, ToolCall as RuleCall, map_request};
use serde_json::{Value, json};
use tempfile::TempDir;

const WAIT: Duration = Duration::from_secs(20);

/// The session id the recordings hold.
const SESSION: &str = "00000000-0000-4000-8000-000000000001";

const PROMPT: &str = "go";

/// Done-when 7 of T6 and 6 of T8.
const FLAGS: [&str; 12] = [
    "--output-format",
    "stream-json",
    "--verbose",
    "--input-format",
    "stream-json",
    "--include-partial-messages",
    "--permission-prompt-tool",
    "stdio",
    "--permission-mode",
    "default",
    "--settings",
    r#"{"permissions":{"ask":["Edit","Write","MultiEdit","NotebookEdit","Bash"]}}"#,
];

/// The folder the fake `claude` expects to run in.
const FAKE_FOLDER: &str = "GVADE_FAKE_FOLDER";

fn main() {
    harness::main(
        fake_claude,
        tests![
            a_text_reply_arrives_once_and_the_session_id_is_kept,
            every_recording_carries_its_text_once,
            a_read_is_a_tool_call_without_content_and_its_result_completes_it,
            an_edit_carries_a_diff_that_its_result_keeps,
            a_write_of_a_new_file_has_no_old_text_and_a_denial_fails_it,
            a_bash_call_is_an_execution,
            a_todo_write_is_a_plan_and_nothing_else,
            a_recorded_write_over_a_file_carries_the_text_it_replaces,
            a_recorded_notebook_edit_is_an_edit_without_a_diff,
            recorded_searches_and_fetches_have_their_kind_and_title,
            a_recorded_tool_outside_the_table_is_other_and_its_subagent_is_dropped,
            a_recorded_interrupt_answers_the_waiting_permission_cancelled,
            a_recorded_permission_the_policy_cancels_ends_the_turn_cancelled,
            a_recorded_turn_over_its_limit_ends_as_max_turn_requests,
            every_other_tool_has_its_kind_and_title,
            a_multi_edit_has_a_diff_per_edit,
            a_write_over_a_file_carries_its_text_on_disk,
            a_write_over_a_file_larger_than_1_mib_has_no_diff,
            thinking_deltas_are_thought_chunks,
            a_result_in_blocks_keeps_its_texts,
            the_messages_of_subagents_are_dropped,
            unknown_lines_and_those_not_handled_yet_are_skipped,
            an_older_version_is_refused_naming_both,
            a_newer_version_is_accepted_comparing_numbers,
            an_init_without_a_version_is_refused,
            a_malformed_line_ends_the_session_naming_its_number,
            a_prompt_after_the_process_ended_says_how_it_ended,
            a_recorded_permission_allowed_answers_with_the_input,
            a_recorded_permission_rejected_is_denied,
            the_task_list_tools_are_allowed_without_asking,
            an_edit_request_carries_its_path_for_the_rules,
            a_mode_that_approves_by_itself_carries_a_warning,
            a_mode_reported_again_or_one_that_asks_has_no_warning,
            manual_is_the_default_mode_under_another_name,
            the_launch_settings_ask_for_every_edit_and_command,
            an_option_that_was_not_offered_denies,
            a_policy_that_answers_cancelled_interrupts,
            a_turn_the_policy_cancels_on_the_reading_thread_ends_cancelled,
            a_turn_the_policy_cancels_from_another_thread_ends_cancelled,
            the_turn_is_marked_cancelled_before_the_answer_reaches_claude,
            cancelling_a_request_of_an_earlier_turn_leaves_the_new_one_alone,
            a_withdrawn_request_does_not_cancel_the_turn,
            a_rejected_permission_does_not_cancel_the_turn,
            a_dropped_reply_does_not_cancel_the_turn,
            a_request_that_is_incomplete_is_denied_without_asking,
            a_permission_before_init_is_denied_without_asking,
            a_request_without_an_id_ends_the_session,
            each_waiting_request_gets_its_own_answer,
            a_repeated_request_id_leaves_only_the_new_request,
            a_request_withdrawn_before_the_answer_is_never_answered,
            a_withdrawal_after_the_answer_changes_nothing,
            closing_while_a_permission_waits_never_answers_it,
            dying_while_a_permission_waits_releases_it,
            a_recorded_interrupt_cancels_the_turn,
            a_recorded_interrupted_result_without_a_cancel_is_an_error,
            cancelling_answers_every_permission_cancelled,
            cancelling_with_no_turn_open_sends_nothing,
            a_recorded_result_ends_the_turn_with_its_spend,
            each_result_subtype_ends_the_turn_its_way,
            a_failed_result_is_an_error_with_its_text,
            a_turn_without_a_cost_repeats_the_last_one,
            a_result_with_no_turn_open_is_skipped,
            a_prompt_during_a_turn_is_refused,
            a_claude_that_dies_mid_turn_is_an_error_with_its_status,
            nothing_can_be_asked_before_the_session_starts,
            a_folder_that_is_relative_or_missing_is_refused,
            a_claude_that_does_not_exist_is_reported_as_not_found,
            a_claude_that_does_not_read_leaves_the_prompt_waiting,
        ],
    );
}

// The fake `claude`.

fn fake_claude(script: &str) {
    let args: Vec<String> = env::args().skip(1).collect();
    // The adapter asks for the version first, as `claude` prints it.
    if args == ["--version"] {
        println!(
            "{} (Claude Code)",
            gvade_core::agent::claude::MINIMUM_VERSION
        );
        return;
    }
    assert_eq!(args, FLAGS, "the launch flags");
    let expected = PathBuf::from(env::var_os(FAKE_FOLDER).expect("the expected folder"));
    assert_eq!(
        env::current_dir()
            .expect("the working folder")
            .canonicalize()
            .expect("the working folder"),
        expected.canonicalize().expect("the session folder")
    );
    assert!(
        env::var_os("PATH").is_some(),
        "the environment is inherited"
    );
    let mut input = io::stdin().lock();
    let read = |input: &mut io::StdinLock| -> Option<Value> {
        let line = input.lines().next()?.expect("a line");
        Some(serde_json::from_str(&line).expect("JSON from the adapter"))
    };
    // The ids of the interrupts: the script's, and the adapter's.
    let mut interrupts = HashMap::new();
    for record in records(Path::new(script)) {
        if let Some(code) = record["exit"].as_i64() {
            process::exit(code as i32);
        }
        if let Some(millis) = record["pause_ms"].as_u64() {
            thread::sleep(Duration::from_millis(millis));
            continue;
        }
        let line = &record["line"];
        match record["dir"].as_str().expect("a direction") {
            "arriving" => {
                let begun = input.fill_buf().expect("the input");
                assert!(!begun.is_empty(), "the adapter closed its end");
            }
            "in" => {
                let sent = read(&mut input).expect("a line from the adapter");
                expect(line, &sent, &mut interrupts);
            }
            _ => match record["raw"].as_str() {
                Some(raw) => println!("{raw}"),
                None => println!("{}", answering(line, &interrupts)),
            },
        }
    }
    if let Some(extra) = read(&mut input) {
        panic!("a line nothing expects: {extra}");
    }
}

/// Checks a line of the adapter against the script's. Two things are the adapter's own: the id of an interrupt, which
/// is kept for its answer, and the wording of a denial.
fn expect(script: &Value, sent: &Value, interrupts: &mut HashMap<String, Value>) {
    let mut expected = script.clone();
    if script["type"] == "control_request" {
        let id = &sent["request_id"];
        assert!(id.as_str().is_some_and(|id| !id.is_empty()), "{sent}");
        let recorded = script["request_id"].as_str().expect("a request id");
        interrupts.insert(recorded.to_owned(), id.clone());
        expected["request_id"] = id.clone();
    } else if script["response"]["response"]["behavior"] == "deny" {
        let message = &sent["response"]["response"]["message"];
        assert!(
            message.as_str().is_some_and(|text| !text.is_empty()),
            "{sent}"
        );
        expected["response"]["response"]["message"] = message.clone();
    }
    assert_eq!(*sent, expected);
}

/// An `out` line of the script, its answer to an interrupt given the id the adapter used.
fn answering(line: &Value, interrupts: &HashMap<String, Value>) -> Value {
    let mut line = line.clone();
    if line["type"] == "control_response"
        && let Some(id) = line["response"]["request_id"]
            .as_str()
            .and_then(|id| interrupts.get(id))
    {
        line["response"]["request_id"] = id.clone();
    }
    line
}

// Scripts.

fn recording(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/claude")
        .join(format!("{name}.jsonl"))
}

fn records(script: &Path) -> Vec<Value> {
    fs::read_to_string(script)
        .expect("the script")
        .lines()
        .map(|line| serde_json::from_str(line).expect("a record"))
        .collect()
}

fn recorded_prompt(script: &Path) -> String {
    records(script)[0]["line"]["message"]["content"]
        .as_str()
        .expect("the recorded prompt")
        .to_owned()
}

fn user(text: &str) -> Value {
    json!({"dir": "in", "line": {
        "type": "user",
        "message": {"role": "user", "content": text},
        "parent_tool_use_id": null
    }})
}

fn out(line: Value) -> Value {
    json!({"dir": "out", "line": line})
}

fn init(version: &str) -> Value {
    out(json!({
        "type": "system", "subtype": "init",
        "session_id": SESSION, "claude_code_version": version
    }))
}

fn tool_use(id: &str, name: &str, input: Value) -> Value {
    out(
        json!({"type": "assistant", "parent_tool_use_id": null, "message": {"content": [
            {"type": "tool_use", "id": id, "name": name, "input": input}
        ]}}),
    )
}

fn delta(delta: Value) -> Value {
    out(
        json!({"type": "stream_event", "parent_tool_use_id": null, "event": {
            "type": "content_block_delta", "index": 0, "delta": delta
        }}),
    )
}

fn text_delta(text: &str) -> Value {
    delta(json!({"type": "text_delta", "text": text}))
}

/// A prompt, an `init` of the oldest version accepted, then `lines`.
fn session_of(lines: Vec<Value>) -> Vec<Value> {
    let mut script = vec![user(PROMPT), init("2.1.337")];
    script.extend(lines);
    script
}

// The caller's side.

fn never() -> Arc<dyn PermissionPolicy> {
    Arc::new(|_: &RequestPermissionRequest, _: PermissionReply| {})
}

/// Selects the option of `kind`.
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

fn reject() -> Arc<dyn PermissionPolicy> {
    choose(PermissionOptionKind::RejectOnce)
}

/// What a recording was answered.
fn policy_of(name: &str) -> Arc<dyn PermissionPolicy> {
    if ["write_denied", "web_fetch", "web_search"].contains(&name) {
        reject()
    } else {
        allow()
    }
}

/// A policy that keeps its replies for later, and tells when it was asked.
fn keeping() -> (Arc<dyn PermissionPolicy>, Receiver<PermissionReply>) {
    let (asked, replies) = mpsc::channel();
    let asked = Mutex::new(asked);
    let policy = move |_: &RequestPermissionRequest, reply: PermissionReply| {
        let _ = asked.lock().expect("the sender").send(reply);
    };
    (Arc::new(policy), replies)
}

fn agent(script: &Path, folder: &Path) -> ClaudeAgent {
    let mode = script.to_str().expect("a UTF-8 path").to_owned();
    let folder = folder.to_owned();
    ClaudeAgent::with_command(move || {
        let mut command = harness::fake_child(&mode);
        command.env(FAKE_FOLDER, &folder);
        command
    })
}

struct Session {
    agent: ClaudeAgent,
    events: Receiver<AgentEvent>,
    folder: TempDir,
}

impl Session {
    fn replay(script: &Path) -> Self {
        Self::replay_with(script, never())
    }

    fn replay_with(script: &Path, policy: Arc<dyn PermissionPolicy>) -> Self {
        Self::start(script, tempfile::tempdir().expect("a folder"), policy)
    }

    fn replay_in(script: &Path, folder: TempDir) -> Self {
        Self::start(script, folder, never())
    }

    fn start(script: &Path, folder: TempDir, policy: Arc<dyn PermissionPolicy>) -> Self {
        let mut agent = agent(script, folder.path());
        let events = agent
            .start_session(folder.path(), policy)
            .expect("a session");
        Self {
            agent,
            events,
            folder,
        }
    }

    fn hand_made(script: Vec<Value>) -> Self {
        Self::hand_made_in(script, tempfile::tempdir().expect("a folder"))
    }

    fn hand_made_in(script: Vec<Value>, folder: TempDir) -> Self {
        let path = write_script(&script, &folder);
        Self::replay_in(&path, folder)
    }

    fn hand_made_with(script: Vec<Value>, policy: Arc<dyn PermissionPolicy>) -> Self {
        let folder = tempfile::tempdir().expect("a folder");
        let path = write_script(&script, &folder);
        Self::start(&path, folder, policy)
    }

    fn permission(&self) -> RequestPermissionRequest {
        match self.outcome() {
            AgentEvent::Permission(request) => *request,
            other => panic!("not a permission request: {other:?}"),
        }
    }

    /// The next event, which must be a chunk of the message.
    fn chunk(&self) -> String {
        match self.next() {
            AgentEvent::Update(update) => message(&[*update]),
            other => panic!("not an update: {other:?}"),
        }
    }

    /// Sends `prompt`, waits for the end of the turn, closes, and returns the updates.
    fn turn(&mut self, prompt: &str) -> Vec<SessionUpdate> {
        self.agent.prompt(prompt).expect("the prompt");
        let mut updates = Vec::new();
        loop {
            match self.next() {
                AgentEvent::Update(update) => updates.push(*update),
                AgentEvent::Permission(_) => {}
                AgentEvent::TurnEnded { .. } => break,
                other => panic!("not a part of a turn: {other:?}"),
            }
        }
        self.finish();
        updates
    }

    /// The events up to the end of the process, which comes last.
    fn rest(&self) -> (Vec<AgentEvent>, ProcessEnd) {
        let mut events = Vec::new();
        loop {
            match self.events.recv_timeout(WAIT).expect("an event") {
                AgentEvent::Ended(end) => {
                    assert_eq!(
                        self.events.recv_timeout(WAIT).err(),
                        Some(RecvTimeoutError::Disconnected)
                    );
                    return (events, end);
                }
                event => events.push(event),
            }
        }
    }

    /// Sends `prompt`, closes, and returns the updates of the whole script, which the fake must have gone through.
    fn updates(&mut self, prompt: &str) -> Vec<SessionUpdate> {
        self.agent.prompt(prompt).expect("the prompt");
        self.agent.close().expect("closed");
        let (events, end) = self.rest();
        assert!(end.status.is_some_and(|status| status.success()), "{end}");
        events
            .into_iter()
            .filter_map(|event| match event {
                AgentEvent::Update(update) => Some(*update),
                AgentEvent::TurnEnded { .. } => None,
                other => panic!("not an update: {other:?}"),
            })
            .collect()
    }

    fn next(&self) -> AgentEvent {
        self.events.recv_timeout(WAIT).expect("an event")
    }

    /// The next event that is not an update.
    fn outcome(&self) -> AgentEvent {
        loop {
            match self.next() {
                AgentEvent::Update(_) => {}
                event => return event,
            }
        }
    }

    fn turn_end(&self) -> (StopReason, Spend) {
        match self.outcome() {
            AgentEvent::TurnEnded { stop_reason, spend } => (stop_reason, spend),
            other => panic!("not the end of a turn: {other:?}"),
        }
    }

    fn failure(&self) -> AgentError {
        match self.outcome() {
            AgentEvent::Error(error) => error,
            other => panic!("not an error: {other:?}"),
        }
    }

    /// Closes a session whose turn is over: the fake must have gone through its script, and nothing else follows.
    fn finish(&mut self) {
        self.agent.close().expect("closed");
        let (events, end) = self.rest();
        assert!(events.is_empty(), "{events:?}");
        assert!(end.status.is_some_and(|status| status.success()), "{end}");
    }

    /// Sends the prompt of a script that makes the adapter end the session: the other events and the error.
    fn refused(mut self) -> (Vec<AgentEvent>, String) {
        self.agent.prompt(PROMPT).expect("the prompt");
        let (mut events, _) = self.rest();
        let at = events
            .iter()
            .position(|event| matches!(event, AgentEvent::Error(_)))
            .expect("an error");
        let AgentEvent::Error(AgentError::Protocol(message)) = events.remove(at) else {
            panic!("a protocol error");
        };
        (events, message)
    }
}

fn write_script(script: &[Value], folder: &TempDir) -> PathBuf {
    let path = folder.path().join("script.jsonl");
    let lines: String = script.iter().map(|record| format!("{record}\n")).collect();
    fs::write(&path, lines).expect("the script");
    path
}

fn replay(name: &str) -> Vec<SessionUpdate> {
    replay_with_folder(name).0
}

/// A recording replayed, with the session's folder.
fn replay_with_folder(name: &str) -> (Vec<SessionUpdate>, TempDir) {
    let script = recording(name);
    let mut session = Session::replay_with(&script, policy_of(name));
    let updates = session.turn(&recorded_prompt(&script));
    (updates, session.folder)
}

/// A recorded path as the adapter gives it: joined to the session's folder, so that it is absolute on every system.
fn as_given(folder: &TempDir, path: &str) -> PathBuf {
    folder.path().join(path)
}

fn run(lines: Vec<Value>) -> Vec<SessionUpdate> {
    Session::hand_made(session_of(lines)).updates(PROMPT)
}

fn text_of(content: &ContentBlock) -> &str {
    match content {
        ContentBlock::Text(text) => &text.text,
        other => panic!("not text: {other:?}"),
    }
}

fn message(updates: &[SessionUpdate]) -> String {
    updates
        .iter()
        .filter_map(|update| match update {
            SessionUpdate::AgentMessageChunk(chunk) => Some(text_of(&chunk.content)),
            _ => None,
        })
        .collect()
}

fn calls(updates: &[SessionUpdate]) -> Vec<&ToolCall> {
    updates
        .iter()
        .filter_map(|update| match update {
            SessionUpdate::ToolCall(call) => Some(call),
            _ => None,
        })
        .collect()
}

fn results(updates: &[SessionUpdate]) -> Vec<&ToolCallUpdate> {
    updates
        .iter()
        .filter_map(|update| match update {
            SessionUpdate::ToolCallUpdate(update) => Some(update),
            _ => None,
        })
        .collect()
}

#[track_caller]
fn assert_call(call: &ToolCall, id: &str, kind: ToolKind, title: &str) {
    assert_eq!(&*call.tool_call_id.0, id);
    assert_eq!(call.kind, kind, "{id}");
    assert_eq!(call.title, title);
    assert_eq!(call.status, ToolCallStatus::Pending);
}

/// The diffs of some content: path, old text, new text.
fn diffs(content: &[ToolCallContent]) -> Vec<(PathBuf, Option<&str>, &str)> {
    content
        .iter()
        .filter_map(|content| match content {
            ToolCallContent::Diff(diff) => Some((
                diff.path.clone(),
                diff.old_text.as_deref(),
                diff.new_text.as_str(),
            )),
            _ => None,
        })
        .collect()
}

fn texts(content: &[ToolCallContent]) -> Vec<&str> {
    content
        .iter()
        .filter_map(|content| match content {
            ToolCallContent::Content(content) => Some(text_of(&content.content)),
            _ => None,
        })
        .collect()
}

/// The content of the result of call `id`, which ended as `status`.
#[track_caller]
fn content_of<'a>(
    result: &'a ToolCallUpdate,
    id: &str,
    status: ToolCallStatus,
) -> &'a [ToolCallContent] {
    assert_eq!(&*result.tool_call_id.0, id);
    assert_eq!(result.fields.status, Some(status), "{id}");
    result.fields.content.as_deref().expect("content")
}

// Recordings.

fn a_text_reply_arrives_once_and_the_session_id_is_kept() {
    let script = recording("text");
    let mut session = Session::replay(&script);
    // `claude` sends `init` only after the first prompt.
    assert_eq!(session.agent.session_id(), None);
    let updates = session.updates(&recorded_prompt(&script));
    assert_eq!(updates.len(), 1, "{updates:?}");
    assert_eq!(message(&updates), "Hello from the recording.");
    let id = session.agent.session_id().expect("the id of `init`");
    assert_eq!(&*id.0, SESSION);
}

fn every_recording_carries_its_text_once() {
    for name in [
        "read",
        "edit_allowed",
        "write_denied",
        "bash",
        "todo",
        "write_over",
        "notebook_edit",
        "grep",
        "glob",
        "web_fetch",
        "web_search",
    ] {
        let said: String = records(&recording(name))
            .iter()
            .filter(|record| record["line"]["type"] == "assistant")
            .filter_map(|record| record["line"]["message"]["content"].as_array())
            .flatten()
            .filter_map(|block| block["text"].as_str())
            .map(str::to_owned)
            .collect();
        assert!(!said.is_empty(), "{name}");
        assert_eq!(message(&replay(name)), said, "{name}");
    }
}

fn a_read_is_a_tool_call_without_content_and_its_result_completes_it() {
    let updates = replay("read");
    let calls = calls(&updates);
    assert_eq!(calls.len(), 1);
    let title = "Read /work/repo/notes.txt";
    assert_call(calls[0], "toolu_00000001", ToolKind::Read, title);
    assert!(calls[0].content.is_empty());
    assert_eq!(
        calls[0].raw_input,
        Some(json!({"file_path": "/work/repo/notes.txt"}))
    );
    let results = results(&updates);
    assert_eq!(results.len(), 1);
    let content = content_of(results[0], "toolu_00000001", ToolCallStatus::Completed);
    assert!(texts(content)[0].contains("alpha"));
}

fn an_edit_carries_a_diff_that_its_result_keeps() {
    let (updates, folder) = replay_with_folder("edit_allowed");
    let calls = calls(&updates);
    assert_eq!(calls.len(), 2);
    let title = "Edit /work/repo/notes.txt";
    assert_call(calls[1], "toolu_00000002", ToolKind::Edit, title);
    let path = as_given(&folder, "/work/repo/notes.txt");
    let diff = vec![(path, Some("beta"), "BETA")];
    assert_eq!(diffs(&calls[1].content), diff);
    let results = results(&updates);
    let content = content_of(results[1], "toolu_00000002", ToolCallStatus::Completed);
    // An update replaces the content of its call, so the diff goes again.
    assert_eq!(diffs(content), diff);
    assert!(texts(content)[0].contains("updated successfully"));
}

fn a_write_of_a_new_file_has_no_old_text_and_a_denial_fails_it() {
    let (updates, folder) = replay_with_folder("write_denied");
    let calls = calls(&updates);
    assert_eq!(calls.len(), 1);
    let title = "Write /work/repo/new.txt";
    assert_call(calls[0], "toolu_00000001", ToolKind::Edit, title);
    let path = as_given(&folder, "/work/repo/new.txt");
    assert_eq!(diffs(&calls[0].content), vec![(path, None, "hi")]);
    let results = results(&updates);
    let content = content_of(results[0], "toolu_00000001", ToolCallStatus::Failed);
    assert_eq!(texts(content), ["Denied by the recording script."]);
}

fn a_bash_call_is_an_execution() {
    let updates = replay("bash");
    let calls = calls(&updates);
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].kind, ToolKind::Execute);
    let command = calls[0].raw_input.as_ref().expect("raw input")["command"]
        .as_str()
        .expect("a command");
    assert_eq!(calls[0].title, format!("Bash {command}"));
    assert!(calls[0].content.is_empty());
    let results = results(&updates);
    content_of(
        results[0],
        &calls[0].tool_call_id.0,
        ToolCallStatus::Completed,
    );
}

fn a_todo_write_is_a_plan_and_nothing_else() {
    let updates = replay("todo");
    assert!(calls(&updates).is_empty(), "{updates:?}");
    assert!(results(&updates).is_empty(), "{updates:?}");
    let plans: Vec<&Plan> = updates
        .iter()
        .filter_map(|update| match update {
            SessionUpdate::Plan(plan) => Some(plan),
            _ => None,
        })
        .collect();
    assert_eq!(plans.len(), 1);
    let entries: Vec<_> = plans[0]
        .entries
        .iter()
        .map(|entry| {
            (
                entry.content.as_str(),
                entry.status.clone(),
                entry.priority.clone(),
            )
        })
        .collect();
    let medium = PlanEntryPriority::Medium;
    assert_eq!(
        entries,
        [
            ("first step", PlanEntryStatus::InProgress, medium.clone()),
            ("second step", PlanEntryStatus::Pending, medium),
        ]
    );
}

/// Rewrites the recorded folder in every string of `value`.
fn moved_to(value: &mut Value, folder: &str) {
    match value {
        Value::String(text) => *text = text.replace("/work/repo", folder),
        Value::Array(items) => items.iter_mut().for_each(|item| moved_to(item, folder)),
        Value::Object(fields) => fields.values_mut().for_each(|item| moved_to(item, folder)),
        _ => {}
    }
}

fn a_recorded_write_over_a_file_carries_the_text_it_replaces() {
    // The old text of a `Write` is read from disk, so the recording is moved to a folder that holds the file.
    let folder = tempfile::tempdir().expect("a folder");
    let root = folder.path().to_str().expect("a UTF-8 path").to_owned();
    let mut script = records(&recording("write_over"));
    let replaced = script
        .iter()
        .find_map(|record| record["line"]["tool_use_result"]["originalFile"].as_str())
        .expect("the text claude replaced")
        .to_owned();
    for record in &mut script {
        moved_to(record, &root);
    }
    let path = as_given(&folder, "notes.txt");
    fs::write(&path, &replaced).expect("the file");
    let script = write_script(&script, &folder);
    let prompt = recorded_prompt(&script);
    let mut session = Session::start(&script, folder, allow());
    let updates = session.turn(&prompt);
    let calls = calls(&updates);
    assert_eq!(calls.len(), 2);
    assert_eq!(&*calls[1].tool_call_id.0, "toolu_00000002");
    assert_eq!(calls[1].kind, ToolKind::Edit);
    let diff = vec![(path, Some(replaced.as_str()), "delta\n")];
    assert_eq!(diffs(&calls[1].content), diff);
    let results = results(&updates);
    let content = content_of(results[1], "toolu_00000002", ToolCallStatus::Completed);
    assert_eq!(diffs(content), diff);
    // The recording holds thinking deltas with no text.
    let thought = |update: &SessionUpdate| matches!(update, SessionUpdate::AgentThoughtChunk(_));
    assert!(!updates.iter().any(thought), "{updates:?}");
}

fn a_recorded_notebook_edit_is_an_edit_without_a_diff() {
    let updates = replay("notebook_edit");
    let calls = calls(&updates);
    assert_eq!(calls.len(), 2);
    let title = "NotebookEdit /work/repo/book.ipynb";
    assert_call(calls[1], "toolu_00000002", ToolKind::Edit, title);
    assert!(calls[1].content.is_empty());
    let results = results(&updates);
    let content = content_of(results[1], "toolu_00000002", ToolCallStatus::Completed);
    assert_eq!(texts(content), ["Updated cell first with print(2)"]);
}

fn recorded_searches_and_fetches_have_their_kind_and_title() {
    use ToolCallStatus::{Completed, Failed};
    let denied = "Denied by the recording script.";
    for (name, kind, title, status, said) in [
        (
            "grep",
            ToolKind::Search,
            "Grep beta",
            Completed,
            "notes.txt",
        ),
        (
            "glob",
            ToolKind::Search,
            "Glob *.txt",
            Completed,
            "notes.txt",
        ),
        (
            "web_fetch",
            ToolKind::Fetch,
            "WebFetch https://example.com",
            Failed,
            denied,
        ),
        (
            "web_search",
            ToolKind::Fetch,
            "WebSearch rust language",
            Failed,
            denied,
        ),
    ] {
        let updates = replay(name);
        let calls = calls(&updates);
        assert_eq!(calls.len(), 1, "{name}");
        assert_call(calls[0], "toolu_00000001", kind, title);
        assert!(calls[0].content.is_empty(), "{name}");
        let results = results(&updates);
        assert_eq!(results.len(), 1, "{name}");
        let content = content_of(results[0], "toolu_00000001", status);
        assert!(texts(content)[0].contains(said), "{name}");
    }
}

fn a_recorded_tool_outside_the_table_is_other_and_its_subagent_is_dropped() {
    let updates = replay("subagent");
    // The subagent's own `Read` is `toolu_00000002`: neither its call nor its result arrives.
    let calls = calls(&updates);
    assert_eq!(calls.len(), 1, "{calls:?}");
    assert_call(calls[0], "toolu_00000001", ToolKind::Other, "Agent");
    let results = results(&updates);
    assert_eq!(results.len(), 1, "{results:?}");
    content_of(results[0], "toolu_00000001", ToolCallStatus::Completed);
    assert_eq!(
        message(&updates),
        "The subagent reports that the first line of notes.txt is `alpha`.\n\ndone"
    );
}

fn a_recorded_interrupt_answers_the_waiting_permission_cancelled() {
    let script = recording("interrupt_permission");
    let (policy, replies) = keeping();
    let mut session = Session::replay_with(&script, policy);
    session
        .agent
        .prompt(&recorded_prompt(&script))
        .expect("the prompt");
    session.permission();
    let reply = replies.recv_timeout(WAIT).expect("the reply");
    // The fake checks that the interrupt and then the `cancelled` answer are sent.
    session.agent.cancel().expect("cancelled");
    assert!(!reply.select("allow"), "cancelled");
    let (stop_reason, spend) = session.turn_end();
    assert_eq!(stop_reason, StopReason::Cancelled);
    assert_eq!(spend.cost.map(|cost| cost.amount), Some(0.001_123_01));
    session.finish();
}

fn a_recorded_permission_the_policy_cancels_ends_the_turn_cancelled() {
    let script = recording("policy_cancelled");
    let policy = |_: &RequestPermissionRequest, reply: PermissionReply| {
        assert!(reply.cancel());
    };
    let mut session = Session::replay_with(&script, Arc::new(policy));
    session
        .agent
        .prompt(&recorded_prompt(&script))
        .expect("the prompt");
    session.permission();
    // The fake checks that the `cancelled` answer is sent, and no interrupt.
    let (stop_reason, spend) = session.turn_end();
    assert_eq!(stop_reason, StopReason::Cancelled);
    assert_eq!(spend.cost.map(|cost| cost.amount), Some(0.004_730_7));
    session.finish();
}

fn a_recorded_turn_over_its_limit_ends_as_max_turn_requests() {
    let script = recording("max_turns");
    let mut session = Session::replay(&script);
    session
        .agent
        .prompt(&recorded_prompt(&script))
        .expect("the prompt");
    let (stop_reason, spend) = session.turn_end();
    assert_eq!(stop_reason, StopReason::MaxTurnRequests);
    assert_eq!(spend.cost.map(|cost| cost.amount), Some(0.000_742_45));
    session.finish();
}

// Hand-made lines.

fn every_other_tool_has_its_kind_and_title() {
    let table = [
        (
            "NotebookEdit",
            json!({"notebook_path": "/n.ipynb", "new_source": "x"}),
            ToolKind::Edit,
            "NotebookEdit /n.ipynb",
        ),
        (
            "Grep",
            json!({"pattern": "fn main", "path": "src"}),
            ToolKind::Search,
            "Grep fn main",
        ),
        (
            "Glob",
            json!({"pattern": "**/*.rs"}),
            ToolKind::Search,
            "Glob **/*.rs",
        ),
        (
            "WebFetch",
            json!({"url": "https://example.com", "prompt": "p"}),
            ToolKind::Fetch,
            "WebFetch https://example.com",
        ),
        (
            "WebSearch",
            json!({"query": "rust"}),
            ToolKind::Fetch,
            "WebSearch rust",
        ),
        (
            "Bash",
            json!({"command": "echo a\necho b"}),
            ToolKind::Execute,
            "Bash echo a …",
        ),
        (
            "SomethingNew",
            json!({"file_path": "/a"}),
            ToolKind::Other,
            "SomethingNew",
        ),
    ];
    let updates = run(table
        .iter()
        .map(|(name, input, ..)| tool_use(name, name, input.clone()))
        .collect());
    let calls = calls(&updates);
    assert_eq!(calls.len(), table.len());
    for (call, (name, input, kind, title)) in calls.into_iter().zip(&table) {
        assert_call(call, name, *kind, title);
        assert!(call.content.is_empty(), "{name}");
        assert_eq!(call.raw_input.as_ref(), Some(input), "{name}");
    }
}

fn a_multi_edit_has_a_diff_per_edit() {
    let folder = tempfile::tempdir().expect("a folder");
    let path = folder.path().join("a.txt");
    let script = session_of(vec![tool_use(
        "t1",
        "MultiEdit",
        json!({"file_path": path, "edits": [
            {"old_string": "a", "new_string": "b"},
            {"old_string": "c", "new_string": "d"}
        ]}),
    )]);
    let updates = Session::hand_made_in(script, folder).updates(PROMPT);
    let calls = calls(&updates);
    assert_eq!(calls[0].kind, ToolKind::Edit);
    assert_eq!(
        diffs(&calls[0].content),
        vec![(path.clone(), Some("a"), "b"), (path, Some("c"), "d")]
    );
}

fn a_write_over_a_file_carries_its_text_on_disk() {
    let folder = tempfile::tempdir().expect("a folder");
    let path = folder.path().join("a.txt");
    fs::write(&path, "before\n").expect("the file");
    let binary = folder.path().join("b.bin");
    fs::write(&binary, [0xff, 0xfe]).expect("the file");
    let script = session_of(vec![
        tool_use(
            "t1",
            "Write",
            json!({"file_path": path, "content": "after\n"}),
        ),
        // A relative path is taken from the session's folder.
        tool_use(
            "t2",
            "Write",
            json!({"file_path": "a.txt", "content": "again"}),
        ),
        // A file that is there but is not text has no diff: one without an old text would call it new.
        tool_use("t3", "Write", json!({"file_path": binary, "content": "x"})),
    ]);
    let mut session = Session::hand_made_in(script, folder);
    let updates = session.updates(PROMPT);
    let calls = calls(&updates);
    let diff = |new| vec![(path.clone(), Some("before\n"), new)];
    assert_eq!(diffs(&calls[0].content), diff("after\n"));
    assert_eq!(diffs(&calls[1].content), diff("again"));
    assert!(calls[2].content.is_empty());
}

fn a_write_over_a_file_larger_than_1_mib_has_no_diff() {
    let folder = tempfile::tempdir().expect("a folder");
    let full = "x".repeat(1 << 20);
    fs::write(folder.path().join("full.txt"), &full).expect("the file");
    fs::write(folder.path().join("over.txt"), format!("{full}x")).expect("the file");
    let write = |id, file| tool_use(id, "Write", json!({"file_path": file, "content": "new"}));
    let script = session_of(vec![write("t1", "full.txt"), write("t2", "over.txt")]);
    let mut session = Session::hand_made_in(script, folder);
    let updates = session.updates(PROMPT);
    let calls = calls(&updates);
    let old: Vec<_> = diffs(&calls[0].content)
        .into_iter()
        .map(|(_, old, _)| old.map(str::len))
        .collect();
    assert_eq!(old, [Some(1 << 20)]);
    assert!(calls[1].content.is_empty(), "a diff of the larger file");
}

fn thinking_deltas_are_thought_chunks() {
    let updates = run(vec![
        // Empty deltas say nothing.
        delta(json!({"type": "thinking_delta", "thinking": ""})),
        text_delta(""),
        delta(json!({"type": "thinking_delta", "thinking": "hmm"})),
        delta(json!({"type": "signature_delta", "signature": "s"})),
        out(
            json!({"type": "assistant", "parent_tool_use_id": null, "message": {"content": [
                {"type": "thinking", "thinking": "hmm", "signature": "s"}
            ]}}),
        ),
    ]);
    assert_eq!(updates.len(), 1, "{updates:?}");
    let SessionUpdate::AgentThoughtChunk(chunk) = &updates[0] else {
        panic!("not a thought: {updates:?}");
    };
    assert_eq!(text_of(&chunk.content), "hmm");
}

fn a_result_in_blocks_keeps_its_texts() {
    let updates = run(vec![
        tool_use("t1", "Task", json!({})),
        out(
            json!({"type": "user", "parent_tool_use_id": null, "message": {"content": [
                {"type": "tool_result", "tool_use_id": "t1", "content": [
                    {"type": "text", "text": "one"},
                    {"type": "image", "source": {}},
                    {"type": "text", "text": "two"}
                ]},
                // A result of a call never announced says nothing.
                {"type": "tool_result", "tool_use_id": "unknown", "content": "x"}
            ]}}),
        ),
    ]);
    let results = results(&updates);
    assert_eq!(results.len(), 1);
    let content = content_of(results[0], "t1", ToolCallStatus::Completed);
    assert_eq!(texts(content), ["one", "two"]);
}

fn the_messages_of_subagents_are_dropped() {
    let of_subagent = |mut record: Value| {
        record["line"]["parent_tool_use_id"] = json!("t1");
        record
    };
    let updates = run(vec![
        tool_use("t1", "Task", json!({})),
        of_subagent(text_delta("inner")),
        of_subagent(tool_use("t2", "Read", json!({"file_path": "/a"}))),
        of_subagent(out(json!({"type": "user", "message": {"content": [
            {"type": "tool_result", "tool_use_id": "t1", "content": "inner"}
        ]}}))),
        text_delta("outer"),
    ]);
    assert_eq!(calls(&updates).len(), 1);
    assert!(results(&updates).is_empty(), "{updates:?}");
    assert_eq!(message(&updates), "outer");
}

fn unknown_lines_and_those_not_handled_yet_are_skipped() {
    let updates = run(vec![
        out(json!({"type": "from_a_newer_claude", "payload": 1})),
        out(json!({"type": "system", "subtype": "from_a_newer_claude"})),
        out(json!({"type": "stream_event", "event": {"type": "from_a_newer_claude"}})),
        delta(json!({"type": "from_a_newer_claude", "text": "no"})),
        out(
            json!({"type": "control_request", "request_id": "r", "request": {"subtype": "mcp_message"}}),
        ),
        out(json!({"type": "control_cancel_request", "request_id": "r"})),
        out(json!({"type": "control_response", "response": {"subtype": "success"}})),
        out(json!({"type": "result", "subtype": "from_a_newer_claude"})),
        text_delta("still here"),
    ]);
    assert_eq!(updates.len(), 1, "{updates:?}");
    assert_eq!(message(&updates), "still here");
}

fn refused_version(version: &str) {
    let script = vec![user(PROMPT), init(version), text_delta("never")];
    let (events, error) = Session::hand_made(script).refused();
    assert!(events.is_empty(), "{events:?}");
    let old = format!("`claude` {version} is too old");
    assert!(error.contains(&old), "{error}");
    assert!(error.contains("2.1.337 or newer"), "{error}");
}

fn an_older_version_is_refused_naming_both() {
    refused_version("2.1.336");
    // As text it would come after 2.1.337.
    refused_version("2.1.99");
    refused_version("1.9.999");
}

fn a_newer_version_is_accepted_comparing_numbers() {
    for version in ["2.1.337", "2.1.1000", "2.10.0", "3.0.0"] {
        let script = vec![user(PROMPT), init(version), text_delta("yes")];
        let updates = Session::hand_made(script).updates(PROMPT);
        assert_eq!(message(&updates), "yes", "{version}");
    }
}

fn an_init_without_a_version_is_refused() {
    let script = vec![
        user(PROMPT),
        out(json!({"type": "system", "subtype": "init", "session_id": SESSION})),
        text_delta("never"),
    ];
    let (events, error) = Session::hand_made(script).refused();
    assert!(events.is_empty(), "{events:?}");
    assert!(error.contains("did not say its version"), "{error}");
    assert!(error.contains("2.1.337 or newer"), "{error}");
}

fn a_malformed_line_ends_the_session_naming_its_number() {
    for raw in ["this is not JSON", "[1]", "{\"no\":\"type\"}"] {
        let script = session_of(vec![
            text_delta("a"),
            json!({"dir": "out", "raw": raw}),
            text_delta("never"),
        ]);
        let (events, error) = Session::hand_made(script).refused();
        assert_eq!(events.len(), 1, "{events:?}");
        assert!(error.contains("line 3 "), "{error}");
        assert!(error.contains("stream-json"), "{error}");
    }
}

fn a_prompt_after_the_process_ended_says_how_it_ended() {
    let mut session = Session::hand_made(vec![user(PROMPT), json!({"dir": "out", "exit": 3})]);
    session.agent.prompt(PROMPT).expect("the prompt");
    let (_, end) = session.rest();
    assert_eq!(
        end.status.and_then(|status| status.code()),
        Some(3),
        "{end}"
    );
    let error = session.agent.prompt(PROMPT).expect_err("no process");
    assert!(
        matches!(&error, AgentError::Ended(ended) if *ended == end),
        "{error}"
    );
}

fn result(fields: Value) -> Value {
    let mut line = json!({"type": "result"});
    line.as_object_mut()
        .expect("an object")
        .extend(fields.as_object().expect("fields").clone());
    out(line)
}

fn a_recorded_result_ends_the_turn_with_its_spend() {
    for name in ["text", "read", "todo"] {
        let script = recording(name);
        let recorded = records(&script)
            .into_iter()
            .map(|record| record["line"].clone())
            .find(|line| line["type"] == "result")
            .expect("a result");
        let mut session = Session::replay(&script);
        session
            .agent
            .prompt(&recorded_prompt(&script))
            .expect("the prompt");
        let (stop_reason, spend) = session.turn_end();
        assert_eq!(stop_reason, StopReason::EndTurn, "{name}");
        let cost = spend.cost.expect("a cost");
        assert_eq!(Some(cost.amount), recorded["total_cost_usd"].as_f64());
        assert_eq!(cost.currency, "USD");
        let usage = spend.usage.expect("a usage");
        let tokens = |field: &str| recorded["usage"][field].as_u64().expect("tokens");
        let input = tokens("input_tokens");
        let output = tokens("output_tokens");
        let read = tokens("cache_read_input_tokens");
        let written = tokens("cache_creation_input_tokens");
        assert_eq!(usage.input_tokens, input);
        assert_eq!(usage.output_tokens, output);
        assert_eq!(usage.cached_read_tokens, Some(read));
        assert_eq!(usage.cached_write_tokens, Some(written));
        assert_eq!(usage.total_tokens, input + output + read + written);
        session.finish();
    }
}

fn each_result_subtype_ends_the_turn_its_way() {
    for (subtype, expected) in [
        ("success", StopReason::EndTurn),
        ("error_max_turns", StopReason::MaxTurnRequests),
    ] {
        // An `error_max_turns` may say it is an error.
        let is_error = subtype != "success";
        let fields = json!({"subtype": subtype, "is_error": is_error});
        let mut session = Session::hand_made(session_of(vec![result(fields)]));
        session.agent.prompt(PROMPT).expect("the prompt");
        let (stop_reason, spend) = session.turn_end();
        assert_eq!(stop_reason, expected, "{subtype}");
        assert_eq!(spend, Spend::default(), "{subtype}");
        session.finish();
    }
}

fn a_failed_result_is_an_error_with_its_text() {
    let cases = [
        (
            json!({"subtype": "success", "is_error": true, "result": "API Error: overloaded"}),
            "API Error: overloaded",
        ),
        (
            json!({"subtype": "error_max_budget_usd", "result": "over budget", "errors": ["other"]}),
            "over budget",
        ),
        (
            json!({"subtype": "error_from_a_newer_claude", "errors": ["first", "second"]}),
            "first; second",
        ),
        // Nobody cancelled.
        (
            json!({"subtype": "error_during_execution", "is_error": true, "errors": ["broke"]}),
            "broke",
        ),
        (
            json!({"subtype": "from_a_newer_claude", "is_error": true}),
            "from_a_newer_claude",
        ),
    ];
    for (fields, text) in cases {
        let mut session = Session::hand_made(vec![
            user(PROMPT),
            init("2.1.337"),
            result(fields),
            // The session goes on.
            user("again"),
            result(json!({"subtype": "success"})),
        ]);
        session.agent.prompt(PROMPT).expect("the prompt");
        let error = session.failure();
        assert!(matches!(error, AgentError::Rejected(_)), "{error:?}");
        assert!(error.to_string().contains(text), "{error}");
        assert!(!error.to_string().contains("other"), "{error}");
        session.agent.prompt("again").expect("the second prompt");
        assert_eq!(session.turn_end().0, StopReason::EndTurn);
        session.finish();
    }
}

fn a_turn_without_a_cost_repeats_the_last_one() {
    let mut session = Session::hand_made(vec![
        user(PROMPT),
        init("2.1.337"),
        result(json!({"subtype": "success", "total_cost_usd": 0.25})),
        user("two"),
        result(json!({"subtype": "success"})),
        user("three"),
        result(json!({"subtype": "error_during_execution", "total_cost_usd": 0.75})),
        user("four"),
        result(json!({"subtype": "success"})),
    ]);
    let amount = |session: &Session| session.turn_end().1.cost.map(|cost| cost.amount);
    session.agent.prompt(PROMPT).expect("the prompt");
    assert_eq!(amount(&session), Some(0.25));
    session.agent.prompt("two").expect("the prompt");
    assert_eq!(amount(&session), Some(0.25));
    session.agent.prompt("three").expect("the prompt");
    session.failure();
    session.agent.prompt("four").expect("the prompt");
    assert_eq!(amount(&session), Some(0.75));
    session.finish();
}

fn a_result_with_no_turn_open_is_skipped() {
    let mut session = Session::hand_made(session_of(vec![
        result(json!({"subtype": "success"})),
        result(json!({"subtype": "success"})),
        result(json!({"subtype": "error_during_execution"})),
        text_delta("after"),
    ]));
    session.agent.prompt(PROMPT).expect("the prompt");
    session.turn_end();
    let after = session.next();
    assert!(matches!(after, AgentEvent::Update(_)), "{after:?}");
    session.finish();
}

fn a_prompt_during_a_turn_is_refused() {
    let mut session = Session::hand_made(session_of(vec![text_delta("working")]));
    session.agent.prompt(PROMPT).expect("the prompt");
    let first = session.next();
    assert!(matches!(first, AgentEvent::Update(_)), "{first:?}");
    let error = session.agent.prompt("more").expect_err("a turn is open");
    assert!(matches!(error, AgentError::TurnInProgress), "{error}");
    // Closing during a turn is no error, and the fake saw no second prompt.
    session.finish();
}

fn a_claude_that_dies_mid_turn_is_an_error_with_its_status() {
    let mut session = Session::hand_made(session_of(vec![
        text_delta("working"),
        json!({"dir": "out", "exit": 3}),
    ]));
    session.agent.prompt(PROMPT).expect("the prompt");
    let AgentError::Ended(end) = session.failure() else {
        panic!("the error of an ended process");
    };
    assert_eq!(
        end.status.and_then(|status| status.code()),
        Some(3),
        "{end}"
    );
    let (events, last) = session.rest();
    assert!(events.is_empty(), "{events:?}");
    assert_eq!(last, end);
}

fn can_use_tool(id: &str, tool_use: &str, name: &str, input: Value) -> Value {
    out(
        json!({"type": "control_request", "request_id": id, "request": {
            "subtype": "can_use_tool", "tool_name": name, "tool_use_id": tool_use, "input": input
        }}),
    )
}

fn bash_asks(id: &str, command: &str) -> Value {
    can_use_tool(id, id, "Bash", json!({"command": command}))
}

fn answer(id: &str, response: Value) -> Value {
    json!({"dir": "in", "line": {"type": "control_response", "response": {
        "subtype": "success", "request_id": id, "response": response
    }}})
}

fn allowed(id: &str, command: &str) -> Value {
    answer(
        id,
        json!({"behavior": "allow", "updatedInput": {"command": command}}),
    )
}

fn denied(id: &str) -> Value {
    answer(id, json!({"behavior": "deny", "message": "any"}))
}

fn interrupted(id: &str) -> Value {
    answer(
        id,
        json!({"behavior": "deny", "message": "any", "interrupt": true}),
    )
}

fn interrupt() -> Value {
    json!({"dir": "in", "line": {
        "type": "control_request", "request_id": "script", "request": {"subtype": "interrupt"}
    }})
}

fn withdrawal(id: &str) -> Value {
    out(json!({"type": "control_cancel_request", "request_id": id}))
}

fn success() -> Value {
    result(json!({"subtype": "success"}))
}

/// The one `can_use_tool` line of a recording.
fn recorded_request(name: &str) -> Value {
    records(&recording(name))
        .into_iter()
        .map(|record| record["line"].clone())
        .find(|line| line["request"]["subtype"] == "can_use_tool")
        .expect("a permission request")
}

/// Replays a recording that asks one permission; the fake checks the answer.
fn recorded_permission(name: &str) {
    let script = recording(name);
    let recorded = recorded_request(name);
    let mut session = Session::replay_with(&script, policy_of(name));
    session
        .agent
        .prompt(&recorded_prompt(&script))
        .expect("the prompt");
    let request = session.permission();
    assert_eq!(&*request.session_id.0, SESSION);
    assert_eq!(
        Some(&*request.tool_call.tool_call_id.0),
        recorded["request"]["tool_use_id"].as_str()
    );
    assert_eq!(
        request.tool_call.fields.raw_input.as_ref(),
        Some(&recorded["request"]["input"])
    );
    let kinds: Vec<_> = request.options.iter().map(|option| option.kind).collect();
    assert_eq!(
        kinds,
        [
            PermissionOptionKind::AllowOnce,
            PermissionOptionKind::RejectOnce
        ]
    );
    assert_eq!(session.turn_end().0, StopReason::EndTurn);
    session.finish();
}

fn a_recorded_permission_allowed_answers_with_the_input() {
    recorded_permission("edit_allowed");
    recorded_permission("bash");
}

fn a_recorded_permission_rejected_is_denied() {
    recorded_permission("write_denied");
}

/// Q-212: the policy never hears of them, and each is answered with its input.
fn the_task_list_tools_are_allowed_without_asking() {
    let tools = [
        "TodoWrite",
        "TaskCreate",
        "TaskGet",
        "TaskList",
        "TaskUpdate",
    ];
    let mut lines = Vec::new();
    for (number, name) in tools.iter().enumerate() {
        let id = format!("r{number}");
        let input = json!({"todos": [{"content": name, "status": "pending"}]});
        lines.push(can_use_tool(&id, &id, name, input.clone()));
        lines.push(answer(
            &id,
            json!({"behavior": "allow", "updatedInput": input}),
        ));
    }
    lines.push(success());
    let asked = Arc::new(Mutex::new(Vec::new()));
    let seen = asked.clone();
    let policy = move |request: &RequestPermissionRequest, _: PermissionReply| {
        seen.lock()
            .expect("the requests")
            .push(request.tool_call.fields.title.clone());
    };
    let mut session = Session::hand_made_with(session_of(lines), Arc::new(policy));
    session.agent.prompt(PROMPT).expect("the prompt");
    // Not a permission request: the end of the turn comes first.
    assert_eq!(session.turn_end().0, StopReason::EndTurn);
    session.finish();
    assert!(asked.lock().expect("the requests").is_empty());
}

/// T8 chunk A2: an edit's permission request names its path, so the rules map it to `Edit {file_path}`.
fn an_edit_request_carries_its_path_for_the_rules() {
    let tools = [
        (
            "Edit",
            json!({"file_path": "/w/a.rs", "old_string": "a", "new_string": "b"}),
        ),
        ("Write", json!({"file_path": "/w/b.rs", "content": "b"})),
        ("MultiEdit", json!({"file_path": "/w/c.rs", "edits": []})),
        (
            "NotebookEdit",
            json!({"notebook_path": "/w/d.ipynb", "new_source": "x"}),
        ),
        ("Bash", json!({"command": "ls"})),
    ];
    let mut lines = Vec::new();
    for (number, (name, input)) in tools.iter().enumerate() {
        let id = format!("r{number}");
        lines.push(can_use_tool(&id, &id, name, input.clone()));
        lines.push(denied(&id));
    }
    lines.push(success());
    let asked = Arc::new(Mutex::new(Vec::new()));
    let seen = asked.clone();
    let policy = move |request: &RequestPermissionRequest, reply: PermissionReply| {
        seen.lock()
            .expect("the requests")
            .push(map_request(request, Path::new("/elsewhere")));
        reply.select("reject");
    };
    let mut session = Session::hand_made_with(session_of(lines), Arc::new(policy));
    session.agent.prompt(PROMPT).expect("the prompt");
    for _ in &tools {
        session.permission();
    }
    assert_eq!(session.turn_end().0, StopReason::EndTurn);
    session.finish();
    let edit = |path: &str| {
        Mapped::Calls(vec![RuleCall::Edit {
            file_path: Some(PathBuf::from(path)),
        }])
    };
    let bash = Mapped::Calls(vec![RuleCall::Bash {
        command: "ls".to_owned(),
    }]);
    assert_eq!(
        *asked.lock().expect("the requests"),
        [
            edit("/w/a.rs"),
            edit("/w/b.rs"),
            edit("/w/c.rs"),
            edit("/w/d.ipynb"),
            bash
        ]
    );
}

fn mode_line(mode: &str) -> Value {
    out(json!({"type": "system", "subtype": "status", "status": null, "permissionMode": mode}))
}

/// The mode updates of a session whose `claude` reports `modes`, with their warnings.
fn modes_reported(modes: &[&str]) -> Vec<(String, Option<String>)> {
    let mut lines: Vec<Value> = modes.iter().map(|mode| mode_line(mode)).collect();
    lines.push(success());
    Session::hand_made(session_of(lines))
        .updates(PROMPT)
        .into_iter()
        .filter_map(|update| match update {
            SessionUpdate::CurrentModeUpdate(update) => Some((
                update.current_mode_id.0.to_string(),
                auto_approve_warning(&update).map(str::to_owned),
            )),
            _ => None,
        })
        .collect()
}

/// Done-when 8 of T8: the ADE never selects these modes, so `claude` reporting one is warned of.
fn a_mode_that_approves_by_itself_carries_a_warning() {
    let modes = ["acceptEdits", "bypassPermissions", "auto"];
    let reported = modes_reported(&modes);
    assert_eq!(reported.len(), 3, "{reported:?}");
    for ((mode, warning), expected) in reported.iter().zip(modes) {
        assert_eq!(mode, expected);
        let warning = warning.as_deref().expect("a warning");
        assert!(warning.contains(&format!("`{expected}`")), "{warning}");
        assert!(warning.contains("without asking"), "{warning}");
    }
}

fn a_mode_reported_again_or_one_that_asks_has_no_warning() {
    let reported = modes_reported(&["default", "plan", "plan", "acceptEdits", "default"]);
    let expected = [
        ("plan".to_owned(), None),
        ("acceptEdits".to_owned(), Some(())),
        ("default".to_owned(), None),
    ];
    let shapes: Vec<_> = reported
        .iter()
        .map(|(mode, warning)| (mode.clone(), warning.as_ref().map(|_| ())))
        .collect();
    assert_eq!(shapes, expected);
}

fn manual_is_the_default_mode_under_another_name() {
    assert_eq!(modes_reported(&["manual"]), []);
    assert_eq!(
        modes_reported(&["plan", "manual"]),
        [("plan".to_owned(), None), ("default".to_owned(), None)]
    );
}

/// The settings `claude` is launched with parse as JSON and ask for each tool that edits or runs commands.
fn the_launch_settings_ask_for_every_edit_and_command() {
    let settings: Value = serde_json::from_str(FLAGS[11]).expect("JSON settings");
    assert_eq!(FLAGS[8..11], ["--permission-mode", "default", "--settings"]);
    assert_eq!(
        settings,
        json!({"permissions": {"ask": ["Edit", "Write", "MultiEdit", "NotebookEdit", "Bash"]}})
    );
}

fn answered_with(policy: Arc<dyn PermissionPolicy>, expected: Value) {
    let script = session_of(vec![bash_asks("r1", "ls"), expected, success()]);
    Session::hand_made_with(script, policy).turn(PROMPT);
}

fn an_option_that_was_not_offered_denies() {
    for option in ["allow_always", "ALLOW", ""] {
        let policy = move |_: &RequestPermissionRequest, reply: PermissionReply| {
            reply.select(option);
        };
        answered_with(Arc::new(policy), denied("r1"));
    }
}

fn a_policy_that_answers_cancelled_interrupts() {
    let policy = |_: &RequestPermissionRequest, reply: PermissionReply| {
        reply.cancel();
    };
    answered_with(Arc::new(policy), interrupted("r1"));
}

fn interrupted_result() -> Value {
    result(json!({"subtype": "error_during_execution", "is_error": true, "errors": ["broke"]}))
}

/// The turn failed with the interrupted result: nothing marked it cancelled.
fn assert_broke(session: &Session) {
    let error = session.failure().to_string();
    assert!(error.contains("broke"), "{error}");
}

fn a_turn_the_policy_cancels_on_the_reading_thread_ends_cancelled() {
    let script = vec![
        user(PROMPT),
        init("2.1.337"),
        bash_asks("r1", "ls"),
        interrupted("r1"),
        interrupted_result(),
        // The next turn starts unmarked.
        user("again"),
        interrupted_result(),
    ];
    let policy = |_: &RequestPermissionRequest, reply: PermissionReply| {
        assert!(reply.cancel());
    };
    let mut session = Session::hand_made_with(script, Arc::new(policy));
    session.agent.prompt(PROMPT).expect("the prompt");
    session.permission();
    assert_eq!(session.turn_end().0, StopReason::Cancelled);
    session.agent.prompt("again").expect("the prompt");
    assert_broke(&session);
    session.finish();
}

fn a_turn_the_policy_cancels_from_another_thread_ends_cancelled() {
    let script = session_of(vec![
        bash_asks("r1", "ls"),
        interrupted("r1"),
        interrupted_result(),
    ]);
    let (policy, replies) = keeping();
    let mut session = Session::hand_made_with(script, policy);
    session.agent.prompt(PROMPT).expect("the prompt");
    session.permission();
    assert!(replies.recv_timeout(WAIT).expect("the reply").cancel());
    assert_eq!(session.turn_end().0, StopReason::Cancelled);
    session.finish();
}

fn the_turn_is_marked_cancelled_before_the_answer_reaches_claude() {
    // An id too long for the pipe: the write of the answer lasts until the fake reads it.
    let id = "r".repeat(4 << 20);
    let script = session_of(vec![
        bash_asks(&id, "ls"),
        json!({"dir": "arriving"}),
        interrupted_result(),
        json!({"pause_ms": 500}),
        interrupted(&id),
    ]);
    let (policy, replies) = keeping();
    let mut session = Session::hand_made_with(script, policy);
    session.agent.prompt(PROMPT).expect("the prompt");
    let reply = replies.recv_timeout(WAIT).expect("the reply");
    let answering = thread::spawn(move || reply.cancel());
    session.permission();
    assert_eq!(session.turn_end().0, StopReason::Cancelled);
    assert!(answering.join().expect("the answer"));
    session.finish();
}

fn cancelling_a_request_of_an_earlier_turn_leaves_the_new_one_alone() {
    // Answered by the policy from another thread, and at once while the new turn asks.
    for on_the_reading_thread in [false, true] {
        let mut script = vec![
            user(PROMPT),
            init("2.1.337"),
            bash_asks("r1", "one"),
            success(),
            user("again"),
        ];
        if on_the_reading_thread {
            script.extend([
                bash_asks("r2", "two"),
                interrupted("r1"),
                allowed("r2", "two"),
            ]);
        } else {
            script.push(interrupted("r1"));
        }
        script.push(interrupted_result());
        let earlier: Arc<Mutex<Option<PermissionReply>>> = Arc::default();
        let kept = earlier.clone();
        let policy = move |_: &RequestPermissionRequest, reply: PermissionReply| {
            let mut kept = kept.lock().expect("the reply");
            match kept.take() {
                None => *kept = Some(reply),
                Some(earlier) => {
                    assert!(earlier.cancel());
                    assert!(reply.select("allow"));
                }
            }
        };
        let mut session = Session::hand_made_with(script, Arc::new(policy));
        session.agent.prompt(PROMPT).expect("the prompt");
        session.permission();
        session.turn_end();
        session.agent.prompt("again").expect("the prompt");
        if on_the_reading_thread {
            session.permission();
        } else {
            let reply = earlier.lock().expect("the reply").take().expect("kept");
            assert!(reply.cancel());
        }
        assert_broke(&session);
        session.finish();
    }
}

fn a_withdrawn_request_does_not_cancel_the_turn() {
    let script = session_of(vec![
        bash_asks("r1", "ls"),
        withdrawal("r1"),
        text_delta("on"),
        interrupted_result(),
    ]);
    let (policy, replies) = keeping();
    let mut session = Session::hand_made_with(script, policy);
    session.agent.prompt(PROMPT).expect("the prompt");
    session.permission();
    assert_eq!(session.chunk(), "on");
    let reply = replies.recv_timeout(WAIT).expect("the reply");
    assert!(!reply.cancel(), "withdrawn");
    assert_broke(&session);
    session.finish();
}

fn a_rejected_permission_does_not_cancel_the_turn() {
    let script = session_of(vec![
        bash_asks("r1", "ls"),
        denied("r1"),
        interrupted_result(),
    ]);
    let mut session = Session::hand_made_with(script, reject());
    session.agent.prompt(PROMPT).expect("the prompt");
    session.permission();
    assert_broke(&session);
    session.finish();
}

fn a_dropped_reply_does_not_cancel_the_turn() {
    // The request stays pending: nothing answers it.
    let script = session_of(vec![bash_asks("r1", "ls"), interrupted_result()]);
    let mut session = Session::hand_made(script);
    session.agent.prompt(PROMPT).expect("the prompt");
    session.permission();
    assert_broke(&session);
    session.finish();
}

/// A request the policy must not see: it is denied, and no event tells of it.
fn denied_unasked(mut script: Vec<Value>) {
    script.push(denied("r1"));
    script.push(text_delta("on"));
    let (policy, replies) = keeping();
    let mut session = Session::hand_made_with(script, policy);
    session.agent.prompt(PROMPT).expect("the prompt");
    assert_eq!(session.chunk(), "on");
    session.finish();
    assert!(replies.try_recv().is_err(), "the policy was asked");
}

fn a_request_that_is_incomplete_is_denied_without_asking() {
    for missing in ["tool_name", "tool_use_id", "input"] {
        let mut request = bash_asks("r1", "ls");
        request["line"]["request"]
            .as_object_mut()
            .expect("an object")
            .remove(missing);
        denied_unasked(session_of(vec![request]));
    }
}

fn a_permission_before_init_is_denied_without_asking() {
    denied_unasked(vec![user(PROMPT), bash_asks("r1", "ls")]);
}

fn a_request_without_an_id_ends_the_session() {
    let mut request = bash_asks("r1", "ls");
    request["line"]
        .as_object_mut()
        .expect("an object")
        .remove("request_id");
    let (events, error) = Session::hand_made(session_of(vec![request])).refused();
    assert!(events.is_empty(), "{events:?}");
    assert!(error.contains("line 2 "), "{error}");
    assert!(error.contains("no `request_id`"), "{error}");
}

fn each_waiting_request_gets_its_own_answer() {
    let script = session_of(vec![
        bash_asks("r1", "one"),
        bash_asks("r2", "two"),
        allowed("r2", "two"),
        denied("r1"),
        success(),
    ]);
    let (policy, replies) = keeping();
    let mut session = Session::hand_made_with(script, policy);
    session.agent.prompt(PROMPT).expect("the prompt");
    let first = replies.recv_timeout(WAIT).expect("the first");
    let second = replies.recv_timeout(WAIT).expect("the second");
    assert!(second.select("allow"));
    assert!(first.select("reject"));
    session.permission();
    session.permission();
    session.turn_end();
    session.finish();
}

fn a_repeated_request_id_leaves_only_the_new_request() {
    let script = session_of(vec![
        bash_asks("r1", "one"),
        bash_asks("r1", "two"),
        text_delta("both"),
        allowed("r1", "two"),
        success(),
    ]);
    let (policy, replies) = keeping();
    let mut session = Session::hand_made_with(script, policy);
    session.agent.prompt(PROMPT).expect("the prompt");
    session.permission();
    session.permission();
    assert_eq!(session.chunk(), "both");
    let first = replies.recv_timeout(WAIT).expect("the first");
    let second = replies.recv_timeout(WAIT).expect("the second");
    assert!(!first.select("allow"), "replaced");
    assert!(second.select("allow"));
    session.turn_end();
    session.finish();
}

fn a_request_withdrawn_before_the_answer_is_never_answered() {
    let script = session_of(vec![
        bash_asks("r1", "ls"),
        withdrawal("unknown"),
        withdrawal("r1"),
        text_delta("on"),
    ]);
    let (policy, replies) = keeping();
    let mut session = Session::hand_made_with(script, policy);
    session.agent.prompt(PROMPT).expect("the prompt");
    session.permission();
    // The withdrawal was read while the policy had not answered.
    assert_eq!(session.chunk(), "on");
    let reply = replies.recv_timeout(WAIT).expect("the reply");
    assert!(!reply.select("allow"), "withdrawn");
    // The fake fails on any line it does not expect.
    session.finish();
}

fn a_withdrawal_after_the_answer_changes_nothing() {
    let script = session_of(vec![
        bash_asks("r1", "ls"),
        allowed("r1", "ls"),
        withdrawal("r1"),
        success(),
    ]);
    Session::hand_made_with(script, allow()).turn(PROMPT);
}

fn closing_while_a_permission_waits_never_answers_it() {
    let (policy, replies) = keeping();
    let mut session = Session::hand_made_with(session_of(vec![bash_asks("r1", "ls")]), policy);
    session.agent.prompt(PROMPT).expect("the prompt");
    session.permission();
    let reply = replies.recv_timeout(WAIT).expect("the reply");
    session.finish();
    assert!(!reply.select("allow"), "the session is gone");
}

fn dying_while_a_permission_waits_releases_it() {
    let script = session_of(vec![
        bash_asks("r1", "ls"),
        json!({"dir": "out", "exit": 3}),
    ]);
    let (policy, replies) = keeping();
    let mut session = Session::hand_made_with(script, policy);
    session.agent.prompt(PROMPT).expect("the prompt");
    session.permission();
    let error = session.failure();
    assert!(
        matches!(&error, AgentError::Ended(end) if end.status.and_then(|s| s.code()) == Some(3)),
        "{error}"
    );
    session.rest();
    let reply = replies.recv_timeout(WAIT).expect("the reply");
    assert!(!reply.select("allow"), "released");
}

fn a_recorded_interrupt_cancels_the_turn() {
    let script = recording("interrupt");
    let mut session = Session::replay(&script);
    session
        .agent
        .prompt(&recorded_prompt(&script))
        .expect("the prompt");
    // The recording interrupts after the second delta.
    session.chunk();
    session.chunk();
    session.agent.cancel().expect("cancelled");
    let (stop_reason, spend) = session.turn_end();
    assert_eq!(stop_reason, StopReason::Cancelled);
    assert_eq!(spend.cost.map(|cost| cost.amount), Some(0.000_710_05));
    session.finish();
}

fn a_recorded_interrupted_result_without_a_cancel_is_an_error() {
    let mut script = records(&recording("interrupt"));
    script.retain(|record| {
        let kind = &record["line"]["type"];
        kind != "control_request" && kind != "control_response"
    });
    let prompt = recorded_prompt(&recording("interrupt"));
    let mut session = Session::hand_made(script);
    session.agent.prompt(&prompt).expect("the prompt");
    let error = session.failure().to_string();
    assert!(error.contains("error_during_execution"), "{error}");
    assert!(error.contains("[ede_diagnostic]"), "{error}");
    session.finish();
}

fn cancelling_answers_every_permission_cancelled() {
    let script = vec![
        user(PROMPT),
        init("2.1.337"),
        bash_asks("r1", "one"),
        bash_asks("r2", "two"),
        interrupt(),
        interrupted("r1"),
        interrupted("r2"),
        // A request still on its way when the turn was cancelled.
        bash_asks("r3", "three"),
        interrupted("r3"),
        out(json!({"type": "control_response", "response": {
            "subtype": "success", "request_id": "script"
        }})),
        result(json!({"subtype": "error_during_execution", "is_error": true})),
        // The next turn asks the policy again, and its failure is no cancel.
        user("again"),
        bash_asks("r4", "four"),
        allowed("r4", "four"),
        result(json!({"subtype": "error_during_execution", "errors": ["broke"]})),
    ];
    let (policy, replies) = keeping();
    let mut session = Session::hand_made_with(script, policy);
    session.agent.prompt(PROMPT).expect("the prompt");
    session.permission();
    session.permission();
    let first = replies.recv_timeout(WAIT).expect("the first");
    let second = replies.recv_timeout(WAIT).expect("the second");
    session.agent.cancel().expect("cancelled");
    assert!(!first.select("allow"), "cancelled");
    assert!(!second.select("allow"), "cancelled");
    session.permission();
    assert_eq!(session.turn_end().0, StopReason::Cancelled);
    assert!(replies.try_recv().is_err(), "asked after the cancel");
    session.agent.prompt("again").expect("the prompt");
    session.permission();
    let fourth = replies.recv_timeout(WAIT).expect("the fourth");
    assert!(fourth.select("allow"));
    let error = session.failure().to_string();
    assert!(error.contains("broke"), "{error}");
    session.finish();
}

fn cancelling_with_no_turn_open_sends_nothing() {
    let mut session = Session::hand_made(session_of(vec![success()]));
    session.agent.cancel().expect("nothing to cancel");
    session.agent.prompt(PROMPT).expect("the prompt");
    session.turn_end();
    session.agent.cancel().expect("nothing to cancel");
    session.finish();
    let error = session.agent.cancel().expect_err("no process");
    assert!(matches!(error, AgentError::Ended(_)), "{error}");
}

fn nothing_can_be_asked_before_the_session_starts() {
    let mut agent = ClaudeAgent::new();
    assert!(matches!(agent.prompt("x"), Err(AgentError::NotStarted)));
    assert!(matches!(agent.cancel(), Err(AgentError::NotStarted)));
    assert!(matches!(agent.close(), Ok(())));
    assert_eq!(agent.session_id(), None);
}

fn a_folder_that_is_relative_or_missing_is_refused() {
    let folder = tempfile::tempdir().expect("a folder");
    let script = folder.path().join("script.jsonl");
    fs::write(&script, "").expect("the script");
    let mut agent = agent(&script, folder.path());
    let error = agent
        .start_session(Path::new("here"), never())
        .expect_err("relative");
    assert!(matches!(error, AgentError::RelativeFolder(_)), "{error}");
    let error = agent
        .start_session(&folder.path().join("gone"), never())
        .expect_err("missing");
    assert!(matches!(error, AgentError::MissingFolder(_)), "{error}");
    let _events = agent
        .start_session(folder.path(), never())
        .expect("a session");
    let error = agent
        .start_session(folder.path(), never())
        .expect_err("twice");
    assert!(matches!(error, AgentError::AlreadyStarted), "{error}");
}

fn a_claude_that_does_not_exist_is_reported_as_not_found() {
    let folder = tempfile::tempdir().expect("a folder");
    let mut agent = ClaudeAgent::at(folder.path().join("claude"));
    let error = agent
        .start_session(folder.path(), never())
        .expect_err("no program");
    assert!(error.to_string().contains("claude"), "{error}");
    assert!(error.to_string().contains("was not found"), "{error}");
}

fn a_claude_that_does_not_read_leaves_the_prompt_waiting() {
    assert_eq!(ClaudeAgent::new().waiting_since(), None, "not started");
    let mut session = Session::hand_made(vec![json!({"pause_ms": 60_000})]);
    assert_eq!(session.agent.waiting_since(), None, "nothing sent");
    let before = Instant::now();
    // Longer than a pipe holds.
    session
        .agent
        .prompt(&"x".repeat(1 << 20))
        .expect("the prompt");
    let since = session.agent.waiting_since().expect("the prompt waits");
    assert!(before <= since && since <= Instant::now());
    session.agent.close().expect("closed");
}
