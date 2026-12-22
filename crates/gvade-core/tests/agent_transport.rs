//! The child process and JSON-RPC layers against a fake child: this binary run again.
#![cfg_attr(not(unix), allow(dead_code, unused_imports))]

mod harness;

use std::env;
use std::fs;
use std::io::{self, BufRead, Read};
use std::process::{self, Command};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

use gvade_core::agent::acp::{Error as AcpError, Notification, Request};
use gvade_core::agent::jsonrpc::{RpcConnection, RpcEnd, RpcError, RpcHandler, RpcPeer};
use gvade_core::agent::process::{
    CLOSE_GRACE, ChildProcess, LineHandler, ProcessEnd, ProcessInput, STDERR_TAIL_BYTES,
};
use gvade_core::agent::{AgentError, AgentEvent};
use serde_json::{Value, json};

const WAIT: Duration = Duration::from_secs(20);

fn main() {
    let tests: &[(&str, fn())] = tests![
        lines_travel_both_ways_and_the_end_carries_the_exit_status,
        a_line_with_a_newline_inside_is_refused,
        the_stderr_tail_keeps_the_last_lines_within_4_kib,
        closing_closes_stdin_and_lets_the_child_exit_by_itself,
        closing_kills_a_child_that_ignores_the_end_of_its_input,
        closing_ends_a_child_while_a_write_to_it_is_blocked,
        a_write_to_a_child_that_does_not_read_returns_at_once,
        lines_reach_the_child_in_the_order_of_the_calls,
        lines_queued_before_the_close_reach_the_child,
        a_line_after_the_close_was_requested_is_refused,
        waiting_since_follows_the_oldest_unwritten_line,
        dropping_a_child_frees_a_write_to_it_that_is_stuck,
        the_end_arrives_when_a_grandchild_keeps_the_pipes_open,
        a_program_that_does_not_exist_is_not_spawned,
        a_write_to_a_child_that_leaves_is_told_in_its_end,
        an_end_with_no_failed_write_says_none,
        a_call_gets_the_response_with_its_id,
        responses_in_another_order_reach_their_own_requests,
        an_error_response_is_the_agent_error,
        notifications_arrive_before_the_response_that_follows_them,
        a_request_of_the_child_is_answered,
        a_line_that_is_not_json_ends_the_session_naming_its_number,
        json_that_is_not_json_rpc_ends_the_session_naming_its_number,
        a_child_that_dies_fails_the_pending_call_with_its_status_and_stderr,
        a_request_after_the_end_fails_at_once,
        a_call_without_an_answer_times_out,
    ];
    // Only Unix adds to the list.
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut tests = tests.to_vec();
    #[cfg(unix)]
    tests.extend_from_slice(tests![
        closing_kills_the_grandchildren_with_the_child,
        a_failed_write_ends_the_process_and_refuses_later_lines,
        a_write_stuck_on_a_left_behind_process_is_freed,
        a_holder_out_of_reach_leaves_nothing_waiting_after_the_end,
    ]);
    harness::main(fake_child, &tests);
}

// The fake child.

fn send(value: Value) {
    println!("{value}");
}

fn read_lines() -> impl Iterator<Item = String> {
    io::stdin().lock().lines().map(|line| line.expect("a line"))
}

fn fake_child(mode: &str) {
    match mode {
        "echo" => {
            for line in read_lines() {
                println!("{line}");
            }
            eprintln!("input closed");
            process::exit(7);
        }
        "noisy" => {
            for number in 0..2000 {
                eprintln!("log line {number:05}");
            }
            eprintln!("the last words");
        }
        "hang" => thread::sleep(Duration::from_secs(60)),
        "orphan" => orphan(),
        "leave" => {
            thread::sleep(Duration::from_millis(200));
            process::exit(3);
        }
        "linger" => thread::sleep(Duration::from_secs(8)),
        "family" => family(),
        "late" => {
            thread::sleep(Duration::from_millis(500));
            for line in read_lines() {
                println!("{line}");
            }
        }
        "heir" => heir(harness::fake_child("hang")),
        #[cfg(unix)]
        "escaper" => {
            // In a group of its own, where the kill of its parent's group does not reach it.
            let mut grandchild = harness::fake_child("hang");
            std::os::unix::process::CommandExt::process_group(&mut grandchild, 0);
            heir(grandchild);
        }
        "rpc" => rpc_child(),
        "not-json" => {
            send(json!({"jsonrpc": "2.0", "method": "hello"}));
            eprintln!("{{ stderr is only a log");
            send(json!({"jsonrpc": "2.0", "method": "hello"}));
            println!("Welcome to the agent!");
            send(json!({"jsonrpc": "2.0", "method": "too late"}));
            read_lines().for_each(drop);
        }
        "not-rpc" => {
            println!("{{\"hello\": 1}}");
            read_lines().for_each(drop);
        }
        "die" => {
            read_lines().next();
            eprintln!("fatal: out of cheese");
            process::exit(3);
        }
        other => panic!("unknown fake child `{other}`"),
    }
}

#[expect(
    clippy::zombie_processes,
    reason = "the grandchild must outlive its parent"
)]
fn orphan() {
    harness::fake_child("linger").spawn().expect("a grandchild");
    println!("parent done");
}

/// Starts a child of its own, says its process id and ignores the end of its input.
#[expect(
    clippy::zombie_processes,
    reason = "the grandchild must be running when its parent is killed"
)]
fn family() {
    let grandchild = harness::fake_child("hang").spawn().expect("a grandchild");
    println!("{}", grandchild.id());
    thread::sleep(Duration::from_secs(60));
}

/// Leaves a child that holds its stdin without reading it, and exits once something arrives there.
#[expect(
    clippy::zombie_processes,
    reason = "the grandchild must outlive its parent"
)]
fn heir(mut grandchild: Command) {
    let grandchild = grandchild.spawn().expect("a grandchild");
    println!("{}", grandchild.id());
    let mut first = [0; 1];
    io::stdin().read_exact(&mut first).expect("a byte");
}

fn rpc_child() {
    let mut lines = read_lines();
    let mut held = Vec::new();
    while let Some(line) = lines.next() {
        let message: Value = serde_json::from_str(&line).expect("JSON from the client");
        assert_eq!(message["jsonrpc"], "2.0");
        let id = message["id"].clone();
        match message["method"].as_str().expect("a method") {
            "echo" => send(json!({"jsonrpc": "2.0", "id": id, "result": message["params"]})),
            "fail" => send(json!({
                "jsonrpc": "2.0", "id": id,
                "error": {"code": -32000, "message": "no such luck"}
            })),
            "hold" => {
                held.push((id, message["params"].clone()));
                if held.len() == 2 {
                    for (id, params) in held.drain(..).rev() {
                        send(json!({"jsonrpc": "2.0", "id": id, "result": params}));
                    }
                }
            }
            "stream" => {
                for part in 0..3 {
                    send(json!({"jsonrpc": "2.0", "method": "part", "params": {"n": part}}));
                }
                send(json!({"jsonrpc": "2.0", "id": id, "result": "done"}));
            }
            "ask" => {
                send(json!({"jsonrpc": "2.0", "id": "q-1", "method": message["params"]["method"]}));
                let reply: Value = serde_json::from_str(&lines.next().expect("a reply"))
                    .expect("JSON from the client");
                send(json!({"jsonrpc": "2.0", "id": id, "result": reply}));
            }
            "silence" => {}
            "tell" => {
                send(json!({"jsonrpc": "2.0", "method": "told", "params": message["params"]}))
            }
            other => panic!("unknown method `{other}`"),
        }
    }
}

// Helpers.

#[derive(Debug)]
enum Seen {
    Line(usize, String),
    Ended(ProcessEnd),
}

struct Lines(Sender<Seen>);

impl LineHandler for Lines {
    fn line(&mut self, number: usize, line: &[u8], _input: &ProcessInput) {
        let line = String::from_utf8_lossy(line).into_owned();
        let _ = self.0.send(Seen::Line(number, line));
    }

    fn ended(self: Box<Self>, end: ProcessEnd) {
        let _ = self.0.send(Seen::Ended(end));
    }
}

fn lines(command: Command) -> (ChildProcess, Receiver<Seen>) {
    let (sender, receiver) = mpsc::channel();
    let child = ChildProcess::spawn(command, Lines(sender)).expect("a child");
    (child, receiver)
}

fn next(seen: &Receiver<Seen>) -> Seen {
    seen.recv_timeout(WAIT).expect("something from the child")
}

fn end_of(seen: &Receiver<Seen>) -> ProcessEnd {
    loop {
        if let Seen::Ended(end) = next(seen) {
            return end;
        }
    }
}

#[derive(Debug)]
enum Heard {
    Notification(String, Option<Value>),
    Response(Result<Value, String>),
    Ended(RpcEnd),
}

/// Records notifications and the end; answers `client/greet` and refuses every other request.
struct Recorder(Sender<Heard>);

impl RpcHandler for Recorder {
    fn request(&mut self, peer: &RpcPeer, request: Request<Value>) {
        let outcome = match &*request.method {
            "client/greet" => Ok(json!("hello")),
            _ => Err(AcpError::method_not_found()),
        };
        peer.respond(request.id, outcome).expect("a written reply");
    }

    fn notification(&mut self, _peer: &RpcPeer, notification: Notification<Value>) {
        let _ = self.0.send(Heard::Notification(
            notification.method.to_string(),
            notification.params,
        ));
    }

    fn ended(self: Box<Self>, end: RpcEnd) {
        let _ = self.0.send(Heard::Ended(end));
    }
}

fn rpc(mode: &str) -> (RpcConnection, Sender<Heard>, Receiver<Heard>) {
    let (sender, receiver) = mpsc::channel();
    let connection =
        RpcConnection::spawn(harness::fake_child(mode), Recorder(sender.clone())).expect("a child");
    (connection, sender, receiver)
}

fn heard(receiver: &Receiver<Heard>) -> Heard {
    receiver
        .recv_timeout(WAIT)
        .expect("something from the child")
}

fn rpc_end(receiver: &Receiver<Heard>) -> RpcEnd {
    loop {
        if let Heard::Ended(end) = heard(receiver) {
            return end;
        }
    }
}

fn forward(sender: Sender<Heard>) -> impl FnOnce(Result<Value, RpcError>) + Send + 'static {
    move |response| {
        let _ = sender.send(Heard::Response(response.map_err(|error| error.to_string())));
    }
}

// The child process layer.

fn lines_travel_both_ways_and_the_end_carries_the_exit_status() {
    let (child, seen) = lines(harness::fake_child("echo"));
    let input = child.input();
    input.write_line(r#"{"a":"ñ 日本"}"#).expect("written");
    input.write_line("not json at all").expect("written");
    assert!(matches!(next(&seen), Seen::Line(1, line) if line == r#"{"a":"ñ 日本"}"#));
    assert!(matches!(next(&seen), Seen::Line(2, line) if line == "not json at all"));
    let end = child.close();
    assert_eq!(end.status.expect("a status").code(), Some(7));
    assert!(!end.killed);
    assert_eq!(end.stderr_tail.trim_end(), "input closed");
    assert_eq!(end_of(&seen).stderr_tail, end.stderr_tail);
}

fn a_line_with_a_newline_inside_is_refused() {
    let (child, _seen) = lines(harness::fake_child("echo"));
    let error = child.input().write_line("one\ntwo").expect_err("refused");
    assert!(error.to_string().contains("newline"), "{error}");
    child.close();
}

fn the_stderr_tail_keeps_the_last_lines_within_4_kib() {
    let (_child, seen) = lines(harness::fake_child("noisy"));
    let tail = end_of(&seen).stderr_tail;
    assert!(tail.len() <= STDERR_TAIL_BYTES, "{} bytes", tail.len());
    assert!(tail.len() > STDERR_TAIL_BYTES - 100, "{} bytes", tail.len());
    assert!(tail.trim_end().ends_with("the last words"));
    assert!(
        tail.starts_with("log line "),
        "a whole first line: {tail:.30}"
    );
}

fn closing_closes_stdin_and_lets_the_child_exit_by_itself() {
    let (child, _seen) = lines(harness::fake_child("echo"));
    let started = Instant::now();
    let end = child.close();
    assert!(!end.killed);
    assert!(started.elapsed() < CLOSE_GRACE);
    let error = child.input().write_line("more").expect_err("closed");
    assert!(error.to_string().contains("closed"), "{error}");
}

fn closing_kills_a_child_that_ignores_the_end_of_its_input() {
    assert_eq!(CLOSE_GRACE, Duration::from_secs(5));
    let (child, _seen) = lines(harness::fake_child("hang"));
    let started = Instant::now();
    let end = child.close();
    assert!(end.killed);
    assert!(started.elapsed() >= CLOSE_GRACE);
    assert!(started.elapsed() < WAIT);
}

/// Far more than a pipe holds.
fn huge_line() -> String {
    "x".repeat(4 << 20)
}

fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + WAIT;
    while !done() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        thread::sleep(Duration::from_millis(10));
    }
}

fn closing_ends_a_child_while_a_write_to_it_is_blocked() {
    let (child, _seen) = lines(harness::fake_child("hang"));
    let input = child.input();
    input.write_line(&"x".repeat(16 << 20)).expect("queued");
    let started = Instant::now();
    assert!(child.close().killed);
    assert!(started.elapsed() < WAIT);
    assert_eq!(input.waiting_since(), None, "the write was not cut");
}

fn a_write_to_a_child_that_does_not_read_returns_at_once() {
    let (child, _seen) = lines(harness::fake_child("linger"));
    let started = Instant::now();
    child.input().write_line(&huge_line()).expect("queued");
    child.input().write_line("and another").expect("queued");
    assert!(started.elapsed() < Duration::from_secs(2));
    child.close();
}

fn lines_reach_the_child_in_the_order_of_the_calls() {
    let (child, seen) = lines(harness::fake_child("echo"));
    let input = child.input();
    let sent: Vec<String> = (0..500)
        .map(|number| format!("{number} {}", "y".repeat(number % 7 * 1000)))
        .collect();
    let writers = [input.clone(), child.input()];
    for (number, line) in sent.iter().enumerate() {
        writers[number % 2].write_line(line).expect("queued");
    }
    for (index, expected) in sent.iter().enumerate() {
        assert!(matches!(next(&seen), Seen::Line(n, line) if n == index + 1 && line == *expected));
    }
    child.close();
}

fn lines_queued_before_the_close_reach_the_child() {
    let (child, seen) = lines(harness::fake_child("late"));
    let input = child.input();
    let sent = [huge_line(), "second".to_owned(), "last".to_owned()];
    for line in &sent {
        input.write_line(line).expect("queued");
    }
    let end = child.close();
    assert!(!end.killed, "{end}");
    for expected in &sent {
        let Seen::Line(_, line) = next(&seen) else {
            panic!("a line was lost");
        };
        assert!(line == *expected, "{} bytes", line.len());
    }
}

fn a_line_after_the_close_was_requested_is_refused() {
    let (child, _seen) = lines(harness::fake_child("late"));
    let input = child.input();
    input.write_line(&huge_line()).expect("queued");
    input.request_close();
    let error = input.write_line("more").expect_err("refused");
    assert_eq!(error.kind(), io::ErrorKind::BrokenPipe);
    assert!(error.to_string().contains("closed"), "{error}");
    child.close();
}

fn waiting_since_follows_the_oldest_unwritten_line() {
    // A child that never reads: the first line stays stuck for as long as the assertions take.
    let (child, _seen) = lines(harness::fake_child("hang"));
    let input = child.input();
    assert_eq!(input.waiting_since(), None);
    let before = Instant::now();
    input.write_line(&huge_line()).expect("queued");
    let after = Instant::now();
    let since = input.waiting_since().expect("a line waits");
    assert!(before <= since && since <= after);
    input.write_line("second").expect("queued");
    assert_eq!(input.waiting_since(), Some(since));
    child.close();

    let (child, _seen) = lines(harness::fake_child("echo"));
    let input = child.input();
    input.write_line(&huge_line()).expect("queued");
    wait_until("the line to be written", || input.waiting_since().is_none());
    child.close();
}

fn dropping_a_child_frees_a_write_to_it_that_is_stuck() {
    let (child, seen) = lines(harness::fake_child("hang"));
    let input = child.input();
    input.write_line(&huge_line()).expect("queued");
    drop(child);
    assert!(end_of(&seen).killed);
    assert_eq!(input.waiting_since(), None);
}

#[cfg(unix)]
fn a_failed_write_ends_the_process_and_refuses_later_lines() {
    // The child closes its stdin only once the flag exists, so that both lines are queued before the failure.
    let flag = env::temp_dir().join(format!("gvade-close-stdin-{}", process::id()));
    let _ = fs::remove_file(&flag);
    let mut command = Command::new("/bin/sh");
    let script =
        r#"echo ready; while [ ! -e "$1" ]; do sleep 0.02; done; exec 0<&-; exec sleep 60"#;
    command.args(["-c", script, "sh"]).arg(&flag);
    let (child, seen) = lines(command);
    assert!(matches!(next(&seen), Seen::Line(1, line) if line == "ready"));
    let input = child.input();
    input.write_line(&huge_line()).expect("queued");
    input.write_line("left behind").expect("queued");
    fs::write(&flag, "").expect("the flag");
    let end = end_of(&seen);
    fs::remove_file(&flag).expect("the flag removed");
    assert!(end.killed);
    assert_eq!(input.waiting_since(), None, "the queued line was kept");
    let error = input.write_line("more").expect_err("refused");
    assert_eq!(error.kind(), io::ErrorKind::BrokenPipe);
    assert!(error.to_string().contains("failed write"), "{error}");
}

#[cfg(unix)]
fn a_write_stuck_on_a_left_behind_process_is_freed() {
    let (child, seen) = lines(harness::fake_child("heir"));
    let Seen::Line(1, line) = next(&seen) else {
        panic!("the id of the grandchild");
    };
    let grandchild: u32 = line.parse().expect("a process id");
    let input = child.input();
    input.write_line(&huge_line()).expect("queued");
    let end = end_of(&seen);
    assert!(!end.killed, "{end}");
    assert_eq!(input.waiting_since(), None, "the writer is still stuck");
    wait_until("the grandchild to end", || !running(grandchild));
}

/// Kills the process when dropped, so that a failing test leaves none behind.
#[cfg(unix)]
struct KillOnDrop(u32);

#[cfg(unix)]
impl Drop for KillOnDrop {
    fn drop(&mut self) {
        let _ = Command::new("/bin/sh")
            .args(["-c", r#"kill -s KILL "$1""#, "sh", &self.0.to_string()])
            .status();
    }
}

#[cfg(unix)]
fn a_holder_out_of_reach_leaves_nothing_waiting_after_the_end() {
    let (child, seen) = lines(harness::fake_child("escaper"));
    let Seen::Line(1, line) = next(&seen) else {
        panic!("the id of the grandchild");
    };
    let grandchild = KillOnDrop(line.parse().expect("a process id"));
    let input = child.input();
    input.write_line(&huge_line()).expect("queued");
    input.write_line("never delivered").expect("queued");
    let end = end_of(&seen);
    assert!(running(grandchild.0), "the grandchild was within reach");
    assert_eq!(
        end.write_failed.as_deref(),
        Some("a process it left behind holds its input"),
        "{end}"
    );
    assert_eq!(input.waiting_since(), None);
    let error = input.write_line("more").expect_err("refused");
    assert_eq!(error.kind(), io::ErrorKind::BrokenPipe);
}

fn a_write_to_a_child_that_leaves_is_told_in_its_end() {
    // The line fills the pipe, so it is still being written, and another queued, when the child exits.
    let (child, seen) = lines(harness::fake_child("leave"));
    let input = child.input();
    input.write_line(&huge_line()).expect("queued");
    input.write_line("left behind").expect("queued");
    let end = end_of(&seen);
    let why = end.write_failed.as_deref().expect("a failed write");
    let refused = input.write_line("more").expect_err("refused").to_string();
    assert_eq!(
        refused,
        format!("the input of the process is closed after a failed write: {why}")
    );
    assert!(
        end.to_string()
            .contains(&format!("writing to it failed: {why}")),
        "{end}"
    );
}

fn an_end_with_no_failed_write_says_none() {
    // One that exits by itself with nothing to write, and one closed after reading all it was sent.
    let (_child, seen) = lines(harness::fake_child("noisy"));
    let end = end_of(&seen);
    assert_eq!(end.write_failed, None, "{end}");
    assert!(!end.to_string().contains("writing to it failed"), "{end}");

    let (child, _seen) = lines(harness::fake_child("echo"));
    child.input().write_line("hello").expect("queued");
    assert_eq!(child.close().write_failed, None);
}

fn the_end_arrives_when_a_grandchild_keeps_the_pipes_open() {
    let started = Instant::now();
    let (_child, seen) = lines(harness::fake_child("orphan"));
    assert!(matches!(next(&seen), Seen::Line(1, line) if line == "parent done"));
    let end = end_of(&seen);
    assert_eq!(end.status.expect("a status").code(), Some(0));
    assert!(started.elapsed() < Duration::from_secs(7));
}

/// Whether the process `pid` is still running: neither gone nor only waiting to be reaped.
#[cfg(unix)]
fn running(pid: u32) -> bool {
    let output = Command::new("ps")
        .args(["-o", "stat=", "-p", &pid.to_string()])
        .output()
        .expect("ps");
    let state = String::from_utf8_lossy(&output.stdout);
    !state.trim().is_empty() && !state.trim().starts_with('Z')
}

#[cfg(unix)]
fn closing_kills_the_grandchildren_with_the_child() {
    use std::os::unix::process::ExitStatusExt;

    let (child, seen) = lines(harness::fake_child("family"));
    let Seen::Line(1, line) = next(&seen) else {
        panic!("the id of the grandchild");
    };
    let grandchild: u32 = line.parse().expect("a process id");
    assert!(running(grandchild), "the grandchild never ran");
    let end = child.close();
    assert!(end.killed);
    assert_eq!(end.status.expect("a status").signal(), Some(9), "{end}");
    let deadline = Instant::now() + Duration::from_secs(5);
    while running(grandchild) {
        assert!(
            Instant::now() < deadline,
            "the grandchild {grandchild} outlived the kill of its parent"
        );
        thread::sleep(Duration::from_millis(20));
    }
}

fn a_program_that_does_not_exist_is_not_spawned() {
    let program = "gvade-no-such-program";
    let (sender, _seen) = mpsc::channel();
    let source = ChildProcess::spawn(Command::new(program), Lines(sender))
        .map(drop)
        .expect_err("no such program");
    let message = AgentError::launch(program, source).to_string();
    assert!(
        message.contains("`gvade-no-such-program` was not found"),
        "{message}"
    );
}

// The JSON-RPC layer.

fn a_call_gets_the_response_with_its_id() {
    let (connection, _, _receiver) = rpc("rpc");
    for number in [1, 2] {
        let result = connection
            .peer()
            .call("echo", &json!({"number": number}), WAIT)
            .expect("a result");
        assert_eq!(result, json!({"number": number}));
    }
    assert!(!connection.close().killed);
}

fn responses_in_another_order_reach_their_own_requests() {
    let (connection, sender, receiver) = rpc("rpc");
    for name in ["first", "second"] {
        let sender = sender.clone();
        connection
            .peer()
            .send_request("hold", &json!(name), move |response| {
                let response = response
                    .map(|value| json!([name, value]))
                    .map_err(|error| error.to_string());
                let _ = sender.send(Heard::Response(response));
            });
    }
    for expected in ["second", "first"] {
        let Heard::Response(Ok(value)) = heard(&receiver) else {
            panic!("a response");
        };
        assert_eq!(value, json!([expected, expected]));
    }
}

fn an_error_response_is_the_agent_error() {
    let (connection, _, _receiver) = rpc("rpc");
    let error = connection
        .peer()
        .call("fail", &Value::Null, WAIT)
        .expect_err("an error");
    assert!(
        matches!(&error, RpcError::Agent(agent) if agent.message == "no such luck"),
        "{error}"
    );
}

fn notifications_arrive_before_the_response_that_follows_them() {
    let (connection, sender, receiver) = rpc("rpc");
    connection
        .peer()
        .send_request("stream", &Value::Null, forward(sender));
    for part in 0..3 {
        let Heard::Notification(method, params) = heard(&receiver) else {
            panic!("a notification");
        };
        assert_eq!(
            (method.as_str(), params),
            ("part", Some(json!({"n": part})))
        );
    }
    assert!(matches!(heard(&receiver), Heard::Response(Ok(value)) if value == "done"));
    connection
        .peer()
        .notify("tell", &json!({"x": 1}))
        .expect("written");
    assert!(matches!(
        heard(&receiver),
        Heard::Notification(method, Some(params)) if method == "told" && params == json!({"x": 1})
    ));
}

fn a_request_of_the_child_is_answered() {
    let (connection, _, _receiver) = rpc("rpc");
    let reply = connection
        .peer()
        .call("ask", &json!({"method": "client/greet"}), WAIT)
        .expect("a result");
    assert_eq!(
        reply,
        json!({"jsonrpc": "2.0", "id": "q-1", "result": "hello"})
    );
    let reply = connection
        .peer()
        .call("ask", &json!({"method": "fs/read_text_file"}), WAIT)
        .expect("a result");
    assert_eq!(reply["error"]["code"], -32601);
    assert_eq!(reply["id"], "q-1");
}

fn a_line_that_is_not_json_ends_the_session_naming_its_number() {
    let (_connection, _, receiver) = rpc("not-json");
    for _ in 0..2 {
        assert!(matches!(heard(&receiver), Heard::Notification(method, _) if method == "hello"));
    }
    let Heard::Ended(end) = heard(&receiver) else {
        panic!("nothing is read after the malformed line");
    };
    let malformed = end.malformed.clone().expect("a malformed line");
    assert_eq!(malformed.line, 3);
    assert!(malformed.reason.contains("invalid JSON"), "{malformed}");
    assert!(end.process.stderr_tail.contains("stderr is only a log"));
    let message = AgentError::from(RpcError::Ended(Box::new(end))).to_string();
    assert!(message.contains("line 3"), "{message}");
    assert!(message.contains("not JSON-RPC"), "{message}");
}

fn json_that_is_not_json_rpc_ends_the_session_naming_its_number() {
    let (connection, _, receiver) = rpc("not-rpc");
    let end = rpc_end(&receiver);
    let malformed = end.malformed.expect("a malformed line");
    assert_eq!(malformed.line, 1);
    assert!(malformed.reason.contains("jsonrpc"), "{malformed}");
    let error = connection
        .peer()
        .call("echo", &Value::Null, WAIT)
        .expect_err("ended");
    assert!(error.to_string().contains("line 1"), "{error}");
}

fn a_child_that_dies_fails_the_pending_call_with_its_status_and_stderr() {
    let (connection, _, receiver) = rpc("die");
    let error = connection
        .peer()
        .call("echo", &Value::Null, WAIT)
        .expect_err("the child died");
    let RpcError::Ended(end) = &error else {
        panic!("{error}");
    };
    assert!(end.malformed.is_none());
    assert_eq!(end.process.status.expect("a status").code(), Some(3));
    assert!(error.to_string().contains("out of cheese"), "{error}");
    let event = AgentEvent::Ended(rpc_end(&receiver).process);
    assert!(matches!(event, AgentEvent::Ended(end) if end.stderr_tail.contains("cheese")));
}

fn a_request_after_the_end_fails_at_once() {
    let (connection, sender, receiver) = rpc("rpc");
    connection.close();
    rpc_end(&receiver);
    connection
        .peer()
        .send_request("echo", &Value::Null, forward(sender));
    let Ok(Heard::Response(Err(message))) = receiver.try_recv() else {
        panic!("answered before returning");
    };
    assert!(message.contains("the agent process ended"), "{message}");
}

fn a_call_without_an_answer_times_out() {
    let (connection, _, _receiver) = rpc("rpc");
    let error = connection
        .peer()
        .call("silence", &Value::Null, Duration::from_millis(200))
        .expect_err("no answer");
    assert!(
        matches!(&error, RpcError::TimedOut { method } if method == "silence"),
        "{error}"
    );
}
