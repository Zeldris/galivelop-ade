//! Creating a pull request from a workspace checkout's branch (Q-312 to Q-315, Q-322): the prefill, the refusals
//! made before the creation starts, the repo's `PreToolUse` guards on the exact command line, and the creation.
//!
//! The command is built once as an argument list; the guards see its shell form ([`shell_line`]) and `gh` runs that
//! same list, so what runs is what the guards saw. Nothing here retries a creation.

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use super::pulls::for_branch;
use super::{Cancel, Gh, GhError, Repo, redact};
use crate::approval::{GuardResult, Guards, Mapped, ToolCall, Verdict};
use crate::git::status::Upstream;

/// What the caller read of the workspace checkout and of `origin`.
#[derive(Debug, Clone)]
pub struct Facts {
    /// The checkout's root: the guards run there and the template is read from it.
    pub root: PathBuf,
    /// The checkout's branch: the pull request's head.
    pub branch: String,
    /// The workspace's list of agent files is the trusted one.
    pub trusted: bool,
    /// The branch's upstream, from `git status`.
    pub upstream: Option<Upstream>,
    /// The repo's default branch.
    pub default_branch: String,
    /// The branches `origin` has.
    pub origin_branches: Vec<String>,
    /// The base last used in this workspace.
    pub last_base: Option<String>,
}

/// What the form starts with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prefill {
    pub base: String,
    pub title: String,
    pub body: String,
}

/// What the person chose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub base: String,
    pub title: String,
    pub body: String,
    /// Opened as a draft: `--draft`, last.
    pub draft: bool,
}

/// The base: the last one used here if `origin` still has it, else the default branch.
pub fn choose_base(facts: &Facts) -> String {
    match &facts.last_base {
        Some(last) if facts.origin_branches.iter().any(|b| b == last) => last.clone(),
        _ => facts.default_branch.clone(),
    }
}

/// The form's start. `commits` are the subjects of the commits of the branch that the base lacks (of
/// [`choose_base`]); the title is the only one's, else the branch name.
pub fn prefill(facts: &Facts, commits: &[String]) -> Prefill {
    let title = match commits {
        [only] if !only.trim().is_empty() => only.trim().to_owned(),
        _ => facts.branch.clone(),
    };
    Prefill {
        base: choose_base(facts),
        title,
        body: template(&facts.root).unwrap_or_default(),
    }
}

/// The repo's pull request template, found by name whatever its case in the root, `.github` or `docs`.
pub fn template(root: &Path) -> Option<String> {
    for folder in ["", ".github", "docs"] {
        let Ok(entries) = fs::read_dir(root.join(folder)) else {
            continue;
        };
        let mut found: Vec<_> = entries
            .flatten()
            .filter(|e| {
                e.file_name().to_string_lossy().to_ascii_lowercase() == "pull_request_template.md"
                    // A symlink could point outside the repo: only a plain file is read.
                    && fs::symlink_metadata(e.path()).is_ok_and(|m| m.file_type().is_file())
            })
            .collect();
        found.sort_by_key(|e| e.file_name());
        if let Some(entry) = found.first() {
            return fs::read_to_string(entry.path()).ok();
        }
    }
    None
}

/// Why nothing was started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    NotTrusted,
    NotPushed,
    /// The branch has commits its upstream lacks.
    Ahead {
        count: usize,
    },
    HeadIsBase,
    EmptyTitle,
    /// The branch already has an open pull request of this repo.
    AlreadyOpen {
        number: u64,
    },
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotTrusted => f.write_str("the workspace is not trusted"),
            Self::NotPushed => f.write_str("the branch is not pushed: push it first"),
            Self::Ahead { count } => write!(
                f,
                "the branch is {count} commit(s) ahead of its upstream: push first"
            ),
            Self::HeadIsBase => f.write_str("the branch is the base: choose another base"),
            Self::EmptyTitle => f.write_str("the title is empty"),
            Self::AlreadyOpen { number } => {
                write!(f, "the branch already has the open pull request #{number}")
            }
        }
    }
}

/// Why no pull request was created.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CreateError {
    Refused(Refusal),
    /// A guard denied the command.
    Denied {
        guard: String,
        message: String,
    },
    /// The guards could not all be checked: nothing ran.
    GuardsUnchecked(String),
    Gh(GhError),
    /// `gh` ended well but printed no pull request address: not claimed as created.
    NoUrl(String),
}

impl fmt::Display for CreateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Refused(r) => r.fmt(f),
            Self::Denied { guard, message } => write!(f, "denied by guard `{guard}`: {message}"),
            Self::GuardsUnchecked(why) => write!(f, "the guards could not be checked: {why}"),
            Self::Gh(e) => e.fmt(f),
            Self::NoUrl(out) => write!(f, "`gh` printed no pull request address: {out}"),
        }
    }
}

impl std::error::Error for CreateError {}

/// A pull request that exists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Created {
    pub number: u64,
    pub url: String,
}

/// A command a guard asked the person about; [`Self::confirm`] runs exactly it.
#[derive(Debug, Clone)]
pub struct Pending {
    argv: Vec<String>,
    /// The command line the guards saw.
    pub command: String,
    pub guard: String,
    pub message: String,
}

impl Pending {
    /// The person said yes: runs the command the guards saw, once.
    pub fn confirm(self, gh: &Gh, cancel: &Cancel) -> Result<Created, CreateError> {
        execute(gh, &self.argv, cancel)
    }
}

#[derive(Debug, Clone)]
pub enum Outcome {
    Created(Created),
    NeedsConfirmation(Pending),
}

/// The arguments of the creation for `request`, `-R` included; built once.
pub fn argv(repo: &Repo, head: &str, request: &Request) -> Vec<String> {
    let words = [
        "pr",
        "create",
        "-R",
        &repo.to_string(),
        "--head",
        head,
        "--base",
        &request.base,
        "--title",
        &request.title,
        "--body",
        &request.body,
    ];
    let mut argv: Vec<String> = words.iter().map(|w| (*w).to_owned()).collect();
    if request.draft {
        argv.push("--draft".to_owned());
    }
    argv
}

/// `gh` and `argv` as one shell command line, each word in single quotes where it needs them.
pub fn shell_line(argv: &[String]) -> String {
    let words = argv.iter().map(|a| {
        let plain = !a.is_empty()
            && a.chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_./:@=".contains(c));
        if plain {
            a.clone()
        } else {
            format!("'{}'", a.replace('\'', "'\\''"))
        }
    });
    std::iter::once("gh".to_owned())
        .chain(words)
        .collect::<Vec<_>>()
        .join(" ")
}

/// Why nothing would start, from what is known without a process (the form shows it while the person types).
pub fn refuse(facts: &Facts, request: &Request) -> Option<Refusal> {
    if !facts.trusted {
        return Some(Refusal::NotTrusted);
    }
    match &facts.upstream {
        None => return Some(Refusal::NotPushed),
        Some(up) if up.gone => return Some(Refusal::NotPushed),
        // Only origin's branch of the same name is the head `gh pr create` will use.
        Some(up) if up.name != format!("origin/{}", facts.branch) => {
            return Some(Refusal::NotPushed);
        }
        Some(up) if up.ahead > 0 => return Some(Refusal::Ahead { count: up.ahead }),
        Some(_) => {}
    }
    if facts.branch == request.base {
        return Some(Refusal::HeadIsBase);
    }
    if request.title.trim().is_empty() {
        return Some(Refusal::EmptyTitle);
    }
    None
}

fn execute(gh: &Gh, argv: &[String], cancel: &Cancel) -> Result<Created, CreateError> {
    let args: Vec<&str> = argv.iter().map(String::as_str).collect();
    let out = gh.run(None, &args, cancel).map_err(CreateError::Gh)?;
    parse_created(&out.stdout)
}

fn parse_created(stdout: &str) -> Result<Created, CreateError> {
    let url = stdout
        .lines()
        .map(str::trim)
        .rev()
        .find(|l| l.starts_with("https://") && !l.contains(char::is_whitespace));
    let number = url
        .and_then(|u| u.rsplit_once("/pull/"))
        .and_then(|(_, n)| n.parse().ok());
    match (url, number) {
        (Some(url), Some(number)) => Ok(Created {
            number,
            url: url.to_owned(),
        }),
        _ => Err(CreateError::NoUrl(redact(stdout.trim()))),
    }
}

/// Creates the pull request. The refusals that need no process come first, then the lookup of the branch's open
/// pull request, then the guards, and only then the creation, once.
pub fn create(
    gh: &Gh,
    repo: &Repo,
    facts: &Facts,
    guards: &Guards,
    request: &Request,
    cancel: &Cancel,
) -> Result<Outcome, CreateError> {
    if let Some(refusal) = refuse(facts, request) {
        return Err(CreateError::Refused(refusal));
    }
    if let Some(open) = for_branch(gh, repo, &facts.branch, cancel).map_err(CreateError::Gh)? {
        return Err(CreateError::Refused(Refusal::AlreadyOpen {
            number: open.number,
        }));
    }
    let argv = argv(repo, &facts.branch, request);
    let command = shell_line(&argv);
    let mapped = Mapped::Calls(vec![ToolCall::Bash {
        command: command.clone(),
    }]);
    let outcome = guards.run(&facts.root, "pull-request", &mapped);
    match outcome.result() {
        GuardResult::NotChecked => {
            return Err(CreateError::GuardsUnchecked(
                "a settings file is not the trusted one".into(),
            ));
        }
        GuardResult::NoObjection { hook_errors } if hook_errors > 0 => {
            return Err(CreateError::GuardsUnchecked(format!(
                "{hook_errors} hook(s) gave no answer"
            )));
        }
        GuardResult::NoObjection { .. } => {}
        GuardResult::Decided(d) => match d.verdict {
            Verdict::Deny => {
                return Err(CreateError::Denied {
                    guard: d.guard.clone(),
                    message: d.message.clone(),
                });
            }
            // A hook that gave no answer leaves nothing to allow or to confirm.
            _ if !outcome.notices().is_empty() => {
                return Err(CreateError::GuardsUnchecked("a hook gave no answer".into()));
            }
            Verdict::Allow => {}
            Verdict::Ask => {
                return Ok(Outcome::NeedsConfirmation(Pending {
                    argv,
                    command,
                    guard: d.guard.clone(),
                    message: d.message.clone(),
                }));
            }
        },
    }
    execute(gh, &argv, cancel).map(Outcome::Created)
}
