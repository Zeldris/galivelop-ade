//! One model for every agent session, ACP v1 (ADR 0001): the [`Agent`] trait both kinds of agent implement, the
//! events they send back, and underneath the child process ([`process`]) and JSON-RPC ([`jsonrpc`]) layers. The
//! wire types are those of the pinned `agent-client-protocol-schema` (Q-140), re-exported as [`acp`].

use std::error::Error;
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::time::Instant;

pub use agent_client_protocol_schema::v1 as acp;

/// The adapter of Claude Code, whose `stream-json` it turns into ACP.
pub mod claude;

/// The client of an agent that speaks ACP natively.
pub mod client;

/// JSON-RPC 2.0 over a child's stdin and stdout, one message per line.
pub mod jsonrpc;

/// The agents a session can run: Claude Code, and a table of ACP agents shown when their program is on the `PATH`.
pub mod offered;

/// Who answers the permission requests of a session, and the requests still waiting.
pub mod permission;

/// A child process that talks in lines on its stdin and stdout.
pub mod process;

use jsonrpc::RpcError;
use permission::{PermissionDesk, PermissionPolicy};
use process::ProcessEnd;

/// An agent holding one session. What the agent sends comes back on the channel [`Agent::start_session`] returns.
///
/// # The contract of every adapter
///
/// One test sequence runs over both adapters, each against a fake agent (`tests/agent_contract.rs`):
///
/// - **Version.** `start_session` fails with [`AgentError::Protocol`], naming the version found and the one needed,
///   when the agent's version is wrong or missing, and the agent is left with no session: [`Agent::session_id`] is
///   `None` and every other call is [`AgentError::NotStarted`]. Claude Code is asked first, by running
///   `claude --version`; an ACP agent is asked by `initialize`, whose protocol version must be this client's.
/// - **Session id.** [`Agent::session_id`] is the agent's id of its session, and `None` until the agent has told it:
///   an ACP agent tells it as `start_session` returns, Claude Code only in its first `system/init`, after the first
///   prompt. It is the agent's, for the agent's own tools; the ADE keys its sessions by its own id, never by this.
/// - **A malformed line.** A line the adapter cannot read ends the session: one [`AgentEvent::Error`] with
///   [`AgentError::Protocol`] naming the line's number comes first, and the process is closed. From then on
///   [`Agent::prompt`] and [`Agent::cancel`] return that same [`AgentError::Protocol`], not [`AgentError::Ended`]
///   (which is a process that ended by itself); [`Agent::close`] does nothing and is `Ok`.
/// - **Desk.** [`Agent::permission_desk`] is `None` before `start_session` and the session's desk after it.
/// - **One session.** A second `start_session` is [`AgentError::AlreadyStarted`].
pub trait Agent: Send {
    /// Starts the session in the folder `cwd`, an absolute path; `policy` answers its permission requests.
    fn start_session(
        &mut self,
        cwd: &Path,
        policy: Arc<dyn PermissionPolicy>,
    ) -> Result<Receiver<AgentEvent>, AgentError>;
    /// The agent's id of the session; `None` while the agent has not told it.
    fn session_id(&self) -> Option<acp::SessionId>;
    /// The session's permission desk, once started (`None` before): its [`PermissionDesk::pending`] is how many
    /// requests wait, which is the truth for "needs input" since requests also stop waiting with no event.
    fn permission_desk(&self) -> Option<PermissionDesk> {
        None
    }
    /// Since when the oldest line not yet written to the agent waits (see [`process::ProcessInput::waiting_since`]);
    /// `None` with nothing waiting, and before the start. A line that fits in the pipe's buffer counts as written
    /// even if the agent never reads it.
    fn waiting_since(&self) -> Option<Instant> {
        None
    }
    /// Sends a prompt and returns without waiting: the turn ends with [`AgentEvent::TurnEnded`].
    fn prompt(&mut self, text: &str) -> Result<(), AgentError>;
    /// Cancels the turn in progress and answers every pending permission request `cancelled`.
    fn cancel(&mut self) -> Result<(), AgentError>;
    /// Ends the session and its process: stdin closed, then killed after [`process::CLOSE_GRACE`].
    fn close(&mut self) -> Result<(), AgentError>;
}

/// Refuses a session folder that is not an absolute path to a folder. Checked before spawning: spawning in a folder
/// that is not there fails as if the program were the one missing.
fn check_session_folder(cwd: &Path) -> Result<(), AgentError> {
    if !cwd.is_absolute() {
        return Err(AgentError::RelativeFolder(cwd.to_owned()));
    }
    if !cwd.is_dir() {
        return Err(AgentError::MissingFolder(cwd.to_owned()));
    }
    Ok(())
}

/// What an agent sends during its session.
#[derive(Debug)]
pub enum AgentEvent {
    /// A piece of the session: message chunks, tool calls, plans.
    Update(Box<acp::SessionUpdate>),
    /// The agent asks for permission; the session's [`PermissionPolicy`] answers it.
    Permission(Box<acp::RequestPermissionRequest>),
    /// A turn is over.
    TurnEnded {
        stop_reason: acp::StopReason,
        spend: Spend,
    },
    /// A turn or the session failed.
    Error(AgentError),
    /// The agent process is gone; nothing follows.
    Ended(ProcessEnd),
}

/// The spend known at the end of a turn, as far as the agent says.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Spend {
    /// The session's running total as the agent last reported it, in whatever unit it gives: not this turn's alone,
    /// so callers take differences between turns and never add these up.
    pub cost: Option<acp::Cost>,
    /// Passed through as the agent sends it, from an ACP field that is still unstable; read as this turn's, as the
    /// field's documentation says.
    pub usage: Option<acp::Usage>,
}

/// Why an agent could not do what was asked.
#[derive(Debug)]
pub enum AgentError {
    /// The agent's program could not be run.
    Launch { program: PathBuf, source: io::Error },
    /// There is no session yet.
    NotStarted,
    /// There is a session already.
    AlreadyStarted,
    /// The folder of a session must be an absolute path.
    RelativeFolder(PathBuf),
    /// The folder of a session does not exist, or is not a folder.
    MissingFolder(PathBuf),
    /// A turn is still in progress.
    TurnInProgress,
    /// The agent did not keep to its protocol; the message says how.
    Protocol(String),
    /// The agent answered a request with an error.
    Rejected(acp::Error),
    /// The agent process ended.
    Ended(ProcessEnd),
}

impl AgentError {
    /// The error of a program that could not be spawned.
    pub fn launch(program: impl Into<PathBuf>, source: io::Error) -> Self {
        Self::Launch {
            program: program.into(),
            source,
        }
    }
}

impl fmt::Display for AgentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Launch { program, source } if source.kind() == io::ErrorKind::NotFound => write!(
                f,
                "`{}` was not found: install it or check the PATH",
                program.display()
            ),
            Self::Launch { program, source } => {
                write!(f, "could not run `{}`: {source}", program.display())
            }
            Self::NotStarted => f.write_str("the agent has no session yet: start one first"),
            Self::AlreadyStarted => f.write_str("the agent already has a session"),
            Self::RelativeFolder(folder) => write!(
                f,
                "the folder of a session must be absolute: `{}` is not absolute",
                folder.display()
            ),
            Self::MissingFolder(folder) => {
                write!(f, "`{}` is not a folder", folder.display())
            }
            Self::TurnInProgress => f.write_str("a turn is still in progress"),
            Self::Protocol(message) => f.write_str(message),
            Self::Rejected(error) => write!(f, "the agent answered with an error: {error}"),
            Self::Ended(end) => write!(f, "{end}"),
        }
    }
}

impl Error for AgentError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Launch { source, .. } => Some(source),
            _ => None,
        }
    }
}

impl From<RpcError> for AgentError {
    fn from(error: RpcError) -> Self {
        match error {
            RpcError::Agent(error) => Self::Rejected(error),
            RpcError::Ended(end) if end.malformed.is_none() => Self::Ended(end.process),
            other => Self::Protocol(other.to_string()),
        }
    }
}
