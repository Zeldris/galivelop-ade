//! JSON-RPC 2.0 with a child process, one message per line (Q-140): requests in both directions, responses matched
//! to requests by id, notifications. A line that is not JSON-RPC ends the session; stderr is only a log.

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;
use std::io;
use std::process::Command;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::{Map, Value};

use super::acp::{self, JsonRpcMessage, Notification, Request, RequestId, Response};
use super::process::{ChildProcess, LineHandler, ProcessEnd, ProcessInput};

/// A line of the agent that is not JSON-RPC.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MalformedLine {
    /// Its number in the agent's output, from 1.
    pub line: usize,
    pub reason: String,
}

impl fmt::Display for MalformedLine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "line {} of the agent's output is not JSON-RPC: {}",
            self.line, self.reason
        )
    }
}

/// How a connection ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RpcEnd {
    /// The line that ended the session, when one did.
    pub malformed: Option<MalformedLine>,
    pub process: ProcessEnd,
}

/// Why a request has no result.
#[derive(Debug)]
pub enum RpcError {
    /// The connection ended first.
    Ended(Box<RpcEnd>),
    /// The other side answered with an error.
    Agent(acp::Error),
    /// No answer came in time.
    TimedOut { method: String },
    /// A message could not be turned into JSON.
    Encode(serde_json::Error),
    /// A message could not be written.
    Write(io::Error),
}

impl fmt::Display for RpcError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Ended(end) => match &end.malformed {
                Some(malformed) => write!(f, "{malformed}"),
                None => write!(f, "{}", end.process),
            },
            Self::Agent(error) => write!(f, "the agent answered with an error: {error}"),
            Self::TimedOut { method } => write!(f, "the agent did not answer `{method}` in time"),
            Self::Encode(error) => write!(f, "could not encode a message: {error}"),
            Self::Write(error) => write!(f, "could not write to the agent: {error}"),
        }
    }
}

impl Error for RpcError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Encode(error) => Some(error),
            Self::Write(error) => Some(error),
            _ => None,
        }
    }
}

/// Receives what the other side starts, on the reading thread, in the order of its lines. It may reply and send
/// requests through `peer`, but must not wait for an answer there ([`RpcPeer::call`]).
pub trait RpcHandler: Send + 'static {
    /// A request, to be answered with [`RpcPeer::respond`], now or later.
    fn request(&mut self, peer: &RpcPeer, request: Request<Value>);
    fn notification(&mut self, peer: &RpcPeer, notification: Notification<Value>);
    /// A line is not JSON-RPC: the connection is being closed, and no line is read after it. Called as soon as the
    /// line is read, before the process has ended, on the reading thread.
    fn malformed(&mut self, _malformed: &MalformedLine) {}
    /// The process is gone and every request of ours has been answered: the last call.
    fn ended(self: Box<Self>, end: RpcEnd);
}

type OnResponse = Box<dyn FnOnce(Result<Value, RpcError>) + Send>;

#[derive(Default)]
struct Calls {
    next: i64,
    waiting: BTreeMap<i64, OnResponse>,
    malformed: Option<MalformedLine>,
    ended: Option<RpcEnd>,
}

fn lock(calls: &Mutex<Calls>) -> MutexGuard<'_, Calls> {
    calls.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The sending side of a connection. Clones share it.
#[derive(Clone)]
pub struct RpcPeer {
    input: ProcessInput,
    calls: Arc<Mutex<Calls>>,
}

impl RpcPeer {
    /// Sends a request. `on_response` is called exactly once: on the reading thread when the answer arrives, so in
    /// order with the notifications before it, or with [`RpcError::Ended`] when the connection ends first (before
    /// this returns, if it already has). A request that cannot be written ends the connection.
    pub fn send_request(
        &self,
        method: &str,
        params: &(impl Serialize + ?Sized),
        on_response: impl FnOnce(Result<Value, RpcError>) + Send + 'static,
    ) {
        self.start(method, params, Box::new(on_response));
    }

    /// Sends a request and waits for its answer. Not for the reading thread, which is the one that delivers it.
    pub fn call(
        &self,
        method: &str,
        params: &(impl Serialize + ?Sized),
        timeout: Duration,
    ) -> Result<Value, RpcError> {
        let (sender, receiver) = mpsc::channel();
        let id = self.start(
            method,
            params,
            Box::new(move |response| {
                let _ = sender.send(response);
            }),
        );
        match receiver.recv_timeout(timeout) {
            Ok(response) => response,
            Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => {
                if let Some(id) = id {
                    let forgotten = lock(&self.calls).waiting.remove(&id);
                    drop(forgotten);
                }
                // The answer may have arrived while the request was being forgotten.
                receiver.try_recv().unwrap_or_else(|_| {
                    Err(RpcError::TimedOut {
                        method: method.to_owned(),
                    })
                })
            }
        }
    }

    /// Sends a notification.
    pub fn notify(&self, method: &str, params: &(impl Serialize + ?Sized)) -> Result<(), RpcError> {
        let params = encode_params(params)?;
        self.write(Notification {
            method: method.into(),
            params,
        })
    }

    /// Answers a request of the other side.
    pub fn respond(
        &self,
        id: RequestId,
        outcome: Result<Value, acp::Error>,
    ) -> Result<(), RpcError> {
        self.write(Response::new(id, outcome))
    }

    /// See [`ProcessInput::waiting_since`].
    pub fn waiting_since(&self) -> Option<Instant> {
        self.input.waiting_since()
    }

    /// Asks for the connection to end, without waiting (see [`ProcessInput::request_close`]).
    pub fn request_close(&self) {
        self.input.request_close();
    }

    /// Registers and writes a request; the id when it is left waiting.
    fn start(
        &self,
        method: &str,
        params: &(impl Serialize + ?Sized),
        on_response: OnResponse,
    ) -> Option<i64> {
        let params = match encode_params(params) {
            Ok(params) => params,
            Err(error) => {
                on_response(Err(error));
                return None;
            }
        };
        let id = {
            let mut calls = lock(&self.calls);
            if let Some(end) = calls.ended.clone() {
                drop(calls);
                on_response(Err(RpcError::Ended(Box::new(end))));
                return None;
            }
            calls.next += 1;
            let id = calls.next;
            calls.waiting.insert(id, on_response);
            id
        };
        let request = Request {
            id: RequestId::Number(id),
            method: method.into(),
            params,
        };
        // A request that cannot be written fails with the end of the connection, which tells why.
        if self.write(request).is_err() {
            self.input.request_close();
        }
        Some(id)
    }

    fn write(&self, message: impl Serialize) -> Result<(), RpcError> {
        let line =
            serde_json::to_string(&JsonRpcMessage::wrap(message)).map_err(RpcError::Encode)?;
        self.input.write_line(&line).map_err(RpcError::Write)
    }
}

/// Parameters as JSON; null stands for none.
fn encode_params(params: &(impl Serialize + ?Sized)) -> Result<Option<Value>, RpcError> {
    let value = serde_json::to_value(params).map_err(RpcError::Encode)?;
    Ok((!value.is_null()).then_some(value))
}

/// A running agent that speaks JSON-RPC. Dropping it asks for its end without waiting.
pub struct RpcConnection {
    process: ChildProcess,
    peer: RpcPeer,
}

impl RpcConnection {
    /// Runs `command` and hands what it starts to `handler`.
    pub fn spawn(command: Command, handler: impl RpcHandler) -> io::Result<Self> {
        let calls = Arc::new(Mutex::new(Calls::default()));
        let lines = Lines {
            handler: Box::new(handler),
            calls: calls.clone(),
        };
        let process = ChildProcess::spawn(command, lines)?;
        let peer = RpcPeer {
            input: process.input(),
            calls,
        };
        Ok(Self { process, peer })
    }

    pub fn peer(&self) -> &RpcPeer {
        &self.peer
    }

    /// Ends the process as [`ChildProcess::close`] does; the handler has had its end when this returns.
    pub fn close(&self) -> ProcessEnd {
        self.process.close()
    }
}

/// A message from the other side.
enum Incoming {
    Request(Request<Value>),
    Notification(Notification<Value>),
    Response(RequestId, Result<Value, acp::Error>),
}

/// Reads one line as a message, or says why it is none. Batches are not part of ACP's transport.
fn parse(line: &[u8]) -> Result<Incoming, String> {
    let value: Value =
        serde_json::from_slice(line).map_err(|error| format!("invalid JSON: {error}"))?;
    let Value::Object(mut object) = value else {
        return Err("not a JSON object".to_owned());
    };
    if object.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        return Err("no `\"jsonrpc\": \"2.0\"`".to_owned());
    }
    let id = object
        .remove("id")
        .map(serde_json::from_value::<RequestId>)
        .transpose()
        .map_err(|_| "the id is not a string, an integer or null".to_owned())?;
    match object.remove("method") {
        Some(Value::String(method)) => Ok(started(id, method, &mut object)),
        Some(_) => Err("the method is not a string".to_owned()),
        None => {
            let id = id.ok_or("neither a method nor an id")?;
            match (object.remove("result"), object.remove("error")) {
                (Some(result), None) => Ok(Incoming::Response(id, Ok(result))),
                (None, Some(error)) => serde_json::from_value(error)
                    .map(|error| Incoming::Response(id, Err(error)))
                    .map_err(|error| format!("invalid error object: {error}")),
                (Some(_), Some(_)) => Err("both a result and an error".to_owned()),
                (None, None) => Err("neither a method, a result nor an error".to_owned()),
            }
        }
    }
}

fn started(id: Option<RequestId>, method: String, object: &mut Map<String, Value>) -> Incoming {
    let params = object.remove("params").filter(|params| !params.is_null());
    let method = method.into();
    match id {
        Some(id) => Incoming::Request(Request { id, method, params }),
        None => Incoming::Notification(Notification { method, params }),
    }
}

struct Lines {
    handler: Box<dyn RpcHandler>,
    calls: Arc<Mutex<Calls>>,
}

impl LineHandler for Lines {
    fn line(&mut self, number: usize, line: &[u8], input: &ProcessInput) {
        if lock(&self.calls).malformed.is_some() {
            return;
        }
        let peer = RpcPeer {
            input: input.clone(),
            calls: self.calls.clone(),
        };
        match parse(line) {
            Ok(Incoming::Request(request)) => self.handler.request(&peer, request),
            Ok(Incoming::Notification(notification)) => {
                self.handler.notification(&peer, notification);
            }
            // A response to no request of ours (or one given up on) is dropped.
            Ok(Incoming::Response(RequestId::Number(id), outcome)) => {
                let waiting = lock(&self.calls).waiting.remove(&id);
                if let Some(on_response) = waiting {
                    on_response(outcome.map_err(RpcError::Agent));
                }
            }
            Ok(Incoming::Response(..)) => {}
            Err(reason) => {
                let malformed = MalformedLine {
                    line: number,
                    reason,
                };
                lock(&self.calls).malformed = Some(malformed.clone());
                self.handler.malformed(&malformed);
                input.request_close();
            }
        }
    }

    fn ended(self: Box<Self>, process: ProcessEnd) {
        let (end, waiting) = {
            let mut calls = lock(&self.calls);
            let end = RpcEnd {
                malformed: calls.malformed.clone(),
                process,
            };
            calls.ended = Some(end.clone());
            (end, std::mem::take(&mut calls.waiting))
        };
        for on_response in waiting.into_values() {
            on_response(Err(RpcError::Ended(Box::new(end.clone()))));
        }
        self.handler.ended(end);
    }
}
