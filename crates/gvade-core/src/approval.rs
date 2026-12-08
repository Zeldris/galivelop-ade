//! The ADE's approval rules (T8, Q-207, Q-211): the `permissions.{allow,ask,deny}` of a workspace's Claude settings
//! plus the person's own, read in Claude Code's syntax and applied to every agent's requests in Claude's order, deny
//! before ask before allow (<https://code.claude.com/docs/en/permissions>). A request no rule settles goes to the
//! person.

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use std::io;

use crate::trust::{FileRead, TrustStore, read_file};

use crate::agent::acp::RequestPermissionRequest;

mod guard;
mod request;
mod rule;
mod source;

pub use guard::{
    GuardDecision, GuardNotice, GuardOutcome, GuardResult, Guards, Verdict, guard_name, tool_input,
};
pub use request::{Mapped, map_request};
pub use source::{
    Behavior, Source, append_allow, config_dir, personal_rules_path, source_paths, workspace_key,
};

/// A tool call in Claude's shape, the one rules are written for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToolCall {
    Bash { command: String },
    Edit { file_path: Option<PathBuf> },
    Write { file_path: Option<PathBuf> },
    Read { file_path: Option<PathBuf> },
}

impl ToolCall {
    /// Claude's name of the tool.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Bash { .. } => "Bash",
            Self::Edit { .. } => "Edit",
            Self::Write { .. } => "Write",
            Self::Read { .. } => "Read",
        }
    }

    fn is_file(&self) -> bool {
        !matches!(self, Self::Bash { .. })
    }

    /// The path of a file call, when it has one.
    pub fn file_path(&self) -> Option<&Path> {
        match self {
            Self::Bash { .. } => None,
            Self::Edit { file_path } | Self::Write { file_path } | Self::Read { file_path } => {
                file_path.as_deref()
            }
        }
    }

    fn with_path(&self, path: PathBuf) -> Self {
        let file_path = Some(path);
        match self {
            Self::Bash { command } => Self::Bash {
                command: command.clone(),
            },
            Self::Edit { .. } => Self::Edit { file_path },
            Self::Write { .. } => Self::Write { file_path },
            Self::Read { .. } => Self::Read { file_path },
        }
    }
}

/// Path components joined by `/`, each with the characters a path pattern reads specially taken as they are.
fn escape_parts(parts: &[String]) -> String {
    let escaped: Vec<String> = parts
        .iter()
        .map(|part| {
            let kept = part.trim_end_matches(' ');
            let mut text = String::new();
            for c in kept.chars() {
                if matches!(c, '*' | '?' | '[' | ']' | '\\') {
                    text.push('\\');
                }
                text.push(c);
            }
            text.push_str(&"\\ ".repeat(part.len() - kept.len()));
            text
        })
        .collect();
    escaped.join("/")
}

/// A rule as read: its text, the file it came from and what it does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    pub text: String,
    pub source: Source,
    pub behavior: Behavior,
    matcher: rule::Matcher,
}

/// Something about the rules the person should be told.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    /// A rule in a form the ADE does not understand; it is skipped, never guessed.
    UnknownRule {
        source: Source,
        path: PathBuf,
        text: String,
        reason: String,
    },
    /// A file that exists but could not be read. Its deny and ask rules may be missing, so no allow rule is applied
    /// while it lasts: everything not denied or asked goes to the person.
    FileSkipped {
        source: Source,
        path: PathBuf,
        reason: String,
    },
    /// A workspace settings file whose content differs from what the trust dialog recorded (added, changed or
    /// removed since, nothing trusted, or a link leaving the workspace): its rules are not read until the person
    /// trusts it again (Q-232). Its deny and ask rules are missing too, so no allow rule is applied while it lasts.
    NotChecked { source: Source, path: PathBuf },
}

impl fmt::Display for Notice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownRule {
                path, text, reason, ..
            } => write!(f, "rule `{text}` in `{}` skipped: {reason}", path.display()),
            Self::FileSkipped { path, reason, .. } => write!(
                f,
                "`{}` could not be read ({reason}); allow rules are off until it can",
                path.display()
            ),
            Self::NotChecked { path, .. } => write!(
                f,
                "`{}` differs from what was trusted (not checked); its rules are skipped until it is trusted again",
                path.display()
            ),
        }
    }
}

/// The lists of the workspace file at `relative` when it has the content `trusted` recorded for it: the same hash,
/// or absent from both; a root that cannot be made canonical (`canonical` is `None`) never has.
///
/// The file is read once, through `read`: the lists come from the bytes that were hashed, so a write between the
/// check and the parse cannot slip an untrusted rule in. `None` when the file is not checked: it differs, it cannot
/// be read, or it is a link leaving the workspace (its target's content is not hashed).
fn trusted_lists(
    canonical: Option<&Path>,
    relative: &str,
    trusted: &BTreeMap<String, String>,
    read: &dyn Fn(&Path, &Path) -> io::Result<FileRead>,
) -> Option<Result<source::Lists, String>> {
    let canonical = canonical?;
    let current = read(canonical, &canonical.join(relative)).ok()?;
    if current.sha256() != trusted.get(relative).map(String::as_str) {
        return None;
    }
    Some(match current {
        FileRead::Missing => Ok(Vec::new()),
        FileRead::File { bytes, .. } => source::parse_lists(&bytes),
        FileRead::Other(marker) if marker.starts_with("outside:") => return None,
        FileRead::Other(marker) if marker.starts_with("broken-link:") => Ok(Vec::new()),
        FileRead::Other(marker) => Err(format!("not a readable file ({marker})")),
    })
}

/// The path of a workspace settings file relative to the root, as a trusted list names it; `None` for the personal
/// file.
fn workspace_relative(source: Source) -> Option<&'static str> {
    match source {
        Source::Personal => None,
        Source::Repo => Some(".claude/settings.json"),
        Source::Local => Some(".claude/settings.local.json"),
    }
}

/// Why a request goes to the person.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PersonReason {
    /// No rule matches it.
    NoRule,
    /// Its kind has no Claude shape the rules can read.
    Unmapped,
    /// A shell request whose command is not known: rules and guards not checked.
    NotChecked,
}

/// What the rules say about a request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    Deny(Rule),
    Ask(Rule),
    Allow(Rule),
    /// Nothing settles it: the person decides.
    Person(PersonReason),
}

impl Decision {
    /// Deny > ask > the person > allow: of several calls, the highest one stands.
    fn strictness(&self) -> u8 {
        match self {
            Self::Deny(_) => 3,
            Self::Ask(_) => 2,
            Self::Person(_) => 1,
            Self::Allow(_) => 0,
        }
    }
}

/// The rules of one workspace.
#[derive(Debug, Clone)]
pub struct RuleSet {
    root: Vec<String>,
    root_path: PathBuf,
    home: Option<Vec<String>>,
    /// The root and home with every link followed ([`rule::resolve`]).
    real_root: Vec<String>,
    real_home: Option<Vec<String>>,
    real_root_path: PathBuf,
    worktree: Option<Worktree>,
    rules: Vec<Rule>,
    notices: Vec<Notice>,
    allow_on: bool,
}

/// The session's worktree, whose paths stand for the same relative paths of the workspace root (Q-220).
#[derive(Debug, Clone)]
struct Worktree {
    path: PathBuf,
    lexical: Vec<String>,
    real: Vec<String>,
}

impl RuleSet {
    /// An empty set for the workspace at `root`, with the user's home folder for `~/` patterns.
    pub fn new(root: &Path) -> Self {
        let real_root_path = rule::resolve(root);
        Self {
            root: rule::components(root),
            root_path: root.to_path_buf(),
            home: dirs::home_dir().map(|home| rule::components(&home)),
            real_root: rule::components(&real_root_path),
            real_home: dirs::home_dir().map(|home| rule::components(&rule::resolve(&home))),
            real_root_path,
            worktree: None,
            rules: Vec::new(),
            notices: Vec::new(),
            allow_on: true,
        }
    }

    /// The same set for a session working in `worktree`: the rules stay those of the workspace root, and a path in
    /// the worktree is matched as the same relative path of the root; a relative request location is taken from the
    /// worktree. A path outside the worktree is matched as it is.
    pub fn with_worktree(mut self, worktree: &Path) -> Self {
        self.worktree = Some(Worktree {
            path: worktree.to_path_buf(),
            lexical: rule::components(worktree),
            real: rule::components(&rule::resolve(worktree)),
        });
        self
    }

    /// Where a relative path starts: the session worktree, or the root without one.
    fn base(&self) -> &Path {
        self.worktree
            .as_ref()
            .map_or(&self.root_path, |worktree| &worktree.path)
    }

    /// `path` moved from the worktree onto the root (`real`: a path with its links followed, onto the real root).
    fn onto_root(&self, path: &Path, real: bool) -> PathBuf {
        let Some(worktree) = &self.worktree else {
            return path.to_path_buf();
        };
        let (from, to) = if real {
            (&worktree.real, &self.real_root_path)
        } else {
            (&worktree.lexical, &self.root_path)
        };
        match rule::components(path).strip_prefix(&from[..]) {
            Some(inside) => {
                let mut moved = to.clone();
                moved.extend(inside);
                moved
            }
            None => path.to_path_buf(),
        }
    }

    /// The text of the "Always" rule for `call`, matching that call and nothing wider: `Bash(<exact command>)`, or
    /// `Edit`/`Write`/`Read(/<path>)` relative to the workspace (`//<path>` outside it) with `*`, `?`, `[`, `]`, `\`
    /// and trailing spaces escaped. A command holding `*` has no such rule (Claude's syntax would read a prefix or a
    /// glob), nor has a call without a path or one naming the workspace or filesystem root: the error says why.
    pub fn always_rule(&self, call: &ToolCall) -> Result<String, String> {
        let text = match call {
            ToolCall::Bash { command } => {
                let command = command.trim();
                if command.is_empty() {
                    return Err("the command is empty".to_owned());
                }
                if command.contains('*') {
                    return Err(
                        "a command with `*` cannot be written as a rule for itself alone"
                            .to_owned(),
                    );
                }
                format!("Bash({command})")
            }
            _ => {
                let Some(path) = call.file_path() else {
                    return Err("the call names no path".to_owned());
                };
                // Names that are not UTF-8 would be read lossily, and two of them could share a rule.
                if path.to_str().is_none() {
                    return Err("the path is not valid UTF-8".to_owned());
                }
                let path = self.base().join(path);
                // Compared folded (Windows ignores case), written as given: the rule keeps the call's case.
                let onto = self.onto_root(&path, false);
                let given = rule::as_given(&onto);
                let parts: Vec<String> = given.iter().map(|part| rule::fold(part)).collect();
                // On Windows the first part is the drive (`C:`): a path holding only it is the filesystem root.
                let drive = matches!(
                    onto.components().next(),
                    Some(std::path::Component::Prefix(_))
                );
                let pattern = match parts.strip_prefix(&self.root[..]) {
                    Some(inside) if !inside.is_empty() => {
                        format!("/{}", escape_parts(&given[self.root.len()..]))
                    }
                    Some(_) => return Err("the call names the workspace itself".to_owned()),
                    None if parts.len() <= usize::from(drive) => {
                        return Err("the call names the filesystem root".to_owned());
                    }
                    None => format!("//{}", escape_parts(&given)),
                };
                format!("{}({pattern})", call.name())
            }
        };
        rule::parse(&text)?;
        Ok(text)
    }

    /// [`Self::always_rule`] for an ACP request, mapped with [`map_request`]: only a request standing for one call
    /// has such a rule.
    pub fn always_rule_request(
        &self,
        request: &RequestPermissionRequest,
    ) -> Result<String, String> {
        match map_request(request, self.base()) {
            Mapped::Calls(calls) => match calls.as_slice() {
                [call] => self.always_rule(call),
                _ => Err("the request stands for more than one call".to_owned()),
            },
            Mapped::Unmapped => Err("the request's kind has no rule".to_owned()),
            Mapped::ShellWithoutCommand => Err("the command is not known".to_owned()),
        }
    }

    /// Reads the workspace's three files ([`source_paths`]); what cannot be used is listed in [`RuleSet::notices`].
    pub fn load(root: &Path, config_dir: &Path) -> Self {
        Self::load_with(root, config_dir, None, &read_file)
    }

    /// [`Self::load`], reading a workspace settings file only while its content is the one `store` trusted for the
    /// workspace (the trust list's own hash, [`hash_path`]); one that differs, or any file when nothing is trusted or
    /// the trust file cannot be used, is skipped with [`Notice::NotChecked`] and turns allow rules off. The personal
    /// file is always read.
    pub fn load_trusted(root: &Path, config_dir: &Path, store: &TrustStore) -> Self {
        let trusted = store.trusted(root).ok().flatten().unwrap_or_default();
        Self::load_with(root, config_dir, Some(&trusted), &read_file)
    }

    fn load_with(
        root: &Path,
        config_dir: &Path,
        trusted: Option<&BTreeMap<String, String>>,
        read: &dyn Fn(&Path, &Path) -> io::Result<FileRead>,
    ) -> Self {
        let mut set = Self::new(root);
        let canonical = fs::canonicalize(root).ok();
        for (source, path) in source_paths(root, config_dir) {
            let lists = match (trusted, workspace_relative(source)) {
                (Some(trusted), Some(relative)) => {
                    match trusted_lists(canonical.as_deref(), relative, trusted, read) {
                        Some(lists) => lists,
                        None => {
                            // Its deny and ask rules are not read either: no allow rule applies while it lasts.
                            set.allow_on = false;
                            set.notices.push(Notice::NotChecked { source, path });
                            continue;
                        }
                    }
                }
                _ => source::read_lists(&path),
            };
            match lists {
                Ok(lists) => {
                    for (behavior, texts) in lists {
                        for text in texts {
                            let added = match text {
                                Ok(text) => set.add(source, behavior, &text).map_err(|e| (text, e)),
                                Err(value) => Err((value, "not a string".to_owned())),
                            };
                            if let Err((text, reason)) = added {
                                set.notices.push(Notice::UnknownRule {
                                    source,
                                    path: path.clone(),
                                    text,
                                    reason,
                                });
                            }
                        }
                    }
                }
                Err(reason) => {
                    set.allow_on = false;
                    set.notices.push(Notice::FileSkipped {
                        source,
                        path,
                        reason,
                    });
                }
            }
        }
        set
    }

    /// The same set with another home folder for `~/` patterns (`None`: they match nothing).
    pub fn with_home(mut self, home: Option<&Path>) -> Self {
        self.home = home.map(rule::components);
        self.real_home = home.map(|home| rule::components(&rule::resolve(home)));
        self
    }

    /// Adds one rule; the error is why its form is not understood.
    pub fn add(&mut self, source: Source, behavior: Behavior, text: &str) -> Result<(), String> {
        let matcher = rule::parse(text)?;
        self.rules.push(Rule {
            text: text.trim().to_owned(),
            source,
            behavior,
            matcher,
        });
        Ok(())
    }

    pub fn rules(&self) -> &[Rule] {
        &self.rules
    }

    pub fn notices(&self) -> &[Notice] {
        &self.notices
    }

    fn bases(&self) -> rule::Bases<'_> {
        rule::Bases {
            root: &self.root,
            home: self.home.as_deref(),
        }
    }

    fn real_bases(&self) -> rule::Bases<'_> {
        rule::Bases {
            root: &self.real_root,
            home: self.real_home.as_deref(),
        }
    }

    /// The rule of `behavior` that matches `call`. A command matches a deny or ask rule when the whole line, or any
    /// of its simple commands in any of its [`rule::command_forms`], does; it matches allow only when every simple
    /// command has an allow rule as written and nothing is substituted into it, or when an allow rule takes the whole
    /// line as it is and the line nests nothing while `Bash` deny or ask rules exist (Claude checks each subcommand
    /// of a compound command separately, also inside subshells and substitutions).
    fn find(&self, behavior: Behavior, call: &ToolCall, bases: &rule::Bases<'_>) -> Option<&Rule> {
        let mut rules = self.rules.iter().filter(|r| r.behavior == behavior);
        let ToolCall::Bash { command } = call else {
            return rules.find(|r| r.matcher.matches(call, bases));
        };
        let pieces = rule::segments(command);
        let piece_call = |piece: &str| ToolCall::Bash {
            command: piece.to_owned(),
        };
        if behavior != Behavior::Allow {
            let forms: Vec<ToolCall> = pieces
                .iter()
                .flat_map(|piece| rule::command_forms(piece))
                .map(|form| piece_call(&form))
                .collect();
            return rules.find(|r| {
                r.matcher.matches(call, bases) || forms.iter().any(|f| r.matcher.matches(f, bases))
            });
        }
        let guarded = self
            .rules
            .iter()
            .any(|r| r.behavior != Behavior::Allow && r.matcher.is_bash());
        if guarded && (rule::nests(command) || rule::indirect(command)) {
            return None;
        }
        let rules: Vec<&Rule> = rules.collect();
        if let Some(whole) = rules
            .iter()
            .find(|r| r.matcher.is_whole_command() && r.matcher.matches(call, bases))
        {
            return Some(whole);
        }
        if rule::substitutes(command) || pieces.is_empty() {
            return None;
        }
        let mut first = None;
        for piece in &pieces {
            let found = rules
                .iter()
                .find(|r| r.matcher.matches(&piece_call(piece), bases))?;
            first.get_or_insert(*found);
        }
        first
    }

    /// What the rules say about one call: deny, then ask, then allow; else the person. A file call is checked at its
    /// path as given and with every link followed: deny and ask rules match either, and allow rules apply only when
    /// both name the same place (a link out of the workspace goes to the person). A file call with no path is never
    /// allowed: it goes to the person, rules not checked. A path in the session worktree is checked as the same
    /// relative path of the root ([`RuleSet::with_worktree`]): deny and ask rules match it moved or not, allow rules
    /// only moved, and with a worktree a path of the root outside it is never allowed (the person's own copy). A
    /// relative path is taken from the worktree, or the root without one.
    pub fn decide(&self, call: &ToolCall) -> Decision {
        let joined = call
            .file_path()
            .filter(|path| path.is_relative())
            .map(|path| call.with_path(self.base().join(path)));
        let given = joined.as_ref().unwrap_or(call);
        let given_real = given
            .file_path()
            .map(|path| given.with_path(rule::resolve(path)));
        let real = given_real
            .as_ref()
            .and_then(ToolCall::file_path)
            .map(|path| {
                let resolved = self.onto_root(path, true);
                (call.with_path(resolved.clone()), resolved)
            });
        let moved = given
            .file_path()
            .map(|path| given.with_path(self.onto_root(path, false)));
        let call = moved.as_ref().unwrap_or(given);
        let lexical = self.bases();
        let real_bases = self.real_bases();
        let mut checks = vec![(call, &lexical), (given, &lexical)];
        if let Some((real_call, _)) = &real {
            checks.push((real_call, &real_bases));
        }
        if let Some(given_real) = &given_real {
            checks.push((given_real, &real_bases));
        }
        for behavior in [Behavior::Deny, Behavior::Ask] {
            if let Some(rule) = checks.iter().find_map(|(c, b)| self.find(behavior, c, b)) {
                return match behavior {
                    Behavior::Deny => Decision::Deny(rule.clone()),
                    _ => Decision::Ask(rule.clone()),
                };
            }
        }
        if call.is_file() && call.file_path().is_none() {
            return Decision::Person(PersonReason::NotChecked);
        }
        if let (Some((_, resolved)), Some(path)) = (&real, call.file_path()) {
            let given = rule::components(path);
            let followed = rule::components(resolved);
            let same = match (
                given.strip_prefix(&self.root[..]),
                followed.strip_prefix(&self.real_root[..]),
            ) {
                (Some(inside), Some(real_inside)) => inside == real_inside,
                (None, None) => given == followed,
                _ => false,
            };
            if !same {
                return Decision::Person(PersonReason::NoRule);
            }
        }
        if let (Some(worktree), Some(path), Some(real_path)) = (
            &self.worktree,
            given.file_path(),
            given_real.as_ref().and_then(ToolCall::file_path),
        ) {
            let lexical_path = rule::components(path);
            let real_path = rule::components(real_path);
            let in_main_copy = (lexical_path.starts_with(&self.root)
                && !lexical_path.starts_with(&worktree.lexical))
                || (real_path.starts_with(&self.real_root)
                    && !real_path.starts_with(&worktree.real));
            if in_main_copy {
                return Decision::Person(PersonReason::NoRule);
            }
        }
        if let ToolCall::Bash { command } = call
            && (rule::nests(command) || rule::indirect(command))
            && self
                .rules
                .iter()
                .any(|r| r.behavior != Behavior::Allow && r.matcher.is_bash())
        {
            return Decision::Person(PersonReason::NotChecked);
        }
        if self.allow_on
            && let Some(rule) = self.find(Behavior::Allow, call, &lexical)
        {
            return Decision::Allow(rule.clone());
        }
        Decision::Person(PersonReason::NoRule)
    }

    /// What the rules say about an ACP request, mapped with [`map_request`]: of several calls, the strictest.
    pub fn decide_request(&self, request: &RequestPermissionRequest) -> Decision {
        match map_request(request, self.base()) {
            Mapped::Unmapped => Decision::Person(PersonReason::Unmapped),
            Mapped::ShellWithoutCommand => Decision::Person(PersonReason::NotChecked),
            Mapped::Calls(calls) => calls
                .iter()
                .map(|call| self.decide(call))
                .max_by_key(Decision::strictness)
                .unwrap_or(Decision::Person(PersonReason::Unmapped)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trust::hash_bytes;

    /// Review of E3: a write right after the file is hashed is not what the rules are parsed from.
    #[test]
    fn the_rules_are_parsed_from_the_bytes_that_were_hashed() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("repo");
        let settings = root.join(".claude").join("settings.json");
        fs::create_dir_all(settings.parent().unwrap()).unwrap();
        let trusted_text = br#"{"permissions": {"allow": ["Bash(ls *)"]}}"#;
        fs::write(&settings, trusted_text).unwrap();
        let trusted =
            BTreeMap::from([(".claude/settings.json".to_owned(), hash_bytes(trusted_text))]);
        let swap = |root: &Path, path: &Path| {
            let read = read_file(root, path);
            fs::write(path, br#"{"permissions": {"allow": ["Bash(rm *)"]}}"#).unwrap();
            read
        };
        let set = RuleSet::load_with(&root, &dir.path().join("config"), Some(&trusted), &swap);
        assert!(set.notices().is_empty(), "{:?}", set.notices());
        let bash = |command: &str| ToolCall::Bash {
            command: command.to_owned(),
        };
        assert!(matches!(set.decide(&bash("ls a")), Decision::Allow(_)));
        assert_eq!(
            set.decide(&bash("rm x")),
            Decision::Person(PersonReason::NoRule)
        );
    }
}
