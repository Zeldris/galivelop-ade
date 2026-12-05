//! The Claude Code adapter against a fake `claude`: this binary run again, replaying a script. A script is a recording
//! (see `fixtures/claude/README.md`) or hand-made lines in the same format: `in` lines are waited for and checked,
//! `out` lines are written as they are (`raw` instead of `line` writes text that need not be JSON), and `exit` ends the
//! fake with that status.

mod harness;

use std::env;
use std::fs;
use std::io::{self, BufRead};
use std::path::{Path, PathBuf};
use std::process;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

use gvade_core::agent::acp::{
    ContentBlock, Plan, PlanEntryPriority, PlanEntryStatus, RequestPermissionRequest,
    SessionUpdate, ToolCall, ToolCallContent, ToolCallStatus, ToolCallUpdate, ToolKind,
};
use gvade_core::agent::claude::ClaudeAgent;
use gvade_core::agent::permission::{PermissionPolicy, PermissionReply};
use gvade_core::agent::process::ProcessEnd;
use gvade_core::agent::{Agent, AgentError, AgentEvent};
use serde_json::{Value, json};
use tempfile::TempDir;

const WAIT: Duration = Duration::from_secs(20);

/// The session id the recordings hold.
const SESSION: &str = "00000000-0000-4000-8000-000000000001";

const PROMPT: &str = "go";

/// Done-when 7.
const FLAGS: [&str; 8] = [
    "--output-format",
    "stream-json",
    "--verbose",
    "--input-format",
    "stream-json",
    "--include-partial-messages",
    "--permission-prompt-tool",
    "stdio",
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
            cancelling_is_not_supported_yet,
            nothing_can_be_asked_before_the_session_starts,
            a_folder_that_is_relative_or_missing_is_refused,
            a_claude_that_does_not_exist_is_reported_as_not_found,
        ],
    );
}

// The fake `claude`.

fn fake_claude(script: &str) {
    let args: Vec<String> = env::args().skip(1).collect();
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
    let mut input = io::stdin().lock().lines();
    let mut read = move || -> Option<Value> {
        let line = input.next()?.expect("a line");
        Some(serde_json::from_str(&line).expect("JSON from the adapter"))
    };
    for record in records(Path::new(script)) {
        if let Some(code) = record["exit"].as_i64() {
            process::exit(code as i32);
        }
        let line = &record["line"];
        match record["dir"].as_str().expect("a direction") {
            // The adapter does not answer permissions yet: the chunk that adds them removes this arm.
            "in" if line["type"] == "control_response" => {}
            "in" => assert_eq!(read().expect("a line from the adapter"), *line),
            _ => match record["raw"].as_str() {
                Some(raw) => println!("{raw}"),
                None => println!("{line}"),
            },
        }
    }
    if let Some(extra) = read() {
        panic!("a line nothing expects: {extra}");
    }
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
        Self::replay_in(script, tempfile::tempdir().expect("a folder"))
    }

    fn replay_in(script: &Path, folder: TempDir) -> Self {
        let mut agent = agent(script, folder.path());
        let events = agent
            .start_session(folder.path(), never())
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
        let path = folder.path().join("script.jsonl");
        let lines: String = script.iter().map(|record| format!("{record}\n")).collect();
        fs::write(&path, lines).expect("the script");
        Self::replay_in(&path, folder)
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
            .map(|event| match event {
                AgentEvent::Update(update) => *update,
                other => panic!("not an update: {other:?}"),
            })
            .collect()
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

fn replay(name: &str) -> Vec<SessionUpdate> {
    let script = recording(name);
    Session::replay(&script).updates(&recorded_prompt(&script))
}

/// A recording replayed, with the session's folder.
fn replay_with_folder(name: &str) -> (Vec<SessionUpdate>, TempDir) {
    let script = recording(name);
    let mut session = Session::replay(&script);
    let updates = session.updates(&recorded_prompt(&script));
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
    for name in ["read", "edit_allowed", "write_denied", "bash", "todo"] {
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
            json!({"type": "control_request", "request_id": "r", "request": {"subtype": "can_use_tool"}}),
        ),
        out(json!({"type": "control_cancel_request", "request_id": "r"})),
        out(json!({"type": "control_response", "response": {"subtype": "success"}})),
        out(json!({"type": "result", "subtype": "success"})),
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

fn cancelling_is_not_supported_yet() {
    let mut session = Session::hand_made(Vec::new());
    let error = session.agent.cancel().expect_err("not yet");
    assert!(error.to_string().contains("not supported yet"), "{error}");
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
