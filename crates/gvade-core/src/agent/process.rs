//! A child process that talks in lines on its stdin and stdout, with no protocol of its own: one thread reads the
//! lines, writes go under a lock, stderr is kept only as a short tail, and closing ends the process.

use std::fmt;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::process::{Child, ChildStdin, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, TryLockError};
use std::thread;
use std::time::{Duration, Instant};

/// How long a closed process has to exit by itself before it is killed, with every process of its group.
pub const CLOSE_GRACE: Duration = Duration::from_secs(5);

/// How much of the end of stderr is kept.
pub const STDERR_TAIL_BYTES: usize = 4096;

/// How long the output of an exited process is still read: a process it left behind may hold the pipes open.
const DRAIN_GRACE: Duration = Duration::from_secs(1);

const TICK: Duration = Duration::from_millis(20);

/// How a process ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessEnd {
    /// `None` when the system could not say.
    pub status: Option<ExitStatus>,
    /// Whether it had to be killed.
    pub killed: bool,
    /// The last lines of its stderr, at most [`STDERR_TAIL_BYTES`].
    pub stderr_tail: String,
}

impl fmt::Display for ProcessEnd {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the agent process ended")?;
        if self.killed {
            f.write_str(", killed after it did not exit")?;
        }
        if let Some(status) = self.status {
            write!(f, " ({status})")?;
        }
        let tail = self.stderr_tail.trim_end();
        if !tail.is_empty() {
            write!(f, "; its last output: {tail}")?;
        }
        Ok(())
    }
}

/// Receives what a process says, on the thread that reads it. It must not wait for the process to end.
pub trait LineHandler: Send + 'static {
    /// A line of stdout without its line ending; `number` starts at 1.
    fn line(&mut self, number: usize, line: &[u8], input: &ProcessInput);
    /// The process is gone: the last call.
    fn ended(self: Box<Self>, end: ProcessEnd);
}

#[derive(Default)]
struct InputState {
    stdin: Mutex<Option<ChildStdin>>,
    close_requested: AtomicBool,
}

/// Writes to a process and asks for its end. Clones share it.
#[derive(Clone)]
pub struct ProcessInput(Arc<InputState>);

impl ProcessInput {
    /// Writes `line` and a line ending to the process's stdin.
    pub fn write_line(&self, line: &str) -> io::Result<()> {
        if line.contains('\n') {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "a line to the process cannot contain a newline",
            ));
        }
        let closed = || {
            io::Error::new(
                io::ErrorKind::BrokenPipe,
                "the input of the process is closed",
            )
        };
        let mut stdin = lock(&self.0.stdin);
        if self.0.close_requested.load(Ordering::SeqCst) {
            return Err(closed());
        }
        let stdin = stdin.as_mut().ok_or_else(closed)?;
        stdin.write_all(line.as_bytes())?;
        stdin.write_all(b"\n")?;
        stdin.flush()
    }

    /// Asks for the process to end, without waiting: stdin is closed, and its group is killed after [`CLOSE_GRACE`].
    pub fn request_close(&self) {
        self.0.close_requested.store(true, Ordering::SeqCst);
    }

    fn close_requested(&self) -> bool {
        self.0.close_requested.load(Ordering::SeqCst)
    }

    /// Closes stdin unless a write holds it; killing the process frees such a write.
    fn try_close_stdin(&self) {
        match self.0.stdin.try_lock() {
            Ok(mut stdin) => drop(stdin.take()),
            Err(TryLockError::Poisoned(stdin)) => drop(stdin.into_inner().take()),
            Err(TryLockError::WouldBlock) => {}
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

type Handler = Arc<Mutex<Option<Box<dyn LineHandler>>>>;

/// Set once the handler has had its last call.
#[derive(Default)]
struct Done {
    end: Mutex<Option<ProcessEnd>>,
    changed: Condvar,
}

/// Publishes the end when dropped, so that a handler that panics does not leave [`ChildProcess::close`] waiting.
struct Publish<'a>(&'a Done, ProcessEnd);

impl Drop for Publish<'_> {
    fn drop(&mut self) {
        *lock(&self.0.end) = Some(self.1.clone());
        self.0.changed.notify_all();
    }
}

/// A running child process. Dropping it asks for its end without waiting.
pub struct ChildProcess {
    input: ProcessInput,
    done: Arc<Done>,
}

impl ChildProcess {
    /// Runs `command` with its three standard streams piped, and hands its lines to `handler`. On Unix it leads a
    /// process group of its own, so the signals of a terminal do not reach it.
    pub fn spawn(mut command: Command, handler: impl LineHandler) -> io::Result<Self> {
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let input = ProcessInput(Arc::new(InputState {
            stdin: Mutex::new(child.stdin.take()),
            ..InputState::default()
        }));
        let handler: Handler = Arc::new(Mutex::new(Some(Box::new(handler))));
        let tail = Arc::new(Mutex::new(Tail::default()));
        let done = Arc::new(Done::default());
        // Each reader drops its sender when its stream ends.
        let (stdout_open, stdout_closed) = mpsc::channel();
        let (stderr_open, stderr_closed) = mpsc::channel();
        if let Some(stdout) = child.stdout.take() {
            let (handler, input) = (handler.clone(), input.clone());
            thread::spawn(move || read_lines(stdout, &handler, &input, stdout_open));
        }
        if let Some(stderr) = child.stderr.take() {
            let tail = tail.clone();
            thread::spawn(move || read_tail(stderr, &tail, stderr_open));
        }
        let supervisor = Supervisor {
            child,
            input: input.clone(),
            handler,
            tail,
            done: done.clone(),
        };
        thread::spawn(move || supervisor.run(stdout_closed, stderr_closed));
        Ok(Self { input, done })
    }

    /// The writing side.
    pub fn input(&self) -> ProcessInput {
        self.input.clone()
    }

    /// Closes stdin, kills the process and its group if it is still running after [`CLOSE_GRACE`], and returns once
    /// the handler has had its end. It must not be called from the handler.
    pub fn close(&self) -> ProcessEnd {
        self.input.request_close();
        let mut end = lock(&self.done.end);
        loop {
            if let Some(end) = end.as_ref() {
                return end.clone();
            }
            end = self
                .done
                .changed
                .wait(end)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }
}

impl Drop for ChildProcess {
    fn drop(&mut self) {
        self.input.request_close();
    }
}

fn read_lines(stdout: impl Read, handler: &Handler, input: &ProcessInput, _open: Sender<()>) {
    let mut reader = BufReader::new(stdout);
    let mut line = Vec::new();
    for number in 1.. {
        line.clear();
        match reader.read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        let text = line.strip_suffix(b"\n").unwrap_or(&line);
        let text = text.strip_suffix(b"\r").unwrap_or(text);
        match lock(handler).as_mut() {
            Some(handler) => handler.line(number, text, input),
            None => break,
        }
    }
}

/// The last bytes of a stream.
#[derive(Default)]
struct Tail {
    bytes: Vec<u8>,
    cut: bool,
}

impl Tail {
    fn push(&mut self, bytes: &[u8]) {
        self.bytes.extend_from_slice(bytes);
        if let Some(excess) = self.bytes.len().checked_sub(STDERR_TAIL_BYTES)
            && excess > 0
        {
            self.bytes.drain(..excess);
            self.cut = true;
        }
    }

    /// The tail as text of at most [`STDERR_TAIL_BYTES`], starting at a whole line when there is one.
    fn text(&self) -> String {
        let mut bytes = &self.bytes[..];
        if self.cut
            && let Some(newline) = bytes.iter().position(|&byte| byte == b'\n')
            && newline + 1 < bytes.len()
        {
            bytes = &bytes[newline + 1..];
        }
        let text = String::from_utf8_lossy(bytes);
        // Replacing bytes that are not UTF-8 can make the text longer than the bytes.
        let mut start = text.len().saturating_sub(STDERR_TAIL_BYTES);
        while !text.is_char_boundary(start) {
            start += 1;
        }
        text[start..].to_owned()
    }
}

fn read_tail(mut stderr: impl Read, tail: &Mutex<Tail>, _open: Sender<()>) {
    let mut buffer = [0; 1024];
    loop {
        match stderr.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => lock(tail).push(&buffer[..read]),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => break,
        }
    }
}

/// Kills the processes that `leader` started along with it: a shim's real program, the commands of an agent. It only
/// tries: the direct kill of `leader` follows.
pub(super) fn kill_group(leader: u32) {
    #[cfg(unix)]
    let mut command = {
        // The shell's own `kill`: the `kill` programs differ in how they read a negative id.
        let mut command = Command::new("/bin/sh");
        command.args(["-c", r#"kill -s KILL -- "-$1""#, "sh"]);
        command
    };
    #[cfg(windows)]
    let mut command = {
        use std::os::windows::process::CommandExt;
        let mut command = Command::new("taskkill");
        command.args(["/T", "/F", "/PID"]);
        // CREATE_NO_WINDOW: a windowed app must not flash a console.
        // brand: allowed, a Windows process creation flag, not a colour
        command.creation_flags(0x0800_0000);
        command
    };
    command
        .arg(leader.to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let _ = command.status();
}

struct Supervisor {
    child: Child,
    input: ProcessInput,
    handler: Handler,
    tail: Arc<Mutex<Tail>>,
    done: Arc<Done>,
}

impl Supervisor {
    /// Waits for the process to exit, closing and killing it when asked, then gives the handler its end.
    fn run(mut self, stdout_closed: Receiver<()>, stderr_closed: Receiver<()>) {
        let mut deadline = None;
        let mut killed = false;
        let status = loop {
            match self.child.try_wait() {
                Ok(Some(status)) => break Some(status),
                Ok(None) => {}
                Err(_) => break None,
            }
            if self.input.close_requested() {
                self.input.try_close_stdin();
                let deadline = *deadline.get_or_insert_with(|| Instant::now() + CLOSE_GRACE);
                if !killed && Instant::now() >= deadline {
                    // The group first, while the child is not reaped: its id cannot be another's yet.
                    kill_group(self.child.id());
                    killed = self.child.kill().is_ok();
                }
            }
            // A process that closed its stdout has nothing left to say: it is asked to end.
            match stdout_closed.recv_timeout(TICK) {
                Err(RecvTimeoutError::Timeout) => {}
                Ok(()) | Err(RecvTimeoutError::Disconnected) => {
                    self.input.request_close();
                    thread::sleep(TICK);
                }
            }
        };
        self.input.request_close();
        self.input.try_close_stdin();
        let drained_by = Instant::now() + DRAIN_GRACE;
        for stream in [stdout_closed, stderr_closed] {
            let _ = stream.recv_timeout(drained_by.saturating_duration_since(Instant::now()));
        }
        let end = ProcessEnd {
            status,
            killed,
            stderr_tail: lock(&self.tail).text(),
        };
        let handler = lock(&self.handler).take();
        let _publish = Publish(&self.done, end.clone());
        if let Some(handler) = handler {
            handler.ended(end);
        }
    }
}
