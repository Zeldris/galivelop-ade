//! Running one Git job per workspace.
//!
//! A job is a child process that leads its own process group (on Windows, is held in a job object), so that
//! [`Job::cancel`] kills it with everything it started. Its stdout and stderr share one pipe, so their lines arrive
//! in the order they were written, and are handed over with ANSI escapes removed.

use std::collections::{HashMap, VecDeque};
use std::error::Error;
use std::fmt;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use crate::git::check::CheckReport;
use crate::git::merge::MergeCommit;

/// How many of the last lines a result keeps.
pub const LAST_LINES: usize = 200;

/// A longer line is handed over in pieces of about this size.
pub const MAX_LINE_BYTES: usize = 16 * 1024;

/// How long the output of an exited job is still read: a process it left behind may hold the pipe open.
const DRAIN_GRACE: Duration = Duration::from_secs(1);

const TICK: Duration = Duration::from_millis(20);

/// What a job tells its handler.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JobEvent {
    /// A line of output, without its line ending or ANSI escapes. A `\r` ends a line too (progress reports).
    Line(String),
    /// The job is over and its workspace is free: the last event.
    Done(JobResult),
}

/// How a job ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobResult {
    /// `None` when the system could not say, or when the job stopped between two of its steps (its last line says
    /// why).
    pub status: Option<ExitStatus>,
    /// Whether it was cancelled while it ran.
    pub cancelled: bool,
    /// The last [`LAST_LINES`] lines of output.
    pub last_lines: Vec<String>,
}

impl JobResult {
    /// Whether it ran to the end and exited successfully.
    pub fn success(&self) -> bool {
        !self.cancelled && self.status.is_some_and(|status| status.success())
    }
}

/// Why a job did not start.
#[derive(Debug)]
pub enum JobError {
    /// The workspace already runs a job.
    Busy { running: String },
    /// The process of the job could not be started.
    Spawn { name: String, source: io::Error },
}

impl fmt::Display for JobError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Busy { running } => {
                write!(f, "`{running}` is already running in this workspace")
            }
            Self::Spawn { name, source } => write!(f, "could not start `{name}`: {source}"),
        }
    }
}

impl Error for JobError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Spawn { source, .. } => Some(source),
            Self::Busy { .. } => None,
        }
    }
}

type Running = Arc<Mutex<HashMap<PathBuf, String>>>;

/// What is remembered of each workspace between its jobs. Clones share it.
#[derive(Debug)]
pub(crate) struct Memory<T>(Arc<Mutex<HashMap<PathBuf, T>>>);

impl<T> Clone for Memory<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T> Default for Memory<T> {
    fn default() -> Self {
        Self(Arc::default())
    }
}

impl<T: Clone> Memory<T> {
    pub(crate) fn get(&self, workspace: &Path) -> Option<T> {
        lock(&self.0).get(&key(workspace)).cloned()
    }

    /// `None` forgets it.
    pub(crate) fn set(&self, workspace: &Path, value: Option<T>) {
        let mut values = lock(&self.0);
        match value {
            Some(value) => values.insert(key(workspace), value),
            None => values.remove(&key(workspace)),
        };
    }
}

/// The jobs of the workspaces, at most one each. Clones share them.
#[derive(Debug, Clone, Default)]
pub struct Jobs {
    running: Running,
    /// The merge commit made by each workspace's last merge job.
    pub(crate) merges: Memory<MergeCommit>,
    /// The closing line of each workspace's last check.
    pub(crate) checks: Memory<CheckReport>,
}

/// A workspace taken by a job; dropping it frees the workspace.
struct Slot {
    running: Running,
    workspace: PathBuf,
}

impl Drop for Slot {
    fn drop(&mut self) {
        lock(&self.running).remove(&self.workspace);
    }
}

/// One spelling of a workspace, so that two paths to a folder are one workspace.
fn key(workspace: &Path) -> PathBuf {
    fs::canonicalize(workspace).unwrap_or_else(|_| workspace.to_path_buf())
}

impl Jobs {
    /// No job running.
    pub fn new() -> Self {
        Self::default()
    }

    /// The name of the job `workspace` runs.
    pub fn running(&self, workspace: &Path) -> Option<String> {
        lock(&self.running).get(&key(workspace)).cloned()
    }

    /// Runs `command` as the job of `workspace`, called `name` in messages. The command keeps its program,
    /// arguments, folder and environment; its standard input is null. `handler` gets each line and then
    /// [`JobEvent::Done`], on threads of the job; it must not wait for the job.
    pub fn start(
        &self,
        workspace: &Path,
        name: impl Into<String>,
        command: Command,
        handler: impl FnMut(JobEvent) + Send + 'static,
    ) -> Result<Job, JobError> {
        self.start_steps(workspace, name, command, None, handler)
    }

    /// As [`Self::start`], and once `command` succeeds, `next` runs on a thread of the job and gives the second step
    /// of the same job, or the reason it stops there (a failed result whose last line it is). Cancelling between the
    /// two steps starts no second step.
    pub(crate) fn start_steps(
        &self,
        workspace: &Path,
        name: impl Into<String>,
        command: Command,
        next: Option<Next>,
        handler: impl FnMut(JobEvent) + Send + 'static,
    ) -> Result<Job, JobError> {
        let name = name.into();
        let workspace = key(workspace);
        let slot = {
            let mut running = lock(&self.running);
            if let Some(other) = running.get(&workspace) {
                return Err(JobError::Busy {
                    running: other.clone(),
                });
            }
            running.insert(workspace.clone(), name.clone());
            Slot {
                running: self.running.clone(),
                workspace,
            }
        };
        let spawn = |source| JobError::Spawn {
            name: name.clone(),
            source,
        };
        let (child, group, reader) = spawn_piped(command).map_err(spawn)?;

        let shared = Arc::new(Shared {
            control: Mutex::new(Control {
                child,
                group,
                exited: false,
                between: false,
                cancelled: false,
                finished: false,
            }),
            sink: Mutex::new(Sink {
                handler: Some(Box::new(handler)),
                line: Vec::new(),
                after_return: false,
                last: VecDeque::new(),
            }),
            result: Mutex::new(None),
            finished: Condvar::new(),
        });
        let closed = read_on(reader, shared.clone());
        let supervised = shared.clone();
        thread::spawn(move || supervise(&supervised, closed, slot, next));
        Ok(Job(shared))
    }
}

/// The second step of a job: its command, or why the job stops before it.
pub(crate) type Next = Box<dyn FnOnce() -> Result<Command, String> + Send>;

/// Starts `command` with its standard output and error into one pipe, whose reading end comes back.
fn spawn_piped(mut command: Command) -> io::Result<(Child, platform::Group, io::PipeReader)> {
    let (reader, writer) = io::pipe()?;
    command
        .stdin(Stdio::null())
        .stdout(writer.try_clone()?)
        .stderr(writer);
    let (child, group) = platform::spawn(&mut command)?;
    // The command holds the writing ends of the pipe: the output would never end.
    drop(command);
    Ok((child, group, reader))
}

/// Reads `reader` into the sink of `shared` on a thread; the channel disconnects at the end of the output.
fn read_on(reader: io::PipeReader, shared: Arc<Shared>) -> Receiver<()> {
    let (open, closed) = mpsc::channel::<()>();
    thread::spawn(move || {
        read_output(reader, &shared);
        drop(open);
    });
    closed
}

struct Control {
    child: Child,
    group: platform::Group,
    /// The child was reaped.
    exited: bool,
    /// Between two steps: no process runs, and a cancel stops the job.
    between: bool,
    cancelled: bool,
    /// The result is settled: there is nothing left to cancel.
    finished: bool,
}

type Handler = Box<dyn FnMut(JobEvent) + Send>;

/// Splits the output into lines and hands them over.
struct Sink {
    /// `None` once the job is over: what a process left behind still writes is dropped.
    handler: Option<Handler>,
    line: Vec<u8>,
    /// The last byte was a `\r`: a `\n` next belongs to it.
    after_return: bool,
    last: VecDeque<String>,
}

impl Sink {
    fn push(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            let after_return = std::mem::replace(&mut self.after_return, byte == b'\r');
            match byte {
                b'\n' if after_return => {}
                b'\n' | b'\r' => self.emit(),
                _ => {
                    // Not before a UTF-8 continuation byte, which would cut a character in two.
                    let full = self.line.len() >= MAX_LINE_BYTES;
                    if full && (byte & 0xC0 != 0x80 || self.line.len() >= MAX_LINE_BYTES + 3) {
                        self.emit();
                    }
                    self.line.push(byte);
                }
            }
        }
    }

    fn emit(&mut self) {
        let line = strip_ansi(&String::from_utf8_lossy(&self.line));
        self.line.clear();
        if self.last.len() == LAST_LINES {
            self.last.pop_front();
        }
        self.last.push_back(line.clone());
        if let Some(handler) = self.handler.as_mut() {
            handler(JobEvent::Line(line));
        }
    }
}

/// `text` without its ANSI escape sequences; a sequence cut short is dropped to the end.
fn strip_ansi(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(character) = chars.next() {
        if character != '\u{1b}' {
            plain.push(character);
            continue;
        }
        match chars.next() {
            // Control sequence: parameters and intermediates up to a final byte.
            Some('[') => {
                chars.find(|c| ('\u{40}'..='\u{7e}').contains(c));
            }
            // Strings (OSC, DCS and the like), up to BEL or `ESC \`.
            Some(']' | 'P' | 'X' | '^' | '_') => {
                while let Some(c) = chars.next() {
                    if c == '\u{7}' {
                        break;
                    }
                    if c == '\u{1b}' {
                        chars.next();
                        break;
                    }
                }
            }
            // Intermediates and a final byte, as in `ESC ( B`.
            Some(' '..='/') => {
                chars.find(|c| !(' '..='/').contains(c));
            }
            // A two-character sequence, or an escape at the end.
            _ => {}
        }
    }
    plain
}

struct Shared {
    control: Mutex<Control>,
    sink: Mutex<Sink>,
    result: Mutex<Option<JobResult>>,
    finished: Condvar,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn read_output(mut output: impl Read, shared: &Shared) {
    let mut buffer = [0; 4096];
    loop {
        match output.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => {
                let mut sink = lock(&shared.sink);
                // Read on and drop it after the end: closing the pipe would break whoever still writes.
                if sink.handler.is_some() {
                    sink.push(&buffer[..read]);
                }
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => break,
        }
    }
}

/// Publishes the result when dropped, so that a handler that panics does not leave [`Job::wait`] waiting.
struct Publish<'a>(&'a Shared, JobResult);

impl Drop for Publish<'_> {
    fn drop(&mut self) {
        *lock(&self.0.result) = Some(self.1.clone());
        self.0.finished.notify_all();
    }
}

/// Waits for the process and the end of its output, frees the workspace and reports.
fn supervise(shared: &Arc<Shared>, mut closed: Receiver<()>, slot: Slot, mut next: Option<Next>) {
    let status = loop {
        let status = loop {
            {
                // Reaped under the lock, so that a cancel knows whether it still runs.
                let mut control = lock(&shared.control);
                match control.child.try_wait() {
                    Ok(None) => {}
                    result => {
                        control.exited = true;
                        control.between = next.is_some();
                        break result.ok().flatten();
                    }
                }
            }
            thread::sleep(TICK);
        };
        // The channel disconnects at the end of the output. If something left behind holds the pipe past the grace,
        // what came so far is the output.
        let _ = closed.recv_timeout(DRAIN_GRACE);
        let Some(step) = next.take() else {
            break status;
        };
        if lock(&shared.control).cancelled || !status.is_some_and(|status| status.success()) {
            break status;
        }
        let command = step();
        let mut control = lock(&shared.control);
        control.between = false;
        if control.cancelled {
            break status;
        }
        let started = command.and_then(|command| {
            spawn_piped(command).map_err(|error| format!("could not start the next step: {error}"))
        });
        match started {
            Ok((child, group, reader)) => {
                control.child = child;
                control.group = group;
                control.exited = false;
                drop(control);
                closed = read_on(reader, shared.clone());
            }
            Err(reason) => {
                drop(control);
                lock(&shared.sink).push(format!("{reason}\n").as_bytes());
                break None;
            }
        }
    };
    let (handler, last_lines) = {
        let mut sink = lock(&shared.sink);
        if !sink.line.is_empty() {
            sink.emit();
        }
        (sink.handler.take(), sink.last.iter().cloned().collect())
    };
    let cancelled = {
        let mut control = lock(&shared.control);
        control.finished = true;
        control.cancelled
    };
    let result = JobResult {
        status,
        cancelled,
        last_lines,
    };
    drop(slot);
    let _publish = Publish(shared, result.clone());
    if let Some(mut handler) = handler {
        handler(JobEvent::Done(result));
    }
}

/// A started job. Clones share it; dropping it leaves the job running.
#[derive(Clone)]
pub struct Job(Arc<Shared>);

impl Job {
    /// Kills the job's process and every process it started, without waiting. Nothing once the job is over.
    pub fn cancel(&self) {
        let mut control = lock(&self.0.control);
        if control.finished {
            return;
        }
        // An exited process is not "cancelled", but what it left holding the output is still killed.
        control.cancelled |= !control.exited || control.between;
        control.group.kill();
        if !control.exited {
            let _ = control.child.kill();
        }
    }

    /// The result, once the job is over and its handler has had [`JobEvent::Done`]. Not from the handler.
    pub fn wait(&self) -> JobResult {
        let mut result = lock(&self.0.result);
        loop {
            if let Some(result) = result.as_ref() {
                return result.clone();
            }
            result = self
                .0
                .finished
                .wait(result)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }
}

#[cfg(unix)]
pub(crate) mod platform {
    use std::io;
    use std::os::unix::process::CommandExt;
    use std::process::{Child, Command};

    /// The process group the job's process leads.
    pub(crate) struct Group(Option<i32>);

    pub(crate) fn spawn(command: &mut Command) -> io::Result<(Child, Group)> {
        let child = command.process_group(0).spawn()?;
        let group = Group(i32::try_from(child.id()).ok());
        Ok((child, group))
    }

    impl Group {
        pub(crate) fn kill(&self) {
            if let Some(group) = self.0 {
                // SAFETY: `kill` takes plain integers; a negative pid signals the group.
                unsafe {
                    libc::kill(-group, libc::SIGKILL);
                }
            }
        }
    }
}

#[cfg(windows)]
pub(crate) mod platform {
    use std::io;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::os::windows::process::CommandExt;
    use std::process::{Child, Command};
    use std::ptr;

    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
    };
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, TerminateJobObject,
    };
    use windows_sys::Win32::System::Threading::{
        CREATE_NO_WINDOW, CREATE_SUSPENDED, OpenThread, ResumeThread, THREAD_SUSPEND_RESUME,
    };

    /// The job object holding the job's process and what it starts. Closing it kills nothing, as on Unix.
    pub(crate) struct Group(OwnedHandle);

    pub(crate) fn spawn(command: &mut Command) -> io::Result<(Child, Group)> {
        // SAFETY: no security attributes and no name.
        let handle = unsafe { CreateJobObjectW(ptr::null(), ptr::null()) };
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: a new handle that nothing else owns.
        let group = Group(unsafe { OwnedHandle::from_raw_handle(handle) });
        // Suspended until it is in the job object, so that nothing it starts is left outside.
        // CREATE_NO_WINDOW: a windowed app must not flash a console.
        let mut child = command
            .creation_flags(CREATE_SUSPENDED | CREATE_NO_WINDOW)
            .spawn()?;
        // SAFETY: both handles are open.
        let assigned =
            unsafe { AssignProcessToJobObject(group.0.as_raw_handle(), child.as_raw_handle()) };
        let started = if assigned == 0 {
            Err(io::Error::last_os_error())
        } else {
            resume(child.id())
        };
        if let Err(error) = started {
            let _ = child.kill();
            let _ = child.wait();
            return Err(error);
        }
        Ok((child, group))
    }

    /// Resumes the threads of `process`: the standard library does not give the handle of the first one.
    fn resume(process: u32) -> io::Result<()> {
        // SAFETY: a snapshot of every thread of the system.
        let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) };
        if snapshot == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: a new handle that nothing else owns.
        let snapshot = unsafe { OwnedHandle::from_raw_handle(snapshot) };
        let mut entry = THREADENTRY32 {
            dwSize: size_of::<THREADENTRY32>() as u32,
            ..THREADENTRY32::default()
        };
        let mut resumed = false;
        // SAFETY: an open snapshot and an entry with its size set.
        let mut more = unsafe { Thread32First(snapshot.as_raw_handle(), &mut entry) };
        while more != 0 {
            if entry.th32OwnerProcessID == process {
                // SAFETY: plain integers; a null result is checked.
                let thread = unsafe { OpenThread(THREAD_SUSPEND_RESUME, 0, entry.th32ThreadID) };
                if !thread.is_null() {
                    // SAFETY: a new handle that nothing else owns.
                    let thread = unsafe { OwnedHandle::from_raw_handle(thread) };
                    // SAFETY: an open thread handle; `u32::MAX` is its failure.
                    resumed |= unsafe { ResumeThread(thread.as_raw_handle()) } != u32::MAX;
                }
            }
            // SAFETY: as for `Thread32First`.
            more = unsafe { Thread32Next(snapshot.as_raw_handle(), &mut entry) };
        }
        if resumed {
            Ok(())
        } else {
            Err(io::Error::other("the new process could not be resumed"))
        }
    }

    impl Group {
        pub(crate) fn kill(&self) {
            // SAFETY: an open job object handle.
            unsafe {
                TerminateJobObject(self.0.as_raw_handle(), 1);
            }
        }
    }
}
