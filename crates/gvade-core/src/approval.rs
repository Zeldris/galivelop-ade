//! The ADE's approval rules (T8, Q-207, Q-211): the `permissions.{allow,ask,deny}` of a workspace's Claude settings
//! plus the person's own, read in Claude Code's syntax and applied to every agent's requests in Claude's order, deny
//! before ask before allow (<https://code.claude.com/docs/en/permissions>). A request no rule settles goes to the
//! person.

use std::fmt;
use std::path::{Path, PathBuf};

use crate::agent::acp::RequestPermissionRequest;

mod request;
mod rule;
mod source;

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
        }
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
    rules: Vec<Rule>,
    notices: Vec<Notice>,
    allow_on: bool,
}

impl RuleSet {
    /// An empty set for the workspace at `root`, with the user's home folder for `~/` patterns.
    pub fn new(root: &Path) -> Self {
        Self {
            root: rule::components(root),
            root_path: root.to_path_buf(),
            home: dirs::home_dir().map(|home| rule::components(&home)),
            real_root: rule::components(&rule::resolve(root)),
            real_home: dirs::home_dir().map(|home| rule::components(&rule::resolve(&home))),
            rules: Vec::new(),
            notices: Vec::new(),
            allow_on: true,
        }
    }

    /// Reads the workspace's three files ([`source_paths`]); what cannot be used is listed in [`RuleSet::notices`].
    pub fn load(root: &Path, config_dir: &Path) -> Self {
        let mut set = Self::new(root);
        for (source, path) in source_paths(root, config_dir) {
            match source::read_lists(&path) {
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
    /// allowed: it goes to the person, rules not checked.
    pub fn decide(&self, call: &ToolCall) -> Decision {
        let real = call.file_path().map(|path| {
            let resolved = rule::resolve(path);
            (call.with_path(resolved.clone()), resolved)
        });
        let lexical = self.bases();
        let real_bases = self.real_bases();
        let mut checks = vec![(call, &lexical)];
        if let Some((real_call, _)) = &real {
            checks.push((real_call, &real_bases));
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
        match map_request(request, &self.root_path) {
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
