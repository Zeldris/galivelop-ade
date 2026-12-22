//! The client of an agent that speaks ACP v1 natively, JSON-RPC over its stdin and stdout (Q-143). It offers no
//! client capabilities: the only request of the agent it serves is `session/request_permission`.

use std::path::Path;
use std::process::Command;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use agent_client_protocol_schema::ProtocolVersion;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use super::acp::{
    self, AGENT_METHOD_NAMES, CLIENT_METHOD_NAMES, CancelNotification, CurrentModeUpdate,
    InitializeRequest, InitializeResponse, NewSessionRequest, NewSessionResponse, Notification,
    PromptRequest, PromptResponse, Request, RequestPermissionRequest, RequestPermissionResponse,
    SessionId, SessionNotification, SessionUpdate, SetSessionModeRequest, SetSessionModeResponse,
};
use super::jsonrpc::{MalformedLine, RpcConnection, RpcEnd, RpcError, RpcHandler, RpcPeer};
use super::permission::{PermissionDesk, PermissionPolicy};
use super::process::ProcessEnd;
use super::{Agent, AgentError, AgentEvent, Spend, check_session_folder};

/// How long the agent has to answer each request that opens a session.
pub const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(60);

/// A native ACP agent and its one session.
pub struct AcpAgent {
    command: Box<dyn FnMut() -> Command + Send>,
    start_mode: Option<&'static str>,
    session: Option<Session>,
}

struct Session {
    connection: RpcConnection,
    id: SessionId,
    shared: Arc<Shared>,
    desk: PermissionDesk,
}

impl AcpAgent {
    /// An agent run with the command `command` builds; its working folder is set to the session's.
    pub fn new(command: impl FnMut() -> Command + Send + 'static) -> Self {
        Self {
            command: Box::new(command),
            start_mode: None,
            session: None,
        }
    }

    /// The same agent, put in `mode` with `session/set_mode` right after `session/new` (Q-207, Q-209); the start
    /// fails with the agent's error if it refuses.
    #[must_use]
    pub fn with_start_mode(mut self, mode: &'static str) -> Self {
        self.start_mode = Some(mode);
        self
    }

    /// The mode the agent is put in right after `session/new`, if any.
    pub fn start_mode(&self) -> Option<&'static str> {
        self.start_mode
    }

    /// The command the agent would be run with now, before its working folder is set.
    pub fn command(&mut self) -> Command {
        (self.command)()
    }

    fn session(&self) -> Result<&Session, AgentError> {
        self.session.as_ref().ok_or(AgentError::NotStarted)
    }
}

impl Agent for AcpAgent {
    /// Runs the agent and waits for the answers to `initialize` and `session/new`.
    fn start_session(
        &mut self,
        cwd: &Path,
        policy: Arc<dyn PermissionPolicy>,
    ) -> Result<Receiver<AgentEvent>, AgentError> {
        if self.session.is_some() {
            return Err(AgentError::AlreadyStarted);
        }
        check_session_folder(cwd)?;
        let mut command = (self.command)();
        command.current_dir(cwd);
        let program = command.get_program().to_owned();
        let (events, receiver) = mpsc::channel();
        let shared = Arc::new(Shared(Mutex::new(State::new(events))));
        let desk = PermissionDesk::new(policy);
        let handler = Handler {
            shared: shared.clone(),
            desk: desk.clone(),
        };
        let connection = RpcConnection::spawn(command, handler)
            .map_err(|source| AgentError::launch(program, source))?;
        match handshake(connection.peer(), cwd, self.start_mode) {
            Ok((id, mode)) => {
                // The mode the agent starts in, as if it had reported it: one that approves by itself is warned
                // of from the start (done-when 8 of T8). An update that already arrived is newer and wins.
                let state = shared.lock();
                if let Some(mode) = mode
                    && !state.mode_reported
                {
                    state.send(AgentEvent::Update(Box::new(
                        SessionUpdate::CurrentModeUpdate(CurrentModeUpdate::new(mode)),
                    )));
                }
                drop(state);
                self.session = Some(Session {
                    connection,
                    id,
                    shared,
                    desk,
                });
                Ok(receiver)
            }
            Err(error) => {
                shared.lock().closing = true;
                connection.close();
                Err(error)
            }
        }
    }

    fn session_id(&self) -> Option<SessionId> {
        self.session.as_ref().map(|session| session.id.clone())
    }

    fn permission_desk(&self) -> Option<PermissionDesk> {
        self.session.as_ref().map(|session| session.desk.clone())
    }

    fn waiting_since(&self) -> Option<Instant> {
        self.session
            .as_ref()
            .and_then(|session| session.connection.peer().waiting_since())
    }

    fn prompt(&mut self, text: &str) -> Result<(), AgentError> {
        let session = self.session()?;
        {
            let mut state = session.shared.lock();
            state.usable()?;
            if state.in_turn {
                return Err(AgentError::TurnInProgress);
            }
            state.in_turn = true;
        }
        session.desk.begin_turn();
        let request = PromptRequest::new(session.id.clone(), vec![text.to_owned().into()]);
        let shared = session.shared.clone();
        session.connection.peer().send_request(
            AGENT_METHOD_NAMES.session_prompt,
            &request,
            move |response| shared.prompt_answered(response),
        );
        Ok(())
    }

    /// Does nothing when no turn is in progress.
    fn cancel(&mut self) -> Result<(), AgentError> {
        let session = self.session()?;
        {
            let state = session.shared.lock();
            state.usable()?;
            if !state.in_turn {
                return Ok(());
            }
        }
        // The notification goes first, so the agent knows why its requests come back cancelled.
        let sent = session.desk.cancel_turn_after(|| {
            session.connection.peer().notify(
                AGENT_METHOD_NAMES.session_cancel,
                &CancelNotification::new(session.id.clone()),
            )
        });
        Ok(sent?)
    }

    /// Does nothing without a session, or when its process has ended already.
    fn close(&mut self) -> Result<(), AgentError> {
        if let Some(session) = &self.session {
            session.shared.lock().closing = true;
            session.connection.close();
        }
        Ok(())
    }
}

/// Opens the session: the protocol version is agreed, then the session is created in `cwd` with no MCP servers.
/// With `start_mode`, the session is then put in that mode. Returns the session's id and the mode it starts in, when
/// known.
fn handshake(
    peer: &RpcPeer,
    cwd: &Path,
    start_mode: Option<&'static str>,
) -> Result<(SessionId, Option<acp::SessionModeId>), AgentError> {
    let initialized: InitializeResponse = ask(
        peer,
        AGENT_METHOD_NAMES.initialize,
        &InitializeRequest::new(ProtocolVersion::V1),
    )?;
    if initialized.protocol_version != ProtocolVersion::V1 {
        return Err(AgentError::Protocol(format!(
            "the agent answered `initialize` with ACP protocol version {}; this client speaks version {}",
            initialized.protocol_version,
            ProtocolVersion::V1
        )));
    }
    let session: NewSessionResponse = ask(
        peer,
        AGENT_METHOD_NAMES.session_new,
        &NewSessionRequest::new(cwd),
    )?;
    let mut mode = session.modes.map(|modes| modes.current_mode_id);
    if let Some(start_mode) = start_mode {
        let _: SetSessionModeResponse = ask(
            peer,
            AGENT_METHOD_NAMES.session_set_mode,
            &SetSessionModeRequest::new(session.session_id.clone(), start_mode),
        )?;
        mode = Some(acp::SessionModeId::new(start_mode));
    }
    Ok((session.session_id, mode))
}

/// Sends a request of the handshake and waits for its answer.
fn ask<T: DeserializeOwned>(
    peer: &RpcPeer,
    method: &str,
    params: &impl Serialize,
) -> Result<T, AgentError> {
    let result = peer.call(method, params, HANDSHAKE_TIMEOUT)?;
    decode(method, result)
}

fn decode<T: DeserializeOwned>(method: &str, result: Value) -> Result<T, AgentError> {
    serde_json::from_value(result).map_err(|error| {
        AgentError::Protocol(format!(
            "the agent's answer to `{method}` is not valid: {error}"
        ))
    })
}

/// What the caller's thread and the connection's threads share.
struct Shared(Mutex<State>);

struct State {
    /// `None` once the end of the process has been sent.
    events: Option<Sender<AgentEvent>>,
    in_turn: bool,
    /// The session's running cost, as the agent last reported it.
    cost: Option<acp::Cost>,
    /// The session is being closed by us.
    closing: bool,
    /// The agent sent a mode update: the mode `session/new` gave is older.
    mode_reported: bool,
    /// Why the agent's line could not be read, which ended the session.
    refused: Option<String>,
    ended: Option<ProcessEnd>,
}

impl State {
    fn new(events: Sender<AgentEvent>) -> Self {
        Self {
            events: Some(events),
            in_turn: false,
            cost: None,
            closing: false,
            mode_reported: false,
            refused: None,
            ended: None,
        }
    }

    /// Why nothing more can be asked of this session, if so.
    fn usable(&self) -> Result<(), AgentError> {
        if let Some(reason) = &self.refused {
            return Err(AgentError::Protocol(reason.clone()));
        }
        match &self.ended {
            Some(end) => Err(AgentError::Ended(end.clone())),
            None => Ok(()),
        }
    }

    fn send(&self, event: AgentEvent) {
        if let Some(events) = &self.events {
            // A caller that dropped the receiver wants no more events.
            let _ = events.send(event);
        }
    }
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn send(&self, event: AgentEvent) {
        self.lock().send(event);
    }

    fn prompt_answered(&self, response: Result<Value, RpcError>) {
        let outcome = match response {
            // The end of the connection reports it, after this.
            Err(RpcError::Ended(_)) => return,
            Err(error) => Err(error.into()),
            Ok(result) => decode::<PromptResponse>(AGENT_METHOD_NAMES.session_prompt, result),
        };
        let mut state = self.lock();
        state.in_turn = false;
        let cost = state.cost.clone();
        state.send(match outcome {
            Ok(response) => AgentEvent::TurnEnded {
                stop_reason: response.stop_reason,
                spend: Spend {
                    cost,
                    usage: response.usage,
                },
            },
            Err(error) => AgentEvent::Error(error),
        });
    }
}

/// What the agent starts.
struct Handler {
    shared: Arc<Shared>,
    desk: PermissionDesk,
}

impl RpcHandler for Handler {
    fn request(&mut self, peer: &RpcPeer, request: Request<Value>) {
        let id = request.id;
        // A reply that cannot be written means the connection is ending, which is reported by itself.
        if &*request.method != CLIENT_METHOD_NAMES.session_request_permission {
            let _ = peer.respond(id, Err(acp::Error::method_not_found()));
            return;
        }
        let params = request.params.unwrap_or_default();
        let permission: RequestPermissionRequest = match serde_json::from_value(params) {
            Ok(permission) => permission,
            Err(error) => {
                let error = acp::Error::invalid_params().data(Value::from(error.to_string()));
                let _ = peer.respond(id, Err(error));
                return;
            }
        };
        self.shared
            .send(AgentEvent::Permission(Box::new(permission.clone())));
        let peer = peer.clone();
        self.desk.ask(&permission, move |outcome| {
            let response = serde_json::to_value(RequestPermissionResponse::new(outcome))
                .map_err(|_| acp::Error::internal_error());
            let _ = peer.respond(id, response);
        });
    }

    fn notification(&mut self, _peer: &RpcPeer, notification: Notification<Value>) {
        if &*notification.method != CLIENT_METHOD_NAMES.session_update {
            return;
        }
        let params = notification.params.unwrap_or_default();
        // An update this schema cannot read, such as a kind added to the protocol later, is skipped.
        let Ok(SessionNotification { update, .. }) = serde_json::from_value(params) else {
            return;
        };
        let mut state = self.shared.lock();
        if matches!(update, SessionUpdate::CurrentModeUpdate(_)) {
            state.mode_reported = true;
        }
        if let SessionUpdate::UsageUpdate(usage) = &update
            && let Some(cost) = &usage.cost
        {
            state.cost = Some(cost.clone());
        }
        state.send(AgentEvent::Update(Box::new(update)));
    }

    fn malformed(&mut self, malformed: &MalformedLine) {
        // At once, not when the process is gone: it may take its grace to go, and the caller is refused meanwhile.
        let mut state = self.shared.lock();
        let reason = malformed.to_string();
        state.refused = Some(reason.clone());
        state.in_turn = false;
        state.send(AgentEvent::Error(AgentError::Protocol(reason)));
    }

    fn ended(self: Box<Self>, end: RpcEnd) {
        // Nothing can be written any more: this only releases the requests still waiting.
        self.desk.cancel_turn();
        let mut state = self.shared.lock();
        state.ended = Some(end.process.clone());
        // A malformed line has told its error already.
        if end.malformed.is_none() && state.in_turn && !state.closing {
            state.send(AgentEvent::Error(AgentError::Ended(end.process.clone())));
        }
        state.in_turn = false;
        state.send(AgentEvent::Ended(end.process));
        state.events = None;
    }
}
