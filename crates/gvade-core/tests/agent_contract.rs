//! The contract of the `Agent` trait, one sequence run over both adapters, each against its own fake agent: this
//! binary run again, its mode naming the adapter and the case (`claude:old`, `acp:malformed`).
#![cfg_attr(not(unix), allow(dead_code, unused_imports))]

mod harness;

use std::env;
use std::io::{self, BufRead};
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::time::Duration;

use gvade_core::agent::acp::RequestPermissionRequest;
use gvade_core::agent::claude::ClaudeAgent;
use gvade_core::agent::client::AcpAgent;
use gvade_core::agent::permission::{PermissionPolicy, PermissionReply};
use gvade_core::agent::{Agent, AgentError, AgentEvent};
use serde_json::{Value, json};
use tempfile::TempDir;

const WAIT: Duration = Duration::from_secs(20);

/// What both fake agents call their session.
const SESSION: &str = "contract-session";

fn main() {
    harness::main(
        fake_agent,
        tests![
            a_wrong_version_fails_start_session_naming_it,
            a_missing_version_fails_start_session_naming_it,
            the_session_id_is_none_until_the_agent_tells_it,
            after_a_malformed_line_every_call_returns_protocol_naming_the_line,
            both_adapters_give_their_desk_once_started,
            a_new_session_is_refused_while_one_is_open,
            a_version_that_never_comes_is_given_up_with_everything_it_started,
        ],
    );
}

/// The two adapters, each with what is its own.
#[derive(Clone, Copy, Debug)]
enum Kind {
    Claude,
    Acp,
}

const KINDS: [Kind; 2] = [Kind::Claude, Kind::Acp];

impl Kind {
    fn agent(self, case: &str) -> Box<dyn Agent> {
        let mode = format!("{}:{case}", self.name());
        match self {
            Self::Claude => Box::new(ClaudeAgent::with_command(move || {
                harness::fake_child(&mode)
            })),
            Self::Acp => Box::new(AcpAgent::new(move || harness::fake_child(&mode))),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Acp => "acp",
        }
    }

    /// Whether the agent tells its session id when the session starts, and not only after the first prompt.
    fn tells_its_id_at_start(self) -> bool {
        matches!(self, Self::Acp)
    }

    /// What the error of an agent of a version too old says.
    fn old(self) -> &'static [&'static str] {
        match self {
            Self::Claude => &["`claude` 2.1.336 is too old", "2.1.337 or newer"],
            Self::Acp => &["protocol version 2", "speaks version 1"],
        }
    }

    /// What the error of an agent that does not say its version says.
    fn missing(self) -> &'static [&'static str] {
        match self {
            Self::Claude => &["did not say its version", "2.1.337 or newer"],
            Self::Acp => &["`initialize`", "not valid"],
        }
    }

    /// The number of the malformed line among those the agent wrote.
    fn malformed_line(self) -> usize {
        match self {
            Self::Claude => 3,
            // Two replies of the handshake come first.
            Self::Acp => 4,
        }
    }
}

// The fake agents.

fn fake_agent(mode: &str) {
    let (kind, case) = mode.split_once(':').expect("a kind and a case");
    match kind {
        "claude" => fake_claude(case),
        _ => fake_acp(case),
    }
}

fn send(value: Value) {
    println!("{value}");
}

/// Reads the client's lines until it closes its end.
fn drain() {
    for line in io::stdin().lock().lines() {
        line.expect("a line");
    }
}

/// Keeps running a while after a malformed line, as an agent that is slow to exit does.
fn linger() {
    std::thread::sleep(Duration::from_secs(4));
}

fn fake_claude(case: &str) {
    if env::args().nth(1).as_deref() == Some("--version") || case.starts_with("sleeper:") {
        if let Some(pidfile) = case.strip_prefix("hung:") {
            // A shim: the real program is a process of its own, holding the same pipe open.
            let mut grandchild = harness::fake_child(&format!("claude:sleeper:{pidfile}"))
                .spawn()
                .expect("the grandchild");
            let _ = grandchild.wait();
            return;
        }
        if let Some(pidfile) = case.strip_prefix("sleeper:") {
            std::fs::write(pidfile, std::process::id().to_string()).expect("the pid");
            std::thread::sleep(Duration::from_secs(120));
            return;
        }
        match case {
            "old" => println!("2.1.336 (Claude Code)"),
            "missing" => {}
            _ => println!("2.1.337 (Claude Code)"),
        }
        return;
    }
    let mut input = io::stdin().lock().lines();
    input.next().expect("the prompt").expect("a line");
    send(json!({
        "type": "system", "subtype": "init",
        "session_id": SESSION, "claude_code_version": "2.1.337"
    }));
    send(json!({
        "type": "stream_event", "parent_tool_use_id": null,
        "event": {"type": "content_block_delta", "index": 0,
            "delta": {"type": "text_delta", "text": "hello"}}
    }));
    if case == "malformed" {
        println!("this is not JSON");
        linger();
    }
    drain();
}

fn fake_acp(case: &str) {
    let mut input = io::stdin().lock().lines();
    let mut read = || -> Value {
        let line = input.next().expect("a message").expect("a line");
        serde_json::from_str(&line).expect("JSON from the client")
    };
    let initialize = read();
    match case {
        "old" => {
            send(
                json!({"jsonrpc": "2.0", "id": initialize["id"], "result": {"protocolVersion": 2}}),
            );
            return drain();
        }
        "missing" => {
            send(json!({"jsonrpc": "2.0", "id": initialize["id"], "result": {}}));
            return drain();
        }
        _ => {
            send(
                json!({"jsonrpc": "2.0", "id": initialize["id"], "result": {"protocolVersion": 1}}),
            );
        }
    }
    let new = read();
    send(json!({"jsonrpc": "2.0", "id": new["id"], "result": {"sessionId": SESSION}}));
    read();
    send(json!({
        "jsonrpc": "2.0", "method": "session/update",
        "params": {"sessionId": SESSION, "update": {
            "sessionUpdate": "agent_message_chunk",
            "content": {"type": "text", "text": "hello"}
        }}
    }));
    if case == "malformed" {
        println!("this is not JSON-RPC");
        linger();
    }
    drain();
}

// The caller's side.

fn never() -> Arc<dyn PermissionPolicy> {
    Arc::new(|_: &RequestPermissionRequest, _: PermissionReply| {})
}

fn start(
    kind: Kind,
    case: &str,
    folder: &Path,
) -> (Box<dyn Agent>, Result<Receiver<AgentEvent>, AgentError>) {
    let mut agent = kind.agent(case);
    let started = agent.start_session(folder, never());
    (agent, started)
}

/// The message of a `Protocol` error, which is the only kind these cases end with.
fn protocol(kind: Kind, error: AgentError) -> String {
    match error {
        AgentError::Protocol(message) => message,
        other => panic!("{}: a Protocol error, not {other:?}", kind.name()),
    }
}

fn next(events: &Receiver<AgentEvent>) -> AgentEvent {
    events.recv_timeout(WAIT).expect("an event from the agent")
}

// The cases.

fn refused_at_start(kind: Kind, case: &str, said: &[&str]) {
    let folder = TempDir::new().expect("a folder");
    let (mut agent, started) = start(kind, case, folder.path());
    let error = started.expect_err("the version is refused");
    let message = protocol(kind, error);
    for part in said {
        assert!(message.contains(part), "{}: {message}", kind.name());
    }
    assert!(agent.session_id().is_none(), "{}", kind.name());
    // Nothing is left open: the agent has no session.
    for error in [agent.prompt("hi"), agent.cancel()] {
        assert!(
            matches!(error, Err(AgentError::NotStarted)),
            "{}: {error:?}",
            kind.name()
        );
    }
}

fn a_wrong_version_fails_start_session_naming_it() {
    for kind in KINDS {
        refused_at_start(kind, "old", kind.old());
    }
}

fn a_missing_version_fails_start_session_naming_it() {
    for kind in KINDS {
        refused_at_start(kind, "missing", kind.missing());
    }
}

fn the_session_id_is_none_until_the_agent_tells_it() {
    for kind in KINDS {
        let folder = TempDir::new().expect("a folder");
        let (mut agent, started) = start(kind, "fine", folder.path());
        let events = started.expect("started");
        let told = agent.session_id();
        if kind.tells_its_id_at_start() {
            assert_eq!(told.expect("an id").to_string(), SESSION, "{kind:?}");
        } else {
            assert!(told.is_none(), "{kind:?}: {told:?}");
        }
        agent.prompt("hi").expect("the prompt");
        assert!(matches!(next(&events), AgentEvent::Update(_)), "{kind:?}");
        assert_eq!(
            agent.session_id().expect("an id").to_string(),
            SESSION,
            "{kind:?}"
        );
        agent.close().expect("closed");
    }
}

fn both_adapters_give_their_desk_once_started() {
    for kind in KINDS {
        let folder = TempDir::new().expect("a folder");
        let agent = kind.agent("fine");
        assert!(agent.permission_desk().is_none(), "{kind:?} before");
        let (mut agent, started) = start(kind, "fine", folder.path());
        started.expect("started");
        let desk = agent.permission_desk().expect("a desk after start");
        assert_eq!(desk.pending(), 0, "{kind:?}");
        agent.close().expect("closed");
    }
}

fn after_a_malformed_line_every_call_returns_protocol_naming_the_line() {
    for kind in KINDS {
        let folder = TempDir::new().expect("a folder");
        let (mut agent, started) = start(kind, "malformed", folder.path());
        let events = started.expect("started");
        agent.prompt("hi").expect("the prompt");
        // The error comes with the line, well before the process is gone (it lingers for 4 seconds).
        let error = loop {
            let event = events
                .recv_timeout(Duration::from_secs(1))
                .expect("the error, before the process has ended");
            if let AgentEvent::Error(error) = event {
                break error;
            }
        };
        let line = format!("line {} ", kind.malformed_line());
        let first = protocol(kind, error);
        assert!(first.contains(&line), "{kind:?}: {first}");
        // At once, while the fake agent is still running: it lingers before it exits.
        for error in [agent.prompt("more"), agent.cancel()] {
            let message = protocol(kind, error.expect_err("the session is refused"));
            assert_eq!(message, first, "{kind:?}");
        }
        // Once the process is gone, which is the last event, nothing changes.
        while !matches!(next(&events), AgentEvent::Ended(_)) {}
        for error in [agent.prompt("more"), agent.cancel()] {
            let message = protocol(kind, error.expect_err("the session is over"));
            assert_eq!(message, first, "{kind:?}");
        }
        assert!(agent.close().is_ok(), "{kind:?}");
    }
}

fn a_new_session_is_refused_while_one_is_open() {
    for kind in KINDS {
        let folder = TempDir::new().expect("a folder");
        let (mut agent, started) = start(kind, "fine", folder.path());
        let _events = started.expect("started");
        let error = agent.start_session(folder.path(), never());
        assert!(
            matches!(error, Err(AgentError::AlreadyStarted)),
            "{kind:?}: {error:?}"
        );
        agent.close().expect("closed");
    }
}

/// Whether the process `pid` is running (a zombie is not).
#[cfg(unix)]
fn running(pid: &str) -> bool {
    match std::fs::read_to_string(format!("/proc/{pid}/stat")) {
        Ok(stat) => !stat
            .rsplit(')')
            .next()
            .unwrap_or("")
            .trim_start()
            .starts_with('Z'),
        Err(_) => false,
    }
}

#[cfg(unix)]
fn a_version_that_never_comes_is_given_up_with_everything_it_started() {
    let folder = TempDir::new().expect("a folder");
    let pidfile = folder.path().join("pid");
    let mut agent = Kind::Claude.agent(&format!("hung:{}", pidfile.display()));
    let began = std::time::Instant::now();
    let error = agent
        .start_session(folder.path(), never())
        .expect_err("no version, no session");
    let message = protocol(Kind::Claude, error);
    assert!(message.contains("did not answer `--version`"), "{message}");
    assert!(
        began.elapsed() < Duration::from_secs(30),
        "it waited for the pipe"
    );
    let pid = std::fs::read_to_string(&pidfile).expect("the grandchild ran");
    // The group is killed, not only its leader.
    let mut waited = 0;
    while running(&pid) && waited < 50 {
        std::thread::sleep(Duration::from_millis(100));
        waited += 1;
    }
    assert!(!running(&pid), "the grandchild {pid} is still running");
}

#[cfg(not(unix))]
fn a_version_that_never_comes_is_given_up_with_everything_it_started() {}
