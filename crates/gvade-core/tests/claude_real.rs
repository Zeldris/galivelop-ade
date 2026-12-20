//! The installed `claude` on a trivial prompt (done-when 16 of T6). The person runs it, as it needs their login and
//! spends: `bash tools/cargo.sh test -p gvade-core -- --ignored claude_real`.

use std::env;
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use gvade_core::agent::acp::{RequestPermissionRequest, SessionUpdate, StopReason};
use gvade_core::agent::claude::{ClaudeAgent, program_in_path};
use gvade_core::agent::permission::PermissionReply;
use gvade_core::agent::{Agent, AgentEvent};

/// The longest wait for the next event of a real model.
const WAIT: Duration = Duration::from_secs(120);

/// `claude` from `PATH`. In a terminal of Claude Code the variables of that session are left out, as the recorder does;
/// elsewhere the environment stays whole, since some of them may be how the person logs in.
fn claude() -> Command {
    let mut command = Command::new(program_in_path());
    if env::var_os("CLAUDECODE").is_some() {
        for (name, _) in env::vars_os() {
            let text = name.to_string_lossy();
            if text == "CLAUDECODE" || text.starts_with("CLAUDE_CODE_") {
                command.env_remove(&name);
            }
        }
    }
    command
}

#[test]
#[ignore = "runs the installed claude"]
fn claude_real() {
    let folder = tempfile::tempdir().expect("a folder");
    let git = Command::new("git")
        .args(["init", "--quiet"])
        .current_dir(folder.path())
        .status()
        .expect("git");
    assert!(git.success(), "git init: {git}");

    let mut agent = ClaudeAgent::with_command(claude);
    // The prompt needs no tool, so none is allowed.
    let policy = |_: &RequestPermissionRequest, reply: PermissionReply| {
        reply.cancel();
    };
    let events = agent
        .start_session(folder.path(), Arc::new(policy))
        .expect("a session");
    agent
        .prompt("Reply with the single word: hello. Use no tools.")
        .expect("the prompt");

    let mut chunks = 0;
    let stop_reason = loop {
        match events.recv_timeout(WAIT).expect("an event") {
            AgentEvent::Update(update) => {
                if matches!(*update, SessionUpdate::AgentMessageChunk(_)) {
                    chunks += 1;
                }
            }
            AgentEvent::TurnEnded { stop_reason, .. } => break stop_reason,
            other => panic!("not a part of a turn: {other:?}"),
        }
    };
    agent.close().expect("closed");
    assert!(chunks > 0, "no chunk of a message");
    assert_eq!(stop_reason, StopReason::EndTurn);
}
