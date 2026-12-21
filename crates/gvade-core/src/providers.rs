//! The health of the local model servers, Ollama and `llama-server` (T20).
//!
//! A probe is a few `GET` requests over plain HTTP/1.1 to a loopback address: none of them loads, unloads or changes a
//! model. Probes block for up to [`DEADLINE`], so call them off the UI thread.

use std::io::{ErrorKind, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::time::{Duration, Instant};

use serde_json::Value;

/// The port Ollama listens on by default.
pub const OLLAMA_PORT: u16 = 11434;

/// The port `llama-server` listens on by default.
pub const LLAMA_SERVER_PORT: u16 = 8080;

/// The context, in tokens, a session needs: the one `gvc`'s measurements were taken at
/// (`docs/research/developer.md`). T17 replaces it with the chosen model's profile.
pub const SESSION_CONTEXT: u64 = 16_384;

/// The longest a whole probe of one provider takes, however slowly the server answers.
pub const DEADLINE: Duration = Duration::from_secs(3);

const CONNECT_TIMEOUT: Duration = Duration::from_secs(1);
const IO_TIMEOUT: Duration = Duration::from_secs(2);
/// The largest response read, headers and chunk framing included.
const MAX_RESPONSE: usize = 1 << 20;

/// Where Ollama is expected.
pub fn ollama_address() -> SocketAddr {
    SocketAddr::from((Ipv4Addr::LOCALHOST, OLLAMA_PORT))
}

/// Where `llama-server` is expected.
pub fn llama_server_address() -> SocketAddr {
    SocketAddr::from((Ipv4Addr::LOCALHOST, LLAMA_SERVER_PORT))
}

/// Whether a loaded model's context is enough for a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContextVerdict {
    Ok,
    /// Below [`SESSION_CONTEXT`].
    Short,
    /// The server did not say.
    Unknown,
}

/// The verdict on a context of `context` tokens.
pub fn context_verdict(context: Option<u64>) -> ContextVerdict {
    match context {
        None => ContextVerdict::Unknown,
        Some(tokens) if tokens < SESSION_CONTEXT => ContextVerdict::Short,
        Some(_) => ContextVerdict::Ok,
    }
}

/// A model a server has loaded. What the server did not say is `None`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedModel {
    pub name: Option<String>,
    /// Context length in tokens.
    pub context: Option<u64>,
    /// Bytes the model takes in memory, GPU memory included.
    pub memory: Option<u64>,
    /// Bytes of it in GPU memory.
    pub gpu_memory: Option<u64>,
}

impl LoadedModel {
    pub fn verdict(&self) -> ContextVerdict {
        context_verdict(self.context)
    }
}

/// What a probe found of one provider.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProviderState {
    /// Nothing listens on the address.
    NotRunning,
    /// The server is up and still loading its model.
    Loading,
    /// The server answers. Ollama may have no model loaded; `llama-server` has one.
    Running {
        /// Ollama only.
        version: Option<String>,
        models: Vec<LoadedModel>,
    },
    /// Something is there but its state could not be read.
    Unreadable(Unreadable),
}

/// Why a provider's state could not be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unreadable {
    /// The address is not a loopback one: nothing was sent.
    NotLoopback,
    /// The server accepted the connection and did not finish answering in time.
    TimedOut,
    /// An HTTP status other than the expected one.
    Status(u16),
    /// Not the HTTP or JSON expected.
    Malformed,
    /// A response over the size cap.
    TooLarge,
    Io(ErrorKind),
}

/// Why a probe stopped before reading a running server.
enum Stop {
    NotRunning,
    Loading,
    Unreadable(Unreadable),
}

impl From<Unreadable> for Stop {
    fn from(reason: Unreadable) -> Self {
        Stop::Unreadable(reason)
    }
}

impl From<Stop> for ProviderState {
    fn from(stop: Stop) -> Self {
        match stop {
            Stop::NotRunning => ProviderState::NotRunning,
            Stop::Loading => ProviderState::Loading,
            Stop::Unreadable(reason) => ProviderState::Unreadable(reason),
        }
    }
}

/// Probes Ollama at `address`: its version and the models it has loaded.
pub fn probe_ollama(address: SocketAddr) -> ProviderState {
    ollama(address, Instant::now() + DEADLINE).unwrap_or_else(ProviderState::from)
}

/// Probes `llama-server` at `address`: its health, and its model and context.
pub fn probe_llama_server(address: SocketAddr) -> ProviderState {
    llama_server(address, Instant::now() + DEADLINE).unwrap_or_else(ProviderState::from)
}

fn ollama(address: SocketAddr, deadline: Instant) -> Result<ProviderState, Stop> {
    let version = json(get(address, "/api/version", deadline)?)?;
    let version = text(&version, "version").ok_or(Unreadable::Malformed)?;
    let loaded = json(get(address, "/api/ps", deadline)?)?;
    let models = loaded
        .get("models")
        .and_then(Value::as_array)
        .ok_or(Unreadable::Malformed)?
        .iter()
        .map(|model| {
            Ok(LoadedModel {
                name: Some(text(model, "name").ok_or(Unreadable::Malformed)?),
                context: tokens(model, "context_length"),
                memory: model.get("size").and_then(Value::as_u64),
                gpu_memory: model.get("size_vram").and_then(Value::as_u64),
            })
        })
        .collect::<Result<_, Unreadable>>()?;
    Ok(ProviderState::Running {
        version: Some(version),
        models,
    })
}

fn llama_server(address: SocketAddr, deadline: Instant) -> Result<ProviderState, Stop> {
    // `llama-server` answers 503 on both while it loads the model.
    let ready = |path| match get(address, path, deadline)? {
        Response { status: 503, .. } => Err(Stop::Loading),
        response => json(response).map_err(Stop::from),
    };
    ready("/health")?;
    let props = ready("/props")?;
    let settings = props
        .get("default_generation_settings")
        .filter(|settings| settings.is_object())
        .ok_or(Unreadable::Malformed)?;
    let name = text(&props, "model_alias").or_else(|| {
        let path = text(&props, "model_path")?;
        // The path may use either separator, whatever system this runs on.
        path.rsplit(['/', '\\']).next().map(str::to_owned)
    });
    Ok(ProviderState::Running {
        version: None,
        models: vec![LoadedModel {
            name,
            context: tokens(settings, "n_ctx"),
            memory: None,
            gpu_memory: None,
        }],
    })
}

/// A non-empty string field.
fn text(value: &Value, key: &str) -> Option<String> {
    let text = value.get(key)?.as_str()?;
    (!text.is_empty()).then(|| text.to_owned())
}

/// A context field; zero is no answer.
fn tokens(value: &Value, key: &str) -> Option<u64> {
    value.get(key)?.as_u64().filter(|&tokens| tokens > 0)
}

struct Response {
    status: u16,
    body: Vec<u8>,
}

fn json(response: Response) -> Result<Value, Unreadable> {
    if response.status != 200 {
        return Err(Unreadable::Status(response.status));
    }
    serde_json::from_slice(&response.body).map_err(|_| Unreadable::Malformed)
}

fn get(address: SocketAddr, path: &str, deadline: Instant) -> Result<Response, Stop> {
    if !address.ip().is_loopback() {
        return Err(Unreadable::NotLoopback.into());
    }
    let mut stream =
        TcpStream::connect_timeout(&address, remaining(deadline)?.min(CONNECT_TIMEOUT)).map_err(
            |error| match error.kind() {
                // On loopback a connect only times out with nobody listening: Windows retries a refused one for
                // about two seconds before it says so.
                ErrorKind::ConnectionRefused | ErrorKind::TimedOut => Stop::NotRunning,
                kind => Unreadable::Io(kind).into(),
            },
        )?;
    let request = format!(
        "GET {path} HTTP/1.1\r\nHost: {address}\r\nAccept: application/json\r\nConnection: close\r\n\r\n"
    );
    stream
        .set_write_timeout(Some(remaining(deadline)?.min(IO_TIMEOUT)))
        .and_then(|()| stream.write_all(request.as_bytes()))
        .map_err(failed)?;

    let mut received = Vec::new();
    let mut buffer = [0; 8192];
    loop {
        stream
            .set_read_timeout(Some(remaining(deadline)?.min(IO_TIMEOUT)))
            .map_err(failed)?;
        let read = match stream.read(&mut buffer) {
            Ok(read) => read,
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(error) => return Err(failed(error).into()),
        };
        received.extend_from_slice(&buffer[..read]);
        if received.len() > MAX_RESPONSE {
            return Err(Unreadable::TooLarge.into());
        }
        // A server may keep the connection open, so the end is read from the response itself.
        if let Some(response) = parse(&received, read == 0)? {
            return Ok(response);
        }
        if read == 0 {
            return Err(Unreadable::Malformed.into());
        }
    }
}

fn remaining(deadline: Instant) -> Result<Duration, Unreadable> {
    let left = deadline.saturating_duration_since(Instant::now());
    // A zero timeout is an error for the socket calls.
    (!left.is_zero())
        .then_some(left)
        .ok_or(Unreadable::TimedOut)
}

fn failed(error: std::io::Error) -> Unreadable {
    match error.kind() {
        // Unix reports a socket timeout as `WouldBlock`, Windows as `TimedOut`.
        ErrorKind::WouldBlock | ErrorKind::TimedOut => Unreadable::TimedOut,
        kind => Unreadable::Io(kind),
    }
}

/// The response in `received`, or `None` while it is incomplete. `closed` says no more bytes will come.
fn parse(received: &[u8], closed: bool) -> Result<Option<Response>, Unreadable> {
    let Some(end) = find(received, b"\r\n\r\n") else {
        return Ok(None);
    };
    let head = std::str::from_utf8(&received[..end]).map_err(|_| Unreadable::Malformed)?;
    let rest = &received[end + 4..];
    let mut lines = head.split("\r\n");
    let status = lines
        .next()
        .filter(|line| line.starts_with("HTTP/1."))
        .and_then(|line| line.split(' ').nth(1))
        .and_then(|code| code.parse().ok())
        .ok_or(Unreadable::Malformed)?;
    let mut length = None;
    let mut chunked = false;
    for (name, value) in lines.filter_map(|line| line.split_once(':')) {
        let value = value.trim();
        if name.eq_ignore_ascii_case("content-length") {
            length = Some(value.parse::<usize>().map_err(|_| Unreadable::Malformed)?);
        } else if name.eq_ignore_ascii_case("transfer-encoding") {
            chunked = value.eq_ignore_ascii_case("chunked");
        }
    }
    let body = if chunked {
        dechunk(rest)?
    } else if let Some(length) = length {
        if length > MAX_RESPONSE {
            return Err(Unreadable::TooLarge);
        }
        rest.get(..length).map(<[u8]>::to_vec)
    } else {
        closed.then(|| rest.to_vec())
    };
    Ok(body.map(|body| Response { status, body }))
}

/// The body of a chunked response, or `None` while its last chunk has not arrived. Trailers are ignored.
fn dechunk(mut rest: &[u8]) -> Result<Option<Vec<u8>>, Unreadable> {
    let mut body = Vec::new();
    loop {
        let Some(end) = find(rest, b"\r\n") else {
            return Ok(None);
        };
        let size = std::str::from_utf8(&rest[..end])
            .ok()
            .and_then(|line| line.split(';').next())
            .and_then(|size| usize::from_str_radix(size.trim(), 16).ok())
            .ok_or(Unreadable::Malformed)?;
        if size == 0 {
            return Ok(Some(body));
        }
        if size > MAX_RESPONSE {
            return Err(Unreadable::TooLarge);
        }
        let data = &rest[end + 2..];
        if data.len() < size + 2 {
            return Ok(None);
        }
        if &data[size..size + 2] != b"\r\n" {
            return Err(Unreadable::Malformed);
        }
        body.extend_from_slice(&data[..size]);
        rest = &data[size + 2..];
    }
}

fn find(bytes: &[u8], mark: &[u8]) -> Option<usize> {
    bytes.windows(mark.len()).position(|window| window == mark)
}
