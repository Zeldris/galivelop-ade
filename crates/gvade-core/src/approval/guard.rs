//! Guards for ACP agents (T8 done-when 4, Q-208): the `hooks.PreToolUse` entries of a workspace's
//! `.claude/settings.json`, run on another agent's mapped request the way Claude runs them
//! (<https://code.claude.com/docs/en/hooks>). Claude runs its own hooks (done-when 5): nothing here knows which agent
//! asked, the caller decides whether to run the guards.
//!
//! [`Guards::run`] blocks until every matching hook ends or times out, so the caller runs it off the agent's reading
//! thread.

use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};

use crate::trust::{FileRead, TrustStore, read_file};

use super::{Mapped, ToolCall};

/// The settings file the guards come from, relative to the workspace root.
const SETTINGS: &str = ".claude/settings.json";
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
    /// The hook could not be started (no `bash` on `PATH`, say).
    NotStarted { guard: String, error: String },
}

/// What running the guards gave: the winning decision, if any guard decided, and the notices.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GuardOutcome {
    pub decision: Option<GuardDecision>,
    pub notices: Vec<GuardNotice>,
}

impl GuardOutcome {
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
    /// The guards of `root`'s `.claude/settings.json`, read whatever its trust.
    pub fn load(root: &Path) -> Self {
        let path = root.join(SETTINGS);
        match fs::read(&path) {
            Ok(bytes) => Self::parse(&path, &bytes),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Self::default(),
            Err(e) => Self::skipped(path, e.to_string()),
        }
    }

    /// [`Self::load`], only while the file's content is the one `store` trusted for `root` (as
    /// [`super::RuleSet::load_trusted`] reads rules, Q-232): otherwise no guard runs, with
    /// [`GuardNotice::NotChecked`]. The file is read once, so the bytes parsed are the bytes hashed.
    pub fn load_trusted(root: &Path, store: &TrustStore) -> Self {
        let trusted = store.trusted(root).ok().flatten().unwrap_or_default();
        Self::load_with(root, &trusted)
    }

    fn load_with(root: &Path, trusted: &BTreeMap<String, String>) -> Self {
        let path = root.join(SETTINGS);
        let not_checked = || Self {
            hooks: Vec::new(),
            notices: vec![GuardNotice::NotChecked { path: path.clone() }],
        };
        let Ok(canonical) = fs::canonicalize(root) else {
            return not_checked();
        };
        let Ok(current) = read_file(&canonical, &canonical.join(SETTINGS)) else {
            return not_checked();
        };
        if current.sha256() != trusted.get(SETTINGS).map(String::as_str) {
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
    let mut command = Command::new("bash");
    command
        .arg("-c")
        .arg(&hook.command)
        .current_dir(worktree)
        .env("CLAUDE_PROJECT_DIR", worktree)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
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
    let reader = |pipe: Option<Box<dyn Read + Send>>| {
        thread::spawn(move || {
            let mut bytes = Vec::new();
            if let Some(mut pipe) = pipe {
                let _ = pipe.read_to_end(&mut bytes);
            }
            bytes
        })
    };
    let stdout = reader(
        child
            .stdout
            .take()
            .map(|p| Box::new(p) as Box<dyn Read + Send>),
    );
    let stderr = reader(
        child
            .stderr
            .take()
            .map(|p| Box::new(p) as Box<dyn Read + Send>),
    );
    let deadline = Instant::now() + Duration::from_secs(hook.timeout);
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if Instant::now() >= deadline => break None,
            Ok(None) => thread::sleep(POLL),
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                outcome.notices.push(GuardNotice::NotStarted {
                    guard,
                    error: e.to_string(),
                });
                return;
            }
        }
    };
    let Some(status) = status else {
        let _ = child.kill();
        let _ = child.wait();
        // The readers are left behind: a process the hook started may still hold its pipes open.
        outcome.notices.push(GuardNotice::TimedOut {
            guard,
            seconds: hook.timeout,
        });
        return;
    };
    let stdout = stdout.join().unwrap_or_default();
    let stderr = String::from_utf8_lossy(&stderr.join().unwrap_or_default())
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
}
