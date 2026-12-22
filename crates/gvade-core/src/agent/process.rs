//! A child process that talks in lines on its stdin and stdout, with no protocol of its own: one thread reads the
//! lines, one writes the queued ones, stderr is kept only as a short tail, and closing ends the process.

use std::collections::VecDeque;
use std::fmt;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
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
    /// Why a write to its stdin failed, so that a line never reached it; `None` if none did.
    pub write_failed: Option<String>,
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
        if let Some(why) = &self.write_failed {
            write!(f, "; writing to it failed: {why}")?;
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

/// The lines on their way to stdin.
#[derive(Default)]
struct Queue {
    /// Each with the moment it was queued; the one being written is no longer here.
    lines: VecDeque<(Instant, Vec<u8>)>,
    /// Since when the line being written waits.
    writing: Option<Instant>,
    close_requested: bool,
    /// Why a write failed.
    failed: Option<String>,
}

#[derive(Default)]
struct InputState {
    queue: Mutex<Queue>,
    changed: Condvar,
}

/// Writes to a process and asks for its end. Clones share it.
#[derive(Clone)]
pub struct ProcessInput(Arc<InputState>);

impl ProcessInput {
    /// Queues `line` and a line ending for the process's stdin, without waiting for the process to read it. Lines
    /// reach it in the order of the calls. It fails once the close was requested or an earlier write failed; a write
    /// that fails later asks for the end of the process.
    pub fn write_line(&self, line: &str) -> io::Result<()> {
        if line.contains('\n') {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "a line to the process cannot contain a newline",
            ));
        }
        let mut bytes = Vec::with_capacity(line.len() + 1);
        bytes.extend_from_slice(line.as_bytes());
        bytes.push(b'\n');
        let mut queue = lock(&self.0.queue);
        if queue.close_requested {
            let mut message = "the input of the process is closed".to_owned();
            if let Some(error) = &queue.failed {
                message = format!("{message} after a failed write: {error}");
            }
            return Err(io::Error::new(io::ErrorKind::BrokenPipe, message));
        }
        queue.lines.push_back((Instant::now(), bytes));
        self.0.changed.notify_all();
        Ok(())
    }

    /// Since when the oldest line not yet written waits, the one being written included; `None` with nothing waiting.
    pub fn waiting_since(&self) -> Option<Instant> {
        let queue = lock(&self.0.queue);
        queue
            .writing
            .or_else(|| queue.lines.front().map(|&(since, _)| since))
    }

    /// Asks for the process to end, without waiting: no more lines are accepted, stdin is closed once the queued ones
    /// are written, and its group is killed after [`CLOSE_GRACE`].
    pub fn request_close(&self) {
        lock(&self.0.queue).close_requested = true;
        self.0.changed.notify_all();
    }

    fn close_requested(&self) -> bool {
        lock(&self.0.queue).close_requested
    }

    /// Gives up on the lines a stuck write holds back, once nothing can free it: nothing waits any more, and the
    /// writer, should its write return, finds no line left and closes stdin. The lines lost count as a failed write.
    fn abandon(&self) {
        let mut queue = lock(&self.0.queue);
        queue.close_requested = true;
        if queue.failed.is_none() && (queue.writing.is_some() || !queue.lines.is_empty()) {
            queue.failed = Some("a process it left behind holds its input".to_owned());
        }
        queue.lines.clear();
        queue.writing = None;
    }

    /// The next line to write, waiting for one; `None` once the close was requested and none is left.
    fn next_line(&self) -> Option<Vec<u8>> {
        let mut queue = lock(&self.0.queue);
        loop {
            if let Some((since, line)) = queue.lines.pop_front() {
                queue.writing = Some(since);
                return Some(line);
            }
            if queue.close_requested {
                return None;
            }
            queue = self
                .0
                .changed
                .wait(queue)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }
}

/// Writes the queued lines and closes stdin when it returns. A failed write drops the lines left and asks for the end.
fn write_lines(mut stdin: impl Write, input: &ProcessInput, _open: Sender<()>) {
    while let Some(line) = input.next_line() {
        let written = stdin.write_all(&line).and_then(|()| stdin.flush());
        let mut queue = lock(&input.0.queue);
        queue.writing = None;
        if let Err(error) = written {
            queue.failed = Some(error.to_string());
            queue.lines.clear();
            queue.close_requested = true;
            break;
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
        let input = ProcessInput(Arc::default());
        let handler: Handler = Arc::new(Mutex::new(Some(Box::new(handler))));
        let tail = Arc::new(Mutex::new(Tail::default()));
        let done = Arc::new(Done::default());
        // Each thread of a stream drops its sender when it is done with it.
        let (stdin_open, stdin_closed) = mpsc::channel();
        let (stdout_open, stdout_closed) = mpsc::channel();
        let (stderr_open, stderr_closed) = mpsc::channel();
        if let Some(stdin) = child.stdin.take() {
            let input = input.clone();
            thread::spawn(move || write_lines(stdin, &input, stdin_open));
        }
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
        thread::spawn(move || supervisor.run(stdin_closed, stdout_closed, stderr_closed));
        Ok(Self { input, done })
    }

    /// The writing side.
    pub fn input(&self) -> ProcessInput {
        self.input.clone()
    }

    /// Closes stdin once the queued lines are written, kills the process and its group if it is still running after
    /// [`CLOSE_GRACE`], and returns once the handler has had its end. It must not be called from the handler.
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
pub(crate) fn kill_group(leader: u32) {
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
    fn run(
        mut self,
        stdin_closed: Receiver<()>,
        stdout_closed: Receiver<()>,
        stderr_closed: Receiver<()>,
    ) {
        let mut deadline = None;
        let mut killed = false;
        let status = loop {
            match self.child.try_wait() {
                Ok(Some(status)) => break Some(status),
                Ok(None) => {}
                Err(_) => break None,
            }
            if self.input.close_requested() {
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
        // A process left behind may hold stdin without reading it: only its end frees a write that is stuck.
        if stdin_closed.recv_timeout(DRAIN_GRACE) == Err(RecvTimeoutError::Timeout) {
            // A killed process had its group killed with it. One that exited by itself is reaped, so its id is pinned
            // only while a member of the group lives, as the holder usually is. The gap left: a holder that left the
            // group leaves it empty, and the id could by then name another group.
            if !killed {
                kill_group(self.child.id());
            }
            if stdin_closed.recv_timeout(DRAIN_GRACE) == Err(RecvTimeoutError::Timeout) {
                self.input.abandon();
            }
        }
        let drained_by = Instant::now() + DRAIN_GRACE;
        for stream in [stdout_closed, stderr_closed] {
            let _ = stream.recv_timeout(drained_by.saturating_duration_since(Instant::now()));
        }
        // The writer records a failure before it lets go of stdin, which was waited for above.
        let write_failed = lock(&self.input.0.queue).failed.clone();
        let end = ProcessEnd {
            write_failed,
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
