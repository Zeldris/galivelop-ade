//! Guards for ACP agents (T8 done-when 4, Q-208): the `hooks.PreToolUse` entries of a workspace's
//! `.claude/settings.json` and `.claude/settings.local.json` (Q-237), run on another agent's mapped request the way Claude runs them
//! (<https://code.claude.com/docs/en/hooks>). Claude runs its own hooks (done-when 5): nothing here knows which agent
//! asked, the caller decides whether to run the guards.
//!
//! [`Guards::run`] blocks until every matching hook ends or times out, so the caller runs it off the agent's reading
//! thread.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};

use crate::trust::{FileRead, TrustStore, read_file};

use super::{Mapped, ToolCall};

/// The settings files the guards come from, relative to the workspace root, in the order Claude joins their hook
/// arrays (Q-237). The person's `~/.claude/settings.json` is not read in 0.1.
const SETTINGS: [&str; 2] = [".claude/settings.json", ".claude/settings.local.json"];
/// Claude's default hook timeout, in seconds.
const DEFAULT_TIMEOUT: u64 = 60;
/// How often a running hook is polled for its end.
const POLL: Duration = Duration::from_millis(10);

/// What a guard decided, ordered so that the stronger wins: deny > ask > allow.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Verdict {
    Allow,
    Ask,
    Deny,
}

/// The decision that won across the guards, with the guard that gave it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuardDecision {
    pub verdict: Verdict,
    /// The guard's short name ([`guard_name`]), for "denied by guard `careful.py`: …".
    pub guard: String,
    /// The hook's whole command line.
    pub command: String,
    /// The hook's stderr (exit 2) or `permissionDecisionReason`; empty when it gave none.
    pub message: String,
}

/// Something about the guards that does not block the request, shown as a notice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuardNotice {
    /// The settings file could not be used; no guard runs from it.
    FileSkipped { path: PathBuf, reason: String },
    /// The settings file differs from what the trust dialog recorded (Q-232): no guard runs until it is trusted
    /// again.
    NotChecked { path: PathBuf },
    /// A hook entry that cannot be read (a bad matcher, no command).
    BadHook { matcher: String, reason: String },
    /// The hook did not end within its timeout and was killed.
    TimedOut { guard: String, seconds: u64 },
    /// The hook ended with an exit code other than 0 or 2, or by a signal (`code` is `None`).
    Failed {
        guard: String,
        code: Option<i32>,
        stderr: String,
    },
    /// The hook could not be started (no `bash` on `PATH`, no Git Bash on Windows).
    NotStarted { guard: String, error: String },
}

/// What running the guards gave; the caller reads it with [`Self::result`], so a file that was not checked cannot
/// pass for "no guard objected".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuardOutcome {
    decision: Option<GuardDecision>,
    notices: Vec<GuardNotice>,
}

/// What the guards say about a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuardResult<'a> {
    /// The settings file was not checked ([`GuardNotice::NotChecked`]) or could not be used
    /// ([`GuardNotice::FileSkipped`]): its guards are unknown and none ran, so the caller asks the person.
    NotChecked,
    /// A guard decided (deny > ask > allow).
    Decided(&'a GuardDecision),
    /// Every matching guard that could run gave no decision. `hook_errors` counts the guards that gave no answer
    /// (a bad entry, a failure, a timeout, not started): as in Claude, such an error is a notice, not a denial, and
    /// the caller shows [`GuardOutcome::notices`].
    NoObjection { hook_errors: usize },
}

impl GuardOutcome {
    /// What the guards say; see [`GuardResult`].
    pub fn result(&self) -> GuardResult<'_> {
        let unknown = |notice: &&GuardNotice| {
            matches!(
                notice,
                GuardNotice::NotChecked { .. } | GuardNotice::FileSkipped { .. }
            )
        };
        if self.notices.iter().any(|n| unknown(&n)) {
            return GuardResult::NotChecked;
        }
        match &self.decision {
            Some(decision) => GuardResult::Decided(decision),
            None => GuardResult::NoObjection {
                hook_errors: self.notices.len(),
            },
        }
    }

    /// What to show the person: files skipped, bad entries and hooks that gave no answer.
    pub fn notices(&self) -> &[GuardNotice] {
        &self.notices
    }

    fn decide(&mut self, decision: GuardDecision) {
        // The first guard of the strongest verdict keeps it.
        if self
            .decision
            .as_ref()
            .is_none_or(|current| decision.verdict > current.verdict)
        {
            self.decision = Some(decision);
        }
    }
}

#[derive(Debug, Clone)]
struct Hook {
    matcher: Matcher,
    command: String,
    timeout: u64,
}

#[derive(Debug, Clone)]
enum Matcher {
    All,
    Names(Vec<String>),
    Regex(regex::Regex),
}

impl Matcher {
    /// Claude's matcher: empty or `*` matches every tool; letters, digits, `_` and `|` are exact names; anything
    /// else is a regular expression searched in the tool name.
    fn parse(text: &str) -> Result<Self, String> {
        if text.is_empty() || text == "*" {
            return Ok(Self::All);
        }
        if text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '|')
        {
            return Ok(Self::Names(text.split('|').map(str::to_owned).collect()));
        }
        regex::Regex::new(text)
            .map(Self::Regex)
            .map_err(|e| e.to_string())
    }

    fn matches(&self, tool: &str) -> bool {
        match self {
            Self::All => true,
            Self::Names(names) => names.iter().any(|name| name == tool),
            Self::Regex(regex) => regex.is_match(tool),
        }
    }
}

/// The `PreToolUse` guards of a workspace.
#[derive(Debug, Clone, Default)]
pub struct Guards {
    hooks: Vec<Hook>,
    notices: Vec<GuardNotice>,
}

impl Guards {
    /// The guards of `root`'s `.claude/settings.json` and `.claude/settings.local.json`, in that order, read
    /// **whatever their trust**: they would run commands the person never trusted, so the ADE reads guards with
    /// [`Self::load_trusted`]; this is for tests and tools.
    pub fn load_untrusted(root: &Path) -> Self {
        let mut guards = Self::default();
        for name in SETTINGS {
            let path = root.join(name);
            let one = match fs::read(&path) {
                Ok(bytes) => Self::parse(&path, &bytes),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Self::default(),
                Err(e) => Self::skipped(path, e.to_string()),
            };
            guards.extend(one);
        }
        guards
    }

    /// [`Self::load_untrusted`], each file only while its content is the one `store` trusted for `root` (as
    /// [`super::RuleSet::load_trusted`] reads rules, Q-232): a file that differs runs no guard, with
    /// [`GuardNotice::NotChecked`]; the other file's guards still load. Each file is read once, so the bytes
    /// parsed are the bytes hashed.
    pub fn load_trusted(root: &Path, store: &TrustStore) -> Self {
        let trusted = store.trusted(root).ok().flatten().unwrap_or_default();
        let mut guards = Self::default();
        for name in SETTINGS {
            guards.extend(Self::load_with(root, name, &trusted));
        }
        guards
    }

    fn extend(&mut self, other: Self) {
        self.hooks.extend(other.hooks);
        self.notices.extend(other.notices);
    }

    fn load_with(root: &Path, name: &str, trusted: &BTreeMap<String, String>) -> Self {
        let path = root.join(name);
        let not_checked = || Self {
            hooks: Vec::new(),
            notices: vec![GuardNotice::NotChecked { path: path.clone() }],
        };
        let Ok(canonical) = fs::canonicalize(root) else {
            return not_checked();
        };
        let Ok(current) = read_file(&canonical, &canonical.join(name)) else {
            return not_checked();
        };
        if current.sha256() != trusted.get(name).map(String::as_str) {
            return not_checked();
        }
        match current {
            FileRead::Missing => Self::default(),
            FileRead::File { bytes, .. } => Self::parse(&path, &bytes),
            FileRead::Other(marker) if marker.starts_with("outside:") => not_checked(),
            FileRead::Other(marker) if marker.starts_with("broken-link:") => Self::default(),
            FileRead::Other(marker) => {
                Self::skipped(path, format!("not a readable file ({marker})"))
            }
        }
    }

    fn skipped(path: PathBuf, reason: String) -> Self {
        Self {
            hooks: Vec::new(),
            notices: vec![GuardNotice::FileSkipped { path, reason }],
        }
    }

    fn parse(path: &Path, bytes: &[u8]) -> Self {
        let value: Value = match serde_json::from_slice(bytes) {
            Ok(value) => value,
            Err(e) => return Self::skipped(path.to_owned(), e.to_string()),
        };
        let mut guards = Self::default();
        let Some(entries) = value
            .get("hooks")
            .and_then(|hooks| hooks.get("PreToolUse"))
            .and_then(Value::as_array)
        else {
            return guards;
        };
        for entry in entries {
            let matcher_text = entry
                .get("matcher")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let matcher = match Matcher::parse(&matcher_text) {
                Ok(matcher) => matcher,
                Err(reason) => {
                    guards.notices.push(GuardNotice::BadHook {
                        matcher: matcher_text,
                        reason,
                    });
                    continue;
                }
            };
            for hook in entry
                .get("hooks")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                if hook.get("type").and_then(Value::as_str) != Some("command") {
                    // Prompt and other hook types are Claude's own.
                    continue;
                }
                match hook.get("command").and_then(Value::as_str) {
                    Some(command) if !command.trim().is_empty() => guards.hooks.push(Hook {
                        matcher: matcher.clone(),
                        command: command.to_owned(),
                        timeout: hook
                            .get("timeout")
                            .and_then(Value::as_u64)
                            .filter(|&seconds| seconds > 0)
                            .unwrap_or(DEFAULT_TIMEOUT),
                    }),
                    _ => guards.notices.push(GuardNotice::BadHook {
                        matcher: matcher_text.clone(),
                        reason: "a command hook without a command".to_owned(),
                    }),
                }
            }
        }
        guards
    }

    /// What reading the settings file left to show; [`Self::run`] repeats them in its outcome.
    pub fn notices(&self) -> &[GuardNotice] {
        &self.notices
    }

    /// Whether no guard would run for any tool.
    pub fn is_empty(&self) -> bool {
        self.hooks.is_empty()
    }

    /// Runs the guards matching each call of `mapped` in `worktree`, one after another, and joins what they decided
    /// (deny > ask > allow, the first guard of the strongest verdict kept). An unmapped request runs no guard.
    /// Blocks until every hook ends or times out.
    pub fn run(&self, worktree: &Path, session_id: &str, mapped: &Mapped) -> GuardOutcome {
        let mut outcome = GuardOutcome {
            decision: None,
            notices: self.notices.clone(),
        };
        let Mapped::Calls(calls) = mapped else {
            return outcome;
        };
        for call in calls {
            let input = hook_input(session_id, worktree, call);
            for hook in self.hooks.iter().filter(|h| h.matcher.matches(call.name())) {
                run_hook(hook, worktree, &input, &mut outcome);
            }
        }
        outcome
    }
}

/// Claude's `tool_input` for `call`: `{command}` for `Bash`, `{file_path}` for the file tools (left out when the
/// request named no path).
pub fn tool_input(call: &ToolCall) -> Value {
    let mut input = Map::new();
    match call {
        ToolCall::Bash { command } => {
            input.insert("command".to_owned(), Value::from(command.as_str()));
        }
        _ => {
            if let Some(path) = call.file_path() {
                input.insert(
                    "file_path".to_owned(),
                    Value::from(path.to_string_lossy().into_owned()),
                );
            }
        }
    }
    Value::Object(input)
}

/// The JSON a `PreToolUse` hook reads on stdin.
fn hook_input(session_id: &str, worktree: &Path, call: &ToolCall) -> Vec<u8> {
    let input = json!({
        "session_id": session_id,
        "cwd": worktree.to_string_lossy(),
        "hook_event_name": "PreToolUse",
        "tool_name": call.name(),
        "tool_input": tool_input(call),
    });
    serde_json::to_vec(&input).unwrap_or_default()
}

/// The short name of a hook for transcript lines: the file name of the first word holding a path (`careful.py` for
/// `python3 "$CLAUDE_PROJECT_DIR"/.claude/hooks/careful.py`), else the first word.
pub fn guard_name(command: &str) -> String {
    let words: Vec<&str> = command.split_whitespace().collect();
    let word = words
        .iter()
        .find(|word| word.contains('/') || word.contains('\\'))
        .or(words.first())
        .copied()
        .unwrap_or("");
    let word = word.trim_matches(|c| c == '"' || c == '\'');
    word.rsplit(['/', '\\'])
        .next()
        .unwrap_or(word)
        .trim_matches(|c| c == '"' || c == '\'')
        .to_owned()
}

fn run_hook(hook: &Hook, worktree: &Path, input: &[u8], outcome: &mut GuardOutcome) {
    let guard = guard_name(&hook.command);
    let bash = match bash_program() {
        Ok(bash) => bash,
        Err(error) => {
            outcome
                .notices
                .push(GuardNotice::NotStarted { guard, error });
            return;
        }
    };
    let mut command = Command::new(bash);
    command
        .arg("-c")
        .arg(&hook.command)
        .current_dir(worktree)
        .env("CLAUDE_PROJECT_DIR", worktree)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // A group leader, so a timeout kills every process the hook started (REVIEW.md, "Hooks and scripts").
        command.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW: a guard must not flash a console.
        // brand: allowed, a Windows process creation flag, not a colour
        command.creation_flags(0x0800_0000);
    }
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(e) => {
            outcome.notices.push(GuardNotice::NotStarted {
                guard,
                error: e.to_string(),
            });
            return;
        }
    };
    // Stdin, stdout and stderr each on their own thread, so a hook that fills one pipe cannot stall the others.
    if let Some(mut stdin) = child.stdin.take() {
        let input = input.to_owned();
        thread::spawn(move || {
            // A hook that does not read its stdin closes the pipe: not an error.
            let _ = stdin.write_all(&input);
        });
    }
    // Each reader sends `(is_stderr, bytes)` at its pipe's end, so they are waited for against the hook's deadline.
    let (sender, ends) = mpsc::channel();
    let reader = |pipe: Option<Box<dyn Read + Send>>, is_stderr: bool| {
        let sender = sender.clone();
        thread::spawn(move || {
            let mut bytes = Vec::new();
            if let Some(mut pipe) = pipe {
                let _ = pipe.read_to_end(&mut bytes);
            }
            let _ = sender.send((is_stderr, bytes));
        });
    };
    reader(
        child
            .stdout
            .take()
            .map(|p| Box::new(p) as Box<dyn Read + Send>),
        false,
    );
    reader(
        child
            .stderr
            .take()
            .map(|p| Box::new(p) as Box<dyn Read + Send>),
        true,
    );
    drop(sender);
    let deadline = Instant::now() + Duration::from_secs(hook.timeout);
    let timed_out = |child: &mut Child, outcome: &mut GuardOutcome, guard: String| {
        kill_group(child);
        // A reader still blocked (a process that left the group holds its pipe) is left behind.
        outcome.notices.push(GuardNotice::TimedOut {
            guard,
            seconds: hook.timeout,
        });
    };
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() >= deadline => return timed_out(&mut child, outcome, guard),
            Ok(None) => thread::sleep(POLL),
            Err(e) => {
                kill_group(&mut child);
                outcome.notices.push(GuardNotice::NotStarted {
                    guard,
                    error: e.to_string(),
                });
                return;
            }
        }
    };
    // `bash` ended, but a process it left in the background (`x & exit 0`) may still hold its pipes: the hook ends
    // when they close, within the same deadline.
    let (mut stdout, mut stderr) = (None, None);
    while stdout.is_none() || stderr.is_none() {
        match ends.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok((false, bytes)) => stdout = Some(bytes),
            Ok((true, bytes)) => stderr = Some(bytes),
            Err(RecvTimeoutError::Timeout) => return timed_out(&mut child, outcome, guard),
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    let stdout = stdout.unwrap_or_default();
    let stderr = String::from_utf8_lossy(&stderr.unwrap_or_default())
        .trim()
        .to_owned();
    match status.code() {
        Some(2) => outcome.decide(GuardDecision {
            verdict: Verdict::Deny,
            guard,
            command: hook.command.clone(),
            message: stderr,
        }),
        Some(0) => {
            if let Some((verdict, message)) = decision_of(&stdout) {
                outcome.decide(GuardDecision {
                    verdict,
                    guard,
                    command: hook.command.clone(),
                    message,
                });
            }
        }
        code => outcome.notices.push(GuardNotice::Failed {
            guard,
            code,
            stderr,
        }),
    }
}

/// The `bash` a hook runs in, as Claude: Git Bash on Windows (never WSL's `System32\bash.exe`, which `Command`
/// finds before `PATH`), else `bash` on `PATH`.
fn bash_program() -> Result<PathBuf, String> {
    #[cfg(windows)]
    {
        let path = std::env::var_os("PATH")
            .map(|path| std::env::split_paths(&path).collect::<Vec<_>>())
            .unwrap_or_default();
        git_bash(std::env::var_os("CLAUDE_CODE_GIT_BASH_PATH"), &path).ok_or_else(|| {
            "Git Bash not found: set CLAUDE_CODE_GIT_BASH_PATH or put Git for Windows' git.exe on PATH".to_owned()
        })
    }
    #[cfg(not(windows))]
    Ok(PathBuf::from("bash"))
}

/// Git Bash: `variable` (`CLAUDE_CODE_GIT_BASH_PATH`) when set, if it names a file; else `bin\bash.exe` of the Git
/// install holding the first `git.exe` of `path` (`<git>\cmd`, `<git>\bin` or `<git>\mingw64\bin`).
fn git_bash(variable: Option<OsString>, path: &[PathBuf]) -> Option<PathBuf> {
    if let Some(bash) = variable.filter(|v| !v.is_empty()).map(PathBuf::from) {
        return bash.is_file().then_some(bash);
    }
    let dir = path.iter().find(|dir| dir.join("git.exe").is_file())?;
    dir.ancestors()
        .take(3)
        .map(|dir| dir.join("bin").join("bash.exe"))
        .find(|bash| bash.is_file())
}

impl Guards {
    /// The Git Bash the guards run under on Windows, for the crate's other users of `bash` (the interpreters of
    /// the workflow's scripts): `variable` is `CLAUDE_CODE_GIT_BASH_PATH`, `path` the folders of `PATH`.
    pub(crate) fn find_git_bash(variable: Option<OsString>, path: &[PathBuf]) -> Option<PathBuf> {
        git_bash(variable, path)
    }
}

/// Kills the hook's whole process group (it was started as its leader), then the hook itself if it still runs.
fn kill_group(child: &mut Child) {
    #[cfg(unix)]
    if let Ok(pgid) = i32::try_from(child.id()) {
        // SAFETY: `kill` takes plain integers; a negative pid signals the group the hook leads.
        unsafe {
            libc::kill(-pgid, libc::SIGKILL);
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // The process tree of the hook; a process whose parent already ended is out of the tree's reach.
        let _ = Command::new("taskkill")
            .args(["/T", "/F", "/PID"])
            .arg(child.id().to_string())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            // brand: allowed, a Windows process creation flag, not a colour
            .creation_flags(0x0800_0000)
            .status();
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// The `hookSpecificOutput.permissionDecision` of a hook's stdout and its reason; `None` when it gave none (empty
/// or non-JSON stdout counts as no decision).
fn decision_of(stdout: &[u8]) -> Option<(Verdict, String)> {
    let value: Value = serde_json::from_slice(stdout).ok()?;
    let output = value.get("hookSpecificOutput")?;
    let verdict = match output.get("permissionDecision")?.as_str()? {
        "allow" => Verdict::Allow,
        "ask" => Verdict::Ask,
        "deny" => Verdict::Deny,
        _ => return None,
    };
    let message = output
        .get("permissionDecisionReason")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    Some((verdict, message))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guard_names() {
        assert_eq!(
            guard_name(r#"python3 "$CLAUDE_PROJECT_DIR"/.claude/hooks/careful.py"#),
            "careful.py"
        );
        assert_eq!(guard_name("./check.sh --strict"), "check.sh");
        assert_eq!(guard_name("echo hi"), "echo");
    }

    #[test]
    fn matchers() {
        assert!(Matcher::parse("").unwrap().matches("Bash"));
        assert!(Matcher::parse("*").unwrap().matches("Edit"));
        assert!(Matcher::parse("Edit|Write").unwrap().matches("Write"));
        assert!(!Matcher::parse("Edit|Write").unwrap().matches("Bash"));
        // Exact names do not match a longer name.
        assert!(!Matcher::parse("Edit").unwrap().matches("NotebookEdit"));
        assert!(Matcher::parse("Ba.*").unwrap().matches("Bash"));
        assert!(Matcher::parse("(").is_err());
    }

    #[test]
    fn git_bash_comes_from_the_variable_or_from_git_on_path() {
        let dir = tempfile::tempdir().unwrap();
        let git = dir.path().join("Git");
        let file = |path: PathBuf| {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, "").unwrap();
            path
        };
        let bash = file(git.join("bin/bash.exe"));
        file(git.join("cmd/git.exe"));
        file(git.join("bin/git.exe"));
        file(git.join("mingw64/bin/git.exe"));
        let wsl = file(dir.path().join("System32/bash.exe"));
        let system32 = dir.path().join("System32");
        // WSL's bash first on PATH is never taken: only the Git install's.
        for git_dir in ["cmd", "bin", "mingw64/bin"] {
            let path = [system32.clone(), git.join(git_dir)];
            assert_eq!(git_bash(None, &path), Some(bash.clone()), "{git_dir}");
        }
        assert_eq!(git_bash(None, std::slice::from_ref(&system32)), None);
        // The variable wins, and a variable naming nothing finds nothing.
        let path = [git.join("cmd")];
        assert_eq!(git_bash(Some(wsl.clone().into()), &path), Some(wsl));
        assert_eq!(
            git_bash(Some(dir.path().join("missing.exe").into()), &path),
            None
        );
        assert_eq!(git_bash(Some(OsString::new()), &path), Some(bash));
    }
}
