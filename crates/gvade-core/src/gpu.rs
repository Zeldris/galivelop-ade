//! Who holds the GPU: `gvrun status --json` (`gvrun.status/0`, galivelop-runtime), read only (T18).
//!
//! `gvrun` was named `grun` before galivelop-runtime 0.10, so `grun` is run when there is no `gvrun` (T50).
//! The program runs as a child process with a deadline and a capped output, and its group is killed when it ends or runs
//! past the deadline. A probe blocks for up to the deadline plus a second, so call it off the UI thread.

use std::io::{self, ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::job::platform;

/// The program looked up on `PATH`.
pub const PROGRAM: &str = "gvrun";

/// The former name of [`PROGRAM`], run only when that one is not found.
pub const FALLBACK: &str = "grun";

/// The longest a run takes before it is killed. A normal one takes about 0.3 s; `gvrun` gives Ollama 2 s.
pub const DEADLINE: Duration = Duration::from_secs(5);

/// The report schemas read, from either program: their contents are the same.
pub const SCHEMAS: [&str; 2] = ["gvrun.status/0", "grun.status/0"];

/// The largest report read.
const MAX_STDOUT: u64 = 1 << 20;
/// How much of stderr is kept; the rest is read and dropped.
const MAX_STDERR: u64 = 1 << 16;
/// How long the output of an ended process is waited for.
const DRAIN_GRACE: Duration = Duration::from_secs(1);
const TICK: Duration = Duration::from_millis(10);

/// What a probe found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GpuState {
    /// There is no `gvrun` or `grun` to run.
    NotInstalled,
    /// Windows: `gvrun` needs `fcntl`, so nothing is run.
    Unsupported,
    /// The program is there and its report could not be read.
    Unreadable(Unreadable),
    Read(Box<Status>),
}

/// Why the report could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unreadable {
    /// A non-zero exit. `code` is `None` for a signal; `stderr` is its last non-empty line.
    Exit {
        code: Option<i32>,
        stderr: Option<String>,
    },
    /// Still running, or its output still open, at the deadline.
    TimedOut,
    /// A report over the size cap.
    TooLarge,
    /// Not JSON, or without a `resources.gpu` object.
    Malformed,
    /// A schema not in [`SCHEMAS`]; `None` when the report names none.
    Schema(Option<String>),
    /// It could not be started or waited for.
    Io(ErrorKind),
}

/// Whether the GPU is taken. Anything that starts heavy work (T17, T27) goes ahead only on [`Hold::Free`]:
/// [`Hold::Unknown`] is not free.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hold {
    Held,
    Free,
    /// `gvrun` could not tell (`busy` null or missing).
    Unknown,
}

/// The report. What it did not say is `None` or empty; `quotas` and unknown fields are not read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    pub gpu: Gpu,
    /// Every other resource, `cpu` first.
    pub resources: Vec<Resource>,
    pub apps: Vec<App>,
    pub ollama: Ollama,
    pub warnings: Vec<Warning>,
}

impl GpuState {
    /// [`Status::held`] when the report was read; `Unknown` for every other state: no answer is not a free GPU.
    pub fn held(&self) -> Hold {
        match self {
            GpuState::Read(status) => status.held(),
            _ => Hold::Unknown,
        }
    }
}

impl Status {
    /// The question to ask before starting heavy work, answered by `gpu.busy` alone.
    pub fn held(&self) -> Hold {
        match self.gpu.busy {
            Some(true) => Hold::Held,
            Some(false) => Hold::Free,
            None => Hold::Unknown,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gpu {
    pub busy: Option<bool>,
    /// Empty (`Holder::default()`) when free or unknown.
    pub holder: Holder,
    pub waits: Vec<Wait>,
}

/// Who holds a resource, as its record says: `gvrun` does not validate it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Holder {
    pub app: Option<String>,
    pub pid: Option<u64>,
    pub entry: Option<String>,
    pub since: Option<String>,
}

/// Someone waiting for a resource.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Wait {
    pub app: Option<String>,
    pub pid: Option<u64>,
    pub resource: Option<String>,
    pub entry: Option<String>,
    pub since: Option<String>,
}

/// A resource with slots, such as `cpu`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resource {
    pub name: String,
    pub capacity: Option<u64>,
    pub slots: Vec<Slot>,
    pub waits: Vec<Wait>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Slot {
    pub slot: Option<u64>,
    pub busy: Option<bool>,
    /// `None` when free or unknown; empty when held without a valid record.
    pub holder: Option<Holder>,
}

/// A registered application.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct App {
    pub app: Option<String>,
    pub pid: Option<u64>,
    pub roles: Vec<String>,
    pub port: Option<u64>,
    pub data: Option<String>,
    pub since: Option<String>,
    pub queue: Option<Queue>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Queue {
    pub exists: Option<bool>,
    pub readable: Option<bool>,
    /// Entries by state, sorted by state.
    pub counts: Vec<(String, u64)>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ollama {
    pub url: Option<String>,
    pub reachable: Option<bool>,
    /// Names of the loaded models.
    pub loaded: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Warning {
    /// `status.*`; a code this build does not know is kept as it is.
    pub code: String,
    /// Name and value as text, sorted by name.
    pub params: Vec<(String, String)>,
}

/// How `gvrun` is run.
#[derive(Debug, Clone)]
pub struct Grun {
    program: PathBuf,
    /// Run when `program` is not found.
    fallback: Option<PathBuf>,
    deadline: Duration,
}

impl Default for Grun {
    fn default() -> Self {
        Grun::with_fallback(PROGRAM, FALLBACK)
    }
}

impl Grun {
    /// `program` is a path, or a name looked up on `PATH`. It has no fallback.
    pub fn new(program: impl Into<PathBuf>) -> Self {
        Grun {
            program: program.into(),
            fallback: None,
            deadline: DEADLINE,
        }
    }

    /// Like [`Grun::new`], but `fallback` is run when `program` is not found.
    pub fn with_fallback(program: impl Into<PathBuf>, fallback: impl Into<PathBuf>) -> Self {
        Grun {
            fallback: Some(fallback.into()),
            ..Grun::new(program)
        }
    }

    pub fn with_deadline(mut self, deadline: Duration) -> Self {
        self.deadline = deadline;
        self
    }

    /// Runs `<program> status --json` and reads its report. The fallback is run only when the program is not found:
    /// any other failure is reported as it is.
    pub fn probe(&self) -> GpuState {
        if cfg!(windows) {
            return GpuState::Unsupported;
        }
        let mut ran = self.run(&self.program);
        if let (Err(GpuState::NotInstalled), Some(fallback)) = (&ran, &self.fallback) {
            ran = self.run(fallback);
        }
        match ran {
            Ok(report) => match parse(&report) {
                Ok(status) => GpuState::Read(Box::new(status)),
                Err(reason) => GpuState::Unreadable(reason),
            },
            Err(state) => state,
        }
    }

    /// The standard output of a run that exited with zero.
    fn run(&self, program: &Path) -> Result<Vec<u8>, GpuState> {
        let mut command = Command::new(program);
        command
            .args(["status", "--json"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let deadline = Instant::now() + self.deadline;
        let (mut child, group) =
            platform::spawn(&mut command).map_err(|error| match error.kind() {
                ErrorKind::NotFound => GpuState::NotInstalled,
                kind => GpuState::Unreadable(Unreadable::Io(kind)),
            })?;
        drop(command);
        let out = read_capped(child.stdout.take().expect("piped"), MAX_STDOUT + 1, false);
        let err = read_capped(child.stderr.take().expect("piped"), MAX_STDERR, true);

        let mut report = None;
        let ended: Result<ExitStatus, Unreadable> = loop {
            if report.is_none() {
                match out.try_recv() {
                    Ok(bytes) if bytes.len() as u64 > MAX_STDOUT => {
                        break Err(Unreadable::TooLarge);
                    }
                    Ok(bytes) => report = Some(bytes),
                    Err(TryRecvError::Empty) => {}
                    Err(TryRecvError::Disconnected) => report = Some(Vec::new()),
                }
            }
            match child.try_wait() {
                Ok(Some(status)) => break Ok(status),
                Ok(None) => {}
                Err(error) => break Err(Unreadable::Io(error.kind())),
            }
            if Instant::now() >= deadline {
                break Err(Unreadable::TimedOut);
            }
            thread::sleep(TICK);
        };
        // Also after a clean exit: what it left behind may hold the pipes.
        group.kill();
        if ended.is_err() {
            let _ = child.kill();
            let _ = child.wait();
        }
        let status = ended.map_err(GpuState::Unreadable)?;
        if !status.success() {
            let text = err.recv_timeout(DRAIN_GRACE).unwrap_or_default();
            let stderr = String::from_utf8_lossy(&text)
                .lines()
                .rev()
                .map(str::trim)
                .find(|line| !line.is_empty())
                .map(str::to_owned);
            return Err(GpuState::Unreadable(Unreadable::Exit {
                code: status.code(),
                stderr,
            }));
        }
        let report = match report {
            Some(report) => report,
            // A process that left the group can hold the pipe for ever: the reader is left behind.
            None => out
                .recv_timeout(DRAIN_GRACE)
                .map_err(|_| GpuState::Unreadable(Unreadable::TimedOut))?,
        };
        if report.len() as u64 > MAX_STDOUT {
            return Err(GpuState::Unreadable(Unreadable::TooLarge));
        }
        Ok(report)
    }
}

/// Reads up to `cap` bytes of `pipe` on its own thread and sends them; with `drain`, the rest is read and dropped so
/// that the writer never blocks.
fn read_capped(mut pipe: impl Read + Send + 'static, cap: u64, drain: bool) -> Receiver<Vec<u8>> {
    let (send, receive) = mpsc::channel();
    thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = pipe.by_ref().take(cap).read_to_end(&mut bytes);
        if drain {
            let _ = io::copy(&mut pipe, &mut io::sink());
        }
        let _ = send.send(bytes);
    });
    receive
}

fn parse(report: &[u8]) -> Result<Status, Unreadable> {
    let report: Value = serde_json::from_slice(report).map_err(|_| Unreadable::Malformed)?;
    if !report.is_object() {
        return Err(Unreadable::Malformed);
    }
    let schema = report.get("schema").and_then(Value::as_str);
    if !schema.is_some_and(|schema| SCHEMAS.contains(&schema)) {
        return Err(Unreadable::Schema(schema.map(str::to_owned)));
    }
    let resources = report
        .get("resources")
        .and_then(Value::as_object)
        .ok_or(Unreadable::Malformed)?;
    let gpu = resources
        .get("gpu")
        .filter(|gpu| gpu.is_object())
        .ok_or(Unreadable::Malformed)?;
    let mut others: Vec<Resource> = resources
        .iter()
        .filter(|(name, _)| *name != "gpu")
        .map(|(name, value)| resource(name, value))
        .collect();
    others.sort_by(|a, b| (a.name != "cpu", &a.name).cmp(&(b.name != "cpu", &b.name)));
    let ollama = report.get("ollama").map(|ollama| Ollama {
        url: text(ollama, "url"),
        reachable: flag(ollama, "reachable"),
        loaded: strings(ollama, "loaded"),
    });
    Ok(Status {
        gpu: Gpu {
            busy: flag(gpu, "busy"),
            holder: gpu.get("holder").map(holder).unwrap_or_default(),
            waits: list(gpu, "waits").map(wait).collect(),
        },
        resources: others,
        apps: list(&report, "apps").map(app).collect(),
        ollama: ollama.unwrap_or_default(),
        warnings: list(&report, "warnings").filter_map(warning).collect(),
    })
}

fn resource(name: &str, value: &Value) -> Resource {
    Resource {
        name: name.to_owned(),
        capacity: number(value, "capacity"),
        slots: list(value, "slots")
            .map(|slot| Slot {
                slot: number(slot, "slot"),
                busy: flag(slot, "busy"),
                holder: slot.get("holder").filter(|h| h.is_object()).map(holder),
            })
            .collect(),
        waits: list(value, "waits").map(wait).collect(),
    }
}

fn holder(value: &Value) -> Holder {
    Holder {
        app: text(value, "app"),
        pid: number(value, "pid"),
        entry: value.get("entry").and_then(scalar),
        since: text(value, "since"),
    }
}

fn wait(value: &Value) -> Wait {
    Wait {
        app: text(value, "app"),
        pid: number(value, "pid"),
        resource: text(value, "resource"),
        entry: value.get("entry").and_then(scalar),
        since: text(value, "since"),
    }
}

fn app(value: &Value) -> App {
    let queue = value.get("queue").filter(|queue| queue.is_object());
    let mut counts: Vec<(String, u64)> = queue
        .and_then(|queue| queue.get("counts"))
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .filter_map(|(state, count)| Some((state.clone(), count.as_u64()?)))
        .collect();
    counts.sort();
    App {
        app: text(value, "app"),
        pid: number(value, "pid"),
        roles: strings(value, "roles"),
        port: number(value, "port"),
        data: text(value, "data"),
        since: text(value, "since"),
        queue: queue.map(move |queue| Queue {
            exists: flag(queue, "exists"),
            readable: flag(queue, "readable"),
            counts,
        }),
    }
}

/// A warning without a code says nothing.
fn warning(value: &Value) -> Option<Warning> {
    let code = text(value, "code")?;
    let mut params: Vec<(String, String)> = value
        .get("params")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .filter_map(|(name, value)| {
            let value = scalar(value).or_else(|| (!value.is_null()).then(|| value.to_string()))?;
            Some((name.clone(), value))
        })
        .collect();
    params.sort();
    Some(Warning { code, params })
}

/// A string, number or boolean as text.
fn scalar(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(flag) => Some(flag.to_string()),
        _ => None,
    }
}

fn text(value: &Value, key: &str) -> Option<String> {
    value.get(key)?.as_str().map(str::to_owned)
}

fn number(value: &Value, key: &str) -> Option<u64> {
    value.get(key)?.as_u64()
}

fn flag(value: &Value, key: &str) -> Option<bool> {
    value.get(key)?.as_bool()
}

/// The items of an array field; none when it is not one.
fn list<'a>(value: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    value
        .get(key)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
}

fn strings(value: &Value, key: &str) -> Vec<String> {
    list(value, key)
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
}
