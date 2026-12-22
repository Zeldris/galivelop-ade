//! The native ACP client against a fake ACP agent: this binary run again, with one script per case.

mod harness;

use std::env;
use std::io::{self, BufRead};
use std::path::{Path, PathBuf};
use std::process::{self, Command};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use gvade_core::agent::acp::{
    ContentBlock, PermissionOptionKind, RequestPermissionRequest, SessionUpdate, StopReason,
    ToolCallContent, ToolCallStatus, ToolKind,
};
use gvade_core::agent::client::AcpAgent;
use gvade_core::agent::permission::{PermissionPolicy, PermissionReply};
use gvade_core::agent::process::ProcessEnd;
use gvade_core::agent::{Agent, AgentError, AgentEvent, Spend};
use serde_json::{Value, json};
use tempfile::TempDir;

const WAIT: Duration = Duration::from_secs(20);

const SESSION: &str = "session-1";

fn main() {
    harness::main(
        fake_agent,
        tests![
            a_text_reply_arrives_in_chunks_and_the_turn_ends_with_its_spend,
            a_cost_reported_between_turns_ends_the_next_turn,
            a_tool_call_with_a_diff_and_its_update_arrive_as_updates,
            an_allowed_permission_selects_the_allow_option,
            a_denied_permission_selects_the_reject_option,
            cancelling_while_a_permission_waits_answers_it_cancelled,
            another_protocol_version_is_refused_naming_both,
            a_malformed_line_ends_the_session_naming_its_number,
            an_agent_that_dies_mid_turn_ends_with_its_status_and_stderr,
            file_and_terminal_requests_are_answered_method_not_found,
            a_rejected_prompt_is_an_error_and_the_session_goes_on,
            closing_during_a_turn_ends_the_session_without_an_error,
            nothing_can_be_asked_before_the_session_starts,
            a_folder_that_is_relative_or_missing_is_refused,
            a_program_that_does_not_exist_is_reported_as_not_found,
            the_mode_session_new_gives_arrives_as_a_mode_update,
            the_start_mode_is_set_after_session_new,
            a_refused_start_mode_fails_the_start_with_the_agents_message,
            an_agent_that_does_not_read_leaves_the_prompt_waiting,
        ],
    );
}

// The fake agent.

fn send(value: Value) {
    println!("{value}");
}

/// The client's side of the wire as the fake agent reads it.
struct Client(io::Lines<io::StdinLock<'static>>);

impl Client {
    fn next(&mut self) -> Option<Value> {
        let line = self.0.next()?.expect("a line");
        let message: Value = serde_json::from_str(&line).expect("JSON from the client");
        assert_eq!(message["jsonrpc"], "2.0");
        Some(message)
    }

    fn read(&mut self) -> Value {
        self.next().expect("a message from the client")
    }

    /// The next message, which must be the request `method`: its id and parameters.
    fn request(&mut self, method: &str) -> (Value, Value) {
        let message = self.read();
        assert_eq!(message["method"], method, "{message}");
        assert!(!message["id"].is_null(), "a request: {message}");
        (message["id"].clone(), message["params"].clone())
    }

    /// The next prompt, which must be `text`: its id.
    fn prompt(&mut self, text: &str) -> Value {
        let (id, params) = self.request("session/prompt");
        assert_eq!(params["sessionId"], SESSION);
        assert_eq!(params["prompt"], json!([{"type": "text", "text": text}]));
        id
    }

    /// Asks the client for something and returns its reply.
    fn ask(&mut self, id: &str, method: &str, params: Value) -> Value {
        send(json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        let reply = self.read();
        assert_eq!(reply["id"], id, "{reply}");
        reply
    }

    fn initialize(&mut self, version: u16) {
        let (id, params) = self.request("initialize");
        assert_eq!(params["protocolVersion"], 1);
        let capabilities = &params["clientCapabilities"];
        assert_ne!(capabilities["terminal"], true, "{capabilities}");
        assert_ne!(capabilities["fs"]["readTextFile"], true, "{capabilities}");
        assert_ne!(capabilities["fs"]["writeTextFile"], true, "{capabilities}");
        send(json!({"jsonrpc": "2.0", "id": id, "result": {"protocolVersion": version}}));
    }

    fn new_session(&mut self) {
        self.new_session_in(None);
    }

    /// Answers `session/new`, with the mode the session starts in when `mode` names one.
    fn new_session_in(&mut self, mode: Option<&str>) {
        let (id, params) = self.request("session/new");
        let cwd = PathBuf::from(params["cwd"].as_str().expect("a folder"));
        assert!(cwd.is_absolute(), "{}", cwd.display());
        let here = env::current_dir().expect("the working folder");
        assert_eq!(
            cwd.canonicalize().expect("the session folder"),
            here.canonicalize().expect("the working folder")
        );
        assert_eq!(params["mcpServers"], json!([]));
        let mut result = json!({"sessionId": SESSION});
        if let Some(mode) = mode {
            result["modes"] = json!({
                "currentModeId": mode,
                "availableModes": [
                    {"id": "read-only", "name": "Read Only"},
                    {"id": mode, "name": mode}
                ]
            });
        }
        send(json!({"jsonrpc": "2.0", "id": id, "result": result}));
    }

    /// Waits for the client to close the input.
    fn drain(&mut self) {
        while self.next().is_some() {}
    }
}

fn update(update: Value) {
    send(json!({
        "jsonrpc": "2.0",
        "method": "session/update",
        "params": {"sessionId": SESSION, "update": update}
    }));
}

fn chunk(text: &str) {
    update(json!({
        "sessionUpdate": "agent_message_chunk",
        "content": {"type": "text", "text": text}
    }));
}

fn end_turn(id: Value, stop_reason: &str) {
    send(json!({"jsonrpc": "2.0", "id": id, "result": {"stopReason": stop_reason}}));
}

fn permission_params() -> Value {
    json!({
        "sessionId": SESSION,
        "toolCall": {"toolCallId": "call-1", "title": "Run rm"},
        "options": [
            {"optionId": "yes", "name": "Allow", "kind": "allow_once"},
            {"optionId": "no", "name": "Reject", "kind": "reject_once"}
        ]
    })
}

fn fake_agent(mode: &str) {
    let mut client = Client(io::stdin().lock().lines());
    if mode == "version" {
        client.initialize(2);
        client.drain();
        return;
    }
    client.initialize(1);
    if mode == "start-mode" {
        client.new_session_in(Some("agent-full-access"));
        client.drain();
        return;
    }
    client.new_session();
    match mode {
        "set-mode" | "set-mode-refused" => {
            let (id, params) = client.request("session/set_mode");
            assert_eq!(params["sessionId"], SESSION, "{params}");
            assert_eq!(params["modeId"], "read-only", "{params}");
            if mode == "set-mode" {
                send(json!({"jsonrpc": "2.0", "id": id, "result": {}}));
            } else {
                send(json!({
                    "jsonrpc": "2.0", "id": id,
                    "error": {"code": -32602, "message": "mode read-only is not allowed here"}
                }));
            }
        }
        "chunks" => {
            let id = client.prompt("say hello");
            chunk("Hel");
            update(json!({"sessionUpdate": "from_a_newer_protocol"}));
            chunk("lo");
            update(json!({
                "sessionUpdate": "usage_update",
                "used": 10, "size": 100,
                "cost": {"amount": 0.25, "currency": "USD"}
            }));
            send(json!({"jsonrpc": "2.0", "id": id, "result": {
                "stopReason": "end_turn",
                "usage": {"totalTokens": 15, "inputTokens": 10, "outputTokens": 5}
            }}));
            let id = client.prompt("again");
            end_turn(id, "max_tokens");
        }
        "between-turns" => {
            let id = client.prompt("first");
            end_turn(id, "end_turn");
            update(json!({
                "sessionUpdate": "usage_update",
                "used": 10, "size": 100,
                "cost": {"amount": 3.0, "currency": "credits"}
            }));
            let id = client.prompt("second");
            end_turn(id, "end_turn");
        }
        "tool" => {
            let id = client.prompt("edit it");
            let path = env::current_dir().expect("a folder").join("a.txt");
            update(json!({
                "sessionUpdate": "tool_call",
                "toolCallId": "call-1", "title": "Edit a.txt", "kind": "edit", "status": "pending",
                "content": [{"type": "diff", "path": path, "oldText": "one", "newText": "two"}]
            }));
            update(json!({
                "sessionUpdate": "tool_call_update",
                "toolCallId": "call-1", "status": "completed"
            }));
            end_turn(id, "end_turn");
        }
        "permission" => {
            let id = client.prompt("remove it");
            let reply = client.ask("ask-1", "session/request_permission", permission_params());
            assert_eq!(reply["result"]["outcome"]["outcome"], "selected", "{reply}");
            chunk(
                reply["result"]["outcome"]["optionId"]
                    .as_str()
                    .expect("an option"),
            );
            end_turn(id, "end_turn");
        }
        "cancel" => {
            let id = client.prompt("remove it");
            send(json!({
                "jsonrpc": "2.0", "id": "ask-1",
                "method": "session/request_permission", "params": permission_params()
            }));
            let cancel = client.read();
            assert_eq!(cancel["method"], "session/cancel", "{cancel}");
            assert!(cancel.get("id").is_none(), "a notification: {cancel}");
            assert_eq!(cancel["params"]["sessionId"], SESSION);
            let reply = client.read();
            assert_eq!(reply["id"], "ask-1", "{reply}");
            assert_eq!(reply["result"]["outcome"], json!({"outcome": "cancelled"}));
            // A request still on its way when the turn was cancelled.
            let reply = client.ask("ask-2", "session/request_permission", permission_params());
            assert_eq!(reply["result"]["outcome"], json!({"outcome": "cancelled"}));
            end_turn(id, "cancelled");
        }
        "malformed" => {
            // Lines 1 and 2 were the replies of the handshake.
            client.prompt("go");
            chunk("fine");
            println!("Welcome to the agent!");
            client.drain();
        }
        "dies" => {
            client.prompt("go");
            chunk("working");
            eprintln!("fatal: out of cheese");
            process::exit(3);
        }
        "client-methods" => {
            let id = client.prompt("go");
            for method in ["fs/read_text_file", "fs/write_text_file", "terminal/create"] {
                let reply = client.ask("q", method, json!({"sessionId": SESSION}));
                assert_eq!(reply["error"]["code"], -32601, "{method}: {reply}");
            }
            let reply = client.ask("q", "session/request_permission", json!({}));
            assert_eq!(reply["error"]["code"], -32602, "{reply}");
            end_turn(id, "end_turn");
        }
        "rejects" => {
            let id = client.prompt("first");
            send(json!({
                "jsonrpc": "2.0", "id": id,
                "error": {"code": -32000, "message": "no such luck"}
            }));
            let id = client.prompt("second");
            end_turn(id, "refusal");
        }
        "deaf" => {
            client.initialize(1);
            client.new_session();
            thread::sleep(Duration::from_secs(60));
        }
        "silent" => {
            client.prompt("go");
            chunk("thinking");
        }
        other => panic!("unknown fake agent `{other}`"),
    }
    client.drain();
}

// Helpers.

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

fn never() -> Arc<dyn PermissionPolicy> {
    Arc::new(|_: &RequestPermissionRequest, _: PermissionReply| {})
}

fn agent(mode: &'static str) -> AcpAgent {
    AcpAgent::new(move || harness::fake_child(mode))
}

struct Session {
    agent: AcpAgent,
    events: Receiver<AgentEvent>,
    _folder: TempDir,
}

fn start_with(mode: &'static str, policy: Arc<dyn PermissionPolicy>) -> Session {
    let folder = TempDir::new().expect("a folder");
    let mut agent = agent(mode);
    let events = agent
        .start_session(folder.path(), policy)
        .expect("a session");
    Session {
        agent,
        events,
        _folder: folder,
    }
}

fn start(mode: &'static str) -> Session {
    start_with(mode, never())
}

impl Session {
    fn prompt(&mut self, text: &str) {
        self.agent.prompt(text).expect("a sent prompt");
    }

    fn next(&self) -> AgentEvent {
        self.events
            .recv_timeout(WAIT)
            .expect("an event from the agent")
    }

    fn update(&self) -> SessionUpdate {
        match self.next() {
            AgentEvent::Update(update) => *update,
            other => panic!("an update, not {other:?}"),
        }
    }

    fn text(&self) -> String {
        match self.update() {
            SessionUpdate::AgentMessageChunk(chunk) => match chunk.content {
                ContentBlock::Text(text) => text.text,
                other => panic!("text, not {other:?}"),
            },
            other => panic!("a message chunk, not {other:?}"),
        }
    }

    fn turn_end(&self) -> (StopReason, Spend) {
        match self.next() {
            AgentEvent::TurnEnded { stop_reason, spend } => (stop_reason, spend),
            other => panic!("the end of the turn, not {other:?}"),
        }
    }

    fn permission(&self) -> RequestPermissionRequest {
        match self.next() {
            AgentEvent::Permission(request) => *request,
            other => panic!("a permission request, not {other:?}"),
        }
    }

    fn error(&self) -> AgentError {
        match self.next() {
            AgentEvent::Error(error) => error,
            other => panic!("an error, not {other:?}"),
        }
    }

    /// The last event: the end of the process, after which the channel is closed.
    fn ended(&self) -> ProcessEnd {
        let end = match self.next() {
            AgentEvent::Ended(end) => end,
            other => panic!("the end of the process, not {other:?}"),
        };
        assert!(matches!(
            self.events.recv_timeout(WAIT),
            Err(RecvTimeoutError::Disconnected)
        ));
        end
    }

    /// Closes the session and checks that the fake agent was content with what it read.
    fn close(mut self) {
        self.agent.close().expect("closed");
        let end = self.ended();
        assert_eq!(
            end.status.expect("a status").code(),
            Some(0),
            "{}",
            end.stderr_tail
        );
    }
}

// The cases.

fn a_text_reply_arrives_in_chunks_and_the_turn_ends_with_its_spend() {
    let mut session = start("chunks");
    assert_eq!(
        session.agent.session_id().expect("an id").to_string(),
        SESSION
    );
    session.prompt("say hello");
    assert_eq!(session.text(), "Hel");
    // The update of an unknown kind between the chunks is skipped.
    assert_eq!(session.text(), "lo");
    assert!(matches!(session.update(), SessionUpdate::UsageUpdate(_)));
    let (stop_reason, spend) = session.turn_end();
    assert_eq!(stop_reason, StopReason::EndTurn);
    let cost = spend.cost.expect("a cost");
    assert_eq!((cost.amount, cost.currency.as_str()), (0.25, "USD"));
    assert_eq!(spend.usage.expect("usage").total_tokens, 15);
    session.prompt("again");
    // The cost is the session's running total, so it stays; the usage was the last turn's.
    let (stop_reason, spend) = session.turn_end();
    assert_eq!(stop_reason, StopReason::MaxTokens);
    let cost = spend.cost.expect("the cost last reported");
    assert_eq!((cost.amount, cost.currency.as_str()), (0.25, "USD"));
    assert_eq!(spend.usage, None);
    session.close();
}

fn a_cost_reported_between_turns_ends_the_next_turn() {
    let mut session = start("between-turns");
    session.prompt("first");
    assert_eq!(session.turn_end(), (StopReason::EndTurn, Spend::default()));
    assert!(matches!(session.update(), SessionUpdate::UsageUpdate(_)));
    session.prompt("second");
    let cost = session.turn_end().1.cost.expect("a cost");
    assert_eq!((cost.amount, cost.currency.as_str()), (3.0, "credits"));
    session.close();
}

fn a_tool_call_with_a_diff_and_its_update_arrive_as_updates() {
    let mut session = start("tool");
    session.prompt("edit it");
    let SessionUpdate::ToolCall(call) = session.update() else {
        panic!("a tool call");
    };
    assert_eq!(call.tool_call_id.to_string(), "call-1");
    assert_eq!(call.kind, ToolKind::Edit);
    assert_eq!(call.status, ToolCallStatus::Pending);
    let [ToolCallContent::Diff(diff)] = &call.content[..] else {
        panic!("one diff: {:?}", call.content);
    };
    assert!(diff.path.is_absolute() && diff.path.ends_with("a.txt"));
    assert_eq!(diff.old_text.as_deref(), Some("one"));
    assert_eq!(diff.new_text, "two");
    let SessionUpdate::ToolCallUpdate(update) = session.update() else {
        panic!("a tool call update");
    };
    assert_eq!(update.tool_call_id.to_string(), "call-1");
    assert_eq!(update.fields.status, Some(ToolCallStatus::Completed));
    assert_eq!(session.turn_end().0, StopReason::EndTurn);
    session.close();
}

fn permission_chooses(kind: PermissionOptionKind, option: &str) {
    let mut session = start_with("permission", choose(kind));
    session.prompt("remove it");
    let request = session.permission();
    assert_eq!(request.tool_call.tool_call_id.to_string(), "call-1");
    assert_eq!(request.options.len(), 2);
    // The fake agent echoes the option it was answered with.
    assert_eq!(session.text(), option);
    assert_eq!(session.turn_end().0, StopReason::EndTurn);
    session.close();
}

fn an_allowed_permission_selects_the_allow_option() {
    permission_chooses(PermissionOptionKind::AllowOnce, "yes");
}

fn a_denied_permission_selects_the_reject_option() {
    permission_chooses(PermissionOptionKind::RejectOnce, "no");
}

fn cancelling_while_a_permission_waits_answers_it_cancelled() {
    let kept: Arc<Mutex<Vec<PermissionReply>>> = Arc::default();
    let (asked, was_asked) = mpsc::channel();
    let policy = {
        let kept = kept.clone();
        Arc::new(
            move |_: &RequestPermissionRequest, reply: PermissionReply| {
                kept.lock().expect("the replies").push(reply);
                let _ = asked.send(());
            },
        )
    };
    let mut session = start_with("cancel", policy);
    session.prompt("remove it");
    session.permission();
    was_asked.recv_timeout(WAIT).expect("the policy asked");
    session.agent.cancel().expect("cancelled");
    // The late request reaches the events but not the policy.
    session.permission();
    assert_eq!(session.turn_end().0, StopReason::Cancelled);
    let replies = std::mem::take(&mut *kept.lock().expect("the replies"));
    assert_eq!(replies.len(), 1);
    for reply in replies {
        assert!(!reply.select("yes"), "already answered");
    }
    session.close();
}

fn another_protocol_version_is_refused_naming_both() {
    let folder = TempDir::new().expect("a folder");
    let mut agent = agent("version");
    let error = agent
        .start_session(folder.path(), never())
        .expect_err("refused");
    assert!(matches!(error, AgentError::Protocol(_)), "{error:?}");
    let message = error.to_string();
    assert!(message.contains("protocol version 2"), "{message}");
    assert!(message.contains("speaks version 1"), "{message}");
    assert!(agent.session_id().is_none());
    assert!(matches!(agent.prompt("hi"), Err(AgentError::NotStarted)));
}

fn a_malformed_line_ends_the_session_naming_its_number() {
    let mut session = start("malformed");
    session.prompt("go");
    assert_eq!(session.text(), "fine");
    let error = session.error();
    assert!(matches!(error, AgentError::Protocol(_)), "{error:?}");
    let message = error.to_string();
    assert!(message.contains("line 4"), "{message}");
    assert!(message.contains("not JSON-RPC"), "{message}");
    session.ended();
    // The refusal outlives the process: every call names the line again.
    let error = session.agent.prompt("more").expect_err("refused");
    assert!(matches!(&error, AgentError::Protocol(_)), "{error:?}");
    assert!(error.to_string().contains("line 4"), "{error}");
}

fn an_agent_that_dies_mid_turn_ends_with_its_status_and_stderr() {
    let mut session = start("dies");
    session.prompt("go");
    assert_eq!(session.text(), "working");
    let AgentError::Ended(end) = session.error() else {
        panic!("the error of an ended process");
    };
    assert_eq!(end.status.expect("a status").code(), Some(3));
    assert!(end.stderr_tail.contains("out of cheese"), "{end}");
    let end = session.ended();
    assert_eq!(end.status.expect("a status").code(), Some(3));
    assert!(end.stderr_tail.contains("out of cheese"), "{end}");
    let error = session.agent.prompt("more").expect_err("ended");
    assert!(error.to_string().contains("out of cheese"), "{error}");
    let error = session.agent.cancel().expect_err("ended");
    assert!(matches!(error, AgentError::Ended(_)), "{error:?}");
    session.agent.close().expect("closing an ended session");
}

fn file_and_terminal_requests_are_answered_method_not_found() {
    let mut session = start("client-methods");
    session.prompt("go");
    assert_eq!(session.turn_end().0, StopReason::EndTurn);
    session.close();
}

fn a_rejected_prompt_is_an_error_and_the_session_goes_on() {
    let mut session = start("rejects");
    session.prompt("first");
    let error = session.error();
    assert!(
        matches!(&error, AgentError::Rejected(agent) if agent.message == "no such luck"),
        "{error:?}"
    );
    session.prompt("second");
    assert_eq!(session.turn_end().0, StopReason::Refusal);
    session.close();
}

fn closing_during_a_turn_ends_the_session_without_an_error() {
    let mut session = start("silent");
    let folder = TempDir::new().expect("a folder");
    let again = session.agent.start_session(folder.path(), never());
    assert!(matches!(again, Err(AgentError::AlreadyStarted)));
    session.prompt("go");
    assert_eq!(session.text(), "thinking");
    assert!(matches!(
        session.agent.prompt("more"),
        Err(AgentError::TurnInProgress)
    ));
    session.agent.close().expect("closed");
    session.agent.close().expect("closed again");
    assert!(!session.ended().killed);
}

fn nothing_can_be_asked_before_the_session_starts() {
    let mut agent = AcpAgent::new(|| Command::new("gvade-no-such-program"));
    assert!(agent.session_id().is_none());
    assert!(matches!(agent.prompt("hi"), Err(AgentError::NotStarted)));
    assert!(matches!(agent.cancel(), Err(AgentError::NotStarted)));
    agent.close().expect("nothing to close");
}

fn a_folder_that_is_relative_or_missing_is_refused() {
    let error = agent("chunks")
        .start_session(Path::new("somewhere"), never())
        .expect_err("refused");
    assert!(
        matches!(&error, AgentError::RelativeFolder(folder) if folder == Path::new("somewhere")),
        "{error:?}"
    );
    assert!(error.to_string().contains("not absolute"), "{error}");
    let folder = TempDir::new().expect("a folder");
    let error = agent("chunks")
        .start_session(&folder.path().join("gone"), never())
        .expect_err("refused");
    assert!(matches!(error, AgentError::MissingFolder(_)), "{error:?}");
    assert!(error.to_string().contains("is not a folder"), "{error}");
}

fn a_program_that_does_not_exist_is_reported_as_not_found() {
    let folder = TempDir::new().expect("a folder");
    let mut agent = AcpAgent::new(|| Command::new("gvade-no-such-program"));
    let error = agent
        .start_session(folder.path(), never())
        .expect_err("no such program");
    assert!(
        error
            .to_string()
            .contains("`gvade-no-such-program` was not found"),
        "{error}"
    );
}

/// Done-when 8 of T8: an agent that starts in a mode of its own (Codex's default `agent`, Gemini's settings) says so
/// only in `session/new`; the client hands it on as a mode update, so the pane can warn of it with no update sent.
fn the_mode_session_new_gives_arrives_as_a_mode_update() {
    let session = start("start-mode");
    match session.update() {
        SessionUpdate::CurrentModeUpdate(update) => {
            assert_eq!(update.current_mode_id.0.as_ref(), "agent-full-access");
        }
        other => panic!("a mode update, not {other:?}"),
    }
    session.close();
}

/// Q-207, Q-209: an agent with a start mode is put in it with `session/set_mode` right after `session/new`, and the
/// pane hears of the mode as an update.
fn the_start_mode_is_set_after_session_new() {
    let folder = TempDir::new().expect("a folder");
    let mut agent = agent("set-mode").with_start_mode("read-only");
    let events = agent
        .start_session(folder.path(), never())
        .expect("a session");
    let session = Session {
        agent,
        events,
        _folder: folder,
    };
    match session.update() {
        SessionUpdate::CurrentModeUpdate(update) => {
            assert_eq!(update.current_mode_id.0.as_ref(), "read-only");
        }
        other => panic!("a mode update, not {other:?}"),
    }
    session.close();
}

/// An agent that refuses the start mode does not start: the error is the agent's own.
fn a_refused_start_mode_fails_the_start_with_the_agents_message() {
    let folder = TempDir::new().expect("a folder");
    let mut agent = agent("set-mode-refused").with_start_mode("read-only");
    match agent.start_session(folder.path(), never()) {
        Err(AgentError::Rejected(error)) => {
            assert_eq!(error.message, "mode read-only is not allowed here");
        }
        Err(other) => panic!("the agent's refusal, not {other}"),
        Ok(_) => panic!("a refused mode must fail the start"),
    }
    assert!(agent.session_id().is_none());
}

fn an_agent_that_does_not_read_leaves_the_prompt_waiting() {
    assert_eq!(agent("deaf").waiting_since(), None, "not started");
    let mut session = start("deaf");
    // The last line of the handshake may still count as being written for a moment.
    let deadline = Instant::now() + WAIT;
    while session.agent.waiting_since().is_some() {
        assert!(Instant::now() < deadline, "the handshake still waits");
        thread::sleep(Duration::from_millis(10));
    }
    let before = Instant::now();
    // Longer than a pipe holds.
    session.prompt(&"x".repeat(1 << 20));
    let since = session.agent.waiting_since().expect("the prompt waits");
    assert!(before <= since && since <= Instant::now());
    session.agent.close().expect("closed");
}
