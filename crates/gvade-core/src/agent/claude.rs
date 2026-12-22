//! The adapter of Claude Code (Q-142, Q-144, Q-145): `claude` run with `stream-json` on its stdin and stdout, its
//! lines turned into ACP. It never reads `~/.claude` or any credential (ADR 0003).

use std::env;
use std::ffi::OsStr;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;
use std::time::Instant;

use serde_json::{Value, json};

use super::acp::{self, SessionId};
use super::permission::{PermissionDesk, PermissionPolicy};
use super::process::{ChildProcess, LineHandler, ProcessEnd, ProcessInput};
use super::{Agent, AgentError, AgentEvent, Spend, check_session_folder};

/// Who answers when `claude` asks to use a tool.
mod permissions;

/// How a turn ends.
mod turn;

/// What `claude`'s lines become in ACP.
mod updates;

use permissions::Permissions;
use updates::Mapper;

/// The oldest `claude` the adapter accepts: the one its recordings come from (2.1.337, 2026-12-05).
pub const MINIMUM_VERSION: &str = "2.1.337";

/// The program of Claude Code.
pub const PROGRAM: &str = "claude";

/// How long `claude --version` has to answer.
const VERSION_TIMEOUT: Duration = Duration::from_secs(10);

/// The settings `claude` is launched with, as inline JSON (done-when 6 of T8): edits and commands always reach the
/// permission prompt tool, even where the repo's settings allow them, so the ADE's own rules decide.
const SETTINGS: &str =
    r#"{"permissions":{"ask":["Edit","Write","MultiEdit","NotebookEdit","Bash"]}}"#;

/// What `claude` is launched with (done-when 7 of T6, 6 of T8). The ADE never selects a mode that approves calls by
/// itself.
const FLAGS: [&str; 12] = [
    "--output-format",
    "stream-json",
    "--verbose",
    "--input-format",
    "stream-json",
    "--include-partial-messages",
    "--permission-prompt-tool",
    "stdio",
    "--permission-mode",
    updates::LAUNCH_MODE,
    "--settings",
    SETTINGS,
];

/// Claude Code and its one session.
pub struct ClaudeAgent {
    command: Box<dyn FnMut() -> Command + Send>,
    session: Option<Session>,
}

struct Session {
    process: ChildProcess,
    shared: Arc<Shared>,
    desk: PermissionDesk,
    /// How many interrupts have been sent, to name each.
    interrupts: u64,
}

impl ClaudeAgent {
    /// The `claude` found in `PATH`.
    pub fn new() -> Self {
        Self::with_command(|| Command::new(program_in_path()))
    }

    /// The `claude` at `program`, which should be absolute: it is run from the session's folder.
    pub fn at(program: impl Into<PathBuf>) -> Self {
        let program = program.into();
        Self::with_command(move || Command::new(&program))
    }

    /// An agent run with the command `command` builds; the adapter adds its flags and the session's folder.
    pub fn with_command(command: impl FnMut() -> Command + Send + 'static) -> Self {
        Self {
            command: Box::new(command),
            session: None,
        }
    }

    fn session(&self) -> Result<&Session, AgentError> {
        self.session.as_ref().ok_or(AgentError::NotStarted)
    }
}

impl Default for ClaudeAgent {
    fn default() -> Self {
        Self::new()
    }
}

/// What to run for `claude`. Windows only finds `.exe` programs by a bare name, and `claude` may be installed there
/// as a `.cmd` shim.
pub fn program_in_path() -> PathBuf {
    let found = cfg!(windows)
        .then(|| env::var_os("PATH"))
        .flatten()
        .and_then(|path| find_program(&path, &program_names(PROGRAM)));
    // Not found: spawning the bare name reports it.
    found.unwrap_or_else(|| PathBuf::from(PROGRAM))
}

/// The file names `program` is installed under: on Windows an `.exe`, or a `.cmd` shim.
pub(super) fn program_names(program: &str) -> Vec<String> {
    if cfg!(windows) {
        vec![format!("{program}.exe"), format!("{program}.cmd")]
    } else {
        vec![program.to_owned()]
    }
}

/// The first of `names` in the first absolute folder of `path` that has one that can be run: on Unix a file with an
/// execute bit, as the shell finds it.
pub(super) fn find_program(path: &OsStr, names: &[impl AsRef<str>]) -> Option<PathBuf> {
    env::split_paths(path)
        .filter(|folder| folder.is_absolute())
        .flat_map(|folder| names.iter().map(move |name| folder.join(name.as_ref())))
        .find(|candidate| can_run(candidate))
}

fn can_run(candidate: &Path) -> bool {
    let Ok(metadata) = candidate.metadata() else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        metadata.is_file() && metadata.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        metadata.is_file()
    }
}

impl Agent for ClaudeAgent {
    /// Runs `claude --version` and refuses a version below [`MINIMUM_VERSION`], or none, then runs `claude` and
    /// returns at once: it says nothing before the first prompt, so its session id is known only after it.
    fn start_session(
        &mut self,
        cwd: &Path,
        policy: Arc<dyn PermissionPolicy>,
    ) -> Result<Receiver<AgentEvent>, AgentError> {
        if self.session.is_some() {
            return Err(AgentError::AlreadyStarted);
        }
        check_session_folder(cwd)?;
        let version = read_version((self.command)(), cwd)?;
        check_version(version.as_deref(), "in its `--version`").map_err(AgentError::Protocol)?;
        let mut command = (self.command)();
        command.args(FLAGS).current_dir(cwd);
        let program = command.get_program().to_owned();
        let (events, receiver) = mpsc::channel();
        let shared = Arc::new(Shared(Mutex::new(State {
            events: Some(events),
            session_id: None,
            in_turn: false,
            turn: 0,
            cancelled: false,
            cost: None,
            closing: false,
            refused: None,
            ended: None,
        })));
        let desk = PermissionDesk::new(policy);
        let handler = Handler {
            shared: shared.clone(),
            mapper: Mapper::new(cwd.to_owned()),
            desk: desk.clone(),
            permissions: Permissions::new(desk.clone()),
        };
        let process = ChildProcess::spawn(command, handler)
            .map_err(|source| AgentError::launch(program, source))?;
        self.session = Some(Session {
            process,
            shared,
            desk,
            interrupts: 0,
        });
        Ok(receiver)
    }

    fn session_id(&self) -> Option<SessionId> {
        self.session
            .as_ref()
            .and_then(|session| session.shared.lock().session_id.clone())
    }

    fn permission_desk(&self) -> Option<PermissionDesk> {
        self.session.as_ref().map(|session| session.desk.clone())
    }

    fn waiting_since(&self) -> Option<Instant> {
        self.session
            .as_ref()
            .and_then(|session| session.process.input().waiting_since())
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
            state.turn += 1;
            state.cancelled = false;
            // Under the lock, so a request counted for this turn is not answered as one of a cancelled turn before it.
            session.desk.begin_turn();
        }
        let line = json!({
            "type": "user",
            "message": {"role": "user", "content": text},
            "parent_tool_use_id": null
        });
        // Only a refused line fails here: a write that fails later ends the process, and its end closes the turn.
        session
            .process
            .input()
            .write_line(&line.to_string())
            .map_err(|error| {
                session.shared.lock().in_turn = false;
                AgentError::Protocol(format!("could not send the prompt to `claude`: {error}"))
            })
    }

    /// Sends the interrupt and answers every pending permission `cancelled`. Does nothing when no turn is in
    /// progress.
    fn cancel(&mut self) -> Result<(), AgentError> {
        let session = self.session.as_mut().ok_or(AgentError::NotStarted)?;
        {
            let mut state = session.shared.lock();
            state.usable()?;
            if !state.in_turn {
                return Ok(());
            }
            state.cancelled = true;
        }
        session.interrupts += 1;
        let line = json!({
            "type": "control_request",
            "request_id": format!("req_{}_interrupt", session.interrupts),
            "request": {"subtype": "interrupt"}
        });
        // The interrupt goes first, so `claude` knows why its requests come back denied.
        let input = session.process.input();
        session
            .desk
            .cancel_turn_after(|| input.write_line(&line.to_string()))
            .map_err(|error| AgentError::Protocol(format!("could not interrupt `claude`: {error}")))
    }

    /// Does nothing without a session, or when its process has ended already.
    fn close(&mut self) -> Result<(), AgentError> {
        if let Some(session) = &self.session {
            session.shared.lock().closing = true;
            session.process.close();
        }
        Ok(())
    }
}

/// What the caller's thread and the reading thread share.
struct Shared(Mutex<State>);

struct State {
    /// `None` once the end of the process has been sent.
    events: Option<Sender<AgentEvent>>,
    session_id: Option<SessionId>,
    in_turn: bool,
    /// How many prompts have opened a turn: the number of the last one.
    turn: u64,
    /// The last turn was cancelled: by [`Agent::cancel`], or by one of its permissions answered `cancelled`.
    cancelled: bool,
    /// The session's running cost, as `claude` last reported it.
    cost: Option<acp::Cost>,
    /// The session is being closed by us.
    closing: bool,
    /// Why the adapter ended the session.
    refused: Option<String>,
    ended: Option<ProcessEnd>,
}

impl State {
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

    /// Marks the turn number `turn` as cancelled, unless a later one has been opened.
    fn cancel_turn(&mut self, turn: u64) {
        if self.turn == turn {
            self.cancelled = true;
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
}

/// What reads `claude`.
struct Handler {
    shared: Arc<Shared>,
    mapper: Mapper,
    desk: PermissionDesk,
    permissions: Permissions,
}

impl Handler {
    /// Reads one line; the error is why the session cannot go on.
    fn read(&mut self, number: usize, line: &[u8], input: &ProcessInput) -> Result<(), String> {
        let malformed = |reason: &str| {
            format!("line {number} from `claude` is not a stream-json message: {reason}")
        };
        let message: Value =
            serde_json::from_slice(line).map_err(|error| malformed(&error.to_string()))?;
        let kind = message
            .get("type")
            .and_then(Value::as_str)
            .ok_or_else(|| malformed("it is not an object with a `type`"))?;
        match kind {
            "system" => {
                if message["subtype"] == "init" {
                    self.init(&message)?;
                }
                if let Some(update) = self.mapper.mode(&message) {
                    self.shared
                        .lock()
                        .send(AgentEvent::Update(Box::new(update)));
                }
            }
            "stream_event" | "assistant" | "user" => {
                // Mapped before the lock is taken: it may read a file.
                let updates = self.mapper.updates(kind, &message);
                let state = self.shared.lock();
                for update in updates {
                    state.send(AgentEvent::Update(Box::new(update)));
                }
            }
            "result" => self.result(&message),
            "control_request" if message["request"]["subtype"] == "can_use_tool" => self
                .permissions
                .ask(&message, &self.shared, input)
                .map_err(|reason| format!("line {number} from `claude`: {reason}"))?,
            "control_cancel_request" => {
                if let Some(id) = message["request_id"].as_str() {
                    self.permissions.withdraw(id);
                }
            }
            // Other types and subtypes are skipped, and so is the answer to an interrupt: the `result` tells.
            _ => {}
        }
        Ok(())
    }

    /// Ends the turn in progress; a `result` with none open only tells the cost.
    fn result(&self, message: &Value) {
        let mut state = self.shared.lock();
        if let Some(cost) = turn::cost(message) {
            state.cost = Some(cost);
        }
        if !state.in_turn {
            return;
        }
        let Some(outcome) = turn::outcome(message, state.cancelled) else {
            return;
        };
        state.in_turn = false;
        let event = match outcome {
            Ok(stop_reason) => AgentEvent::TurnEnded {
                stop_reason,
                spend: Spend {
                    cost: state.cost.clone(),
                    usage: turn::usage(message),
                },
            },
            Err(error) => AgentEvent::Error(AgentError::Rejected(error)),
        };
        state.send(event);
    }

    fn init(&self, message: &Value) -> Result<(), String> {
        check_version(message["claude_code_version"].as_str(), "in `system/init`")?;
        if let Some(id) = message["session_id"].as_str() {
            self.shared.lock().session_id = Some(SessionId::new(id));
        }
        Ok(())
    }
}

impl LineHandler for Handler {
    fn line(&mut self, number: usize, line: &[u8], input: &ProcessInput) {
        if self.shared.lock().refused.is_some() {
            return;
        }
        if let Err(reason) = self.read(number, line, input) {
            let mut state = self.shared.lock();
            state.refused = Some(reason.clone());
            state.send(AgentEvent::Error(AgentError::Protocol(reason)));
            input.request_close();
        }
    }

    fn ended(self: Box<Self>, end: ProcessEnd) {
        // Nothing can be written any more: this only releases the requests still waiting.
        self.desk.cancel_turn();
        let mut state = self.shared.lock();
        state.ended = Some(end.clone());
        // A refusal has said why already.
        if state.in_turn && !state.closing && state.refused.is_none() {
            state.send(AgentEvent::Error(AgentError::Ended(end.clone())));
        }
        state.in_turn = false;
        state.send(AgentEvent::Ended(end));
        state.events = None;
    }
}

/// The version `command --version` prints, which is the first word of its output: `2.1.337 (Claude Code)`. `None`
/// when it prints none, or fails. It has [`VERSION_TIMEOUT`] to end, and past it the command and everything it
/// started (a `.cmd` shim's real program) are killed.
fn read_version(mut command: Command, cwd: &Path) -> Result<Option<String>, AgentError> {
    command
        .arg("--version")
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let program = command.get_program().to_owned();
    let mut child = command
        .spawn()
        .map_err(|source| AgentError::launch(program.clone(), source))?;
    let mut stdout = child.stdout.take().expect("a piped stdout");
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let mut text = String::new();
        // A read that fails leaves what it got: the version is then missing or wrong, which is said.
        let _ = stdout.read_to_string(&mut text);
        let _ = sender.send(text);
    });
    let deadline = Instant::now() + VERSION_TIMEOUT;
    let answered = receiver
        .recv_timeout(VERSION_TIMEOUT)
        .ok()
        .and_then(|text| {
            loop {
                match child.try_wait() {
                    Ok(Some(status)) => break Some((text, status.success())),
                    Ok(None) if Instant::now() < deadline => {
                        thread::sleep(Duration::from_millis(10))
                    }
                    // Still running, or it cannot be asked.
                    _ => break None,
                }
            }
        });
    let Some((text, succeeded)) = answered else {
        // Its group too: the pipe is held open by every process that inherited it.
        super::process::kill_group(child.id());
        let _ = child.kill();
        let _ = child.wait();
        return Err(AgentError::Protocol(format!(
            "`{}` did not answer `--version` in {} seconds",
            Path::new(&program).display(),
            VERSION_TIMEOUT.as_secs()
        )));
    };
    if !succeeded {
        return Ok(None);
    }
    Ok(text.split_whitespace().next().map(str::to_owned))
}

/// Refuses a version below [`MINIMUM_VERSION`], compared as numbers part by part, and a missing one.
fn check_version(version: Option<&str>, said_in: &str) -> Result<(), String> {
    let needed = format!("this adapter needs {MINIMUM_VERSION} or newer");
    let Some(version) = version else {
        return Err(format!(
            "`claude` did not say its version {said_in}: {needed}"
        ));
    };
    let parts = |version: &str| {
        version
            .split('.')
            .map(|part| part.parse::<u64>().ok())
            .collect::<Option<Vec<_>>>()
    };
    let Some(found) = parts(version) else {
        return Err(format!(
            "`claude` gave a version that is not numbers, `{version}`: {needed}"
        ));
    };
    if parts(MINIMUM_VERSION).is_some_and(|minimum| found < minimum) {
        return Err(format!("`claude` {version} is too old: {needed}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    /// Writes a file that can be run.
    fn runnable(file: &Path) {
        fs::write(file, "").expect("a file");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(file, fs::Permissions::from_mode(0o755)).expect("a mode");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_file_without_an_execute_bit_is_not_a_program_and_hides_none() {
        let folder = tempfile::tempdir().expect("a folder");
        let (first, second) = (folder.path().join("a"), folder.path().join("b"));
        fs::create_dir_all(&first).expect("a folder");
        fs::create_dir_all(&second).expect("a folder");
        fs::write(first.join("gemini"), "").expect("a file");
        runnable(&second.join("gemini"));
        let path = env::join_paths([&first, &second]).expect("a PATH");
        assert_eq!(
            find_program(&path, &["gemini"]),
            Some(second.join("gemini"))
        );
        fs::remove_file(second.join("gemini")).expect("removed");
        assert_eq!(find_program(&path, &["gemini"]), None);
    }

    #[test]
    fn a_program_is_found_by_the_order_of_the_path_then_of_the_names() {
        let folder = tempfile::tempdir().expect("a folder");
        let (first, second) = (folder.path().join("a"), folder.path().join("b"));
        fs::create_dir_all(&first).expect("a folder");
        fs::create_dir_all(&second).expect("a folder");
        runnable(&first.join("claude.cmd"));
        runnable(&second.join("claude.exe"));
        let path = env::join_paths([Path::new("relative"), &first, &second]).expect("a PATH");
        let names = ["claude.exe", "claude.cmd"];
        assert_eq!(find_program(&path, &names), Some(first.join("claude.cmd")));
        runnable(&first.join("claude.exe"));
        assert_eq!(find_program(&path, &names), Some(first.join("claude.exe")));
        assert_eq!(find_program(&path, &["other"]), None);
    }

    #[test]
    fn a_version_that_is_not_numbers_is_refused() {
        let error = check_version(Some("2.x"), "in its `--version`").expect_err("not numbers");
        assert!(error.contains("not numbers"), "{error}");
    }
}
