//! One permission rule in Claude Code's syntax (<https://code.claude.com/docs/en/permissions>, "Permission rule
//! syntax") and how it matches a [`ToolCall`]. Only the forms T8 names are understood: a bare tool name,
//! `Bash(<command>)`, `Bash(<prefix>:*)` / `Bash(<prefix> *)` (and `*` anywhere in the command), and
//! `Edit`/`Write`/`Read(<gitignore-style path>)`. Anything else is refused with a reason, never guessed.

use std::path::{Component, Path, PathBuf, Prefix};

use super::ToolCall;

/// What a rule's text means, once understood.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Matcher {
    /// A bare tool name: every call of that tool (`Edit` also covers `Write`, as in Claude).
    Tool(String),
    Bash(BashPattern),
    Path(PathTool, PathPattern),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PathTool {
    /// Covers `Edit` and `Write` calls ("Edit rules apply to all built-in tools that edit files").
    Edit,
    Write,
    Read,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum BashPattern {
    /// `Bash(*)`.
    Any,
    /// `Bash(npm run build)`: that command and nothing else.
    Exact(String),
    /// `Bash(npm run test:*)` or `Bash(npm run test *)`: the prefix alone or followed by a space and anything, so
    /// `Bash(ls *)` matches `ls -la` and not `lsof`.
    Prefix(String),
    /// `*` elsewhere (`Bash(git * main)`): each `*` stands for any text.
    Glob(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Base {
    /// `//path`: from the filesystem root.
    Root,
    /// `~/path`: from the home folder.
    Home,
    /// `/path`, `./path` or `path`: from the workspace root.
    Workspace,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct PathPattern {
    base: Base,
    /// The pattern's components, case-folded where the system ignores case.
    parts: Vec<String>,
    /// A pattern with no `/` inside matches a component at any depth, as in `.gitignore`.
    anchored: bool,
    /// A trailing `/` matches only what is under a folder of that name.
    dir_only: bool,
}

/// Reads a rule's text; the error is the reason it is not understood.
pub(super) fn parse(text: &str) -> Result<Matcher, String> {
    let text = text.trim();
    let Some(open) = text.find('(') else {
        return if is_tool_name(text) {
            Ok(Matcher::Tool(text.to_owned()))
        } else {
            Err("not a tool name".to_owned())
        };
    };
    let (tool, rest) = (&text[..open], &text[open + 1..]);
    let Some(spec) = rest.strip_suffix(')') else {
        return Err("no closing parenthesis".to_owned());
    };
    if spec.is_empty() {
        return Err("empty specifier".to_owned());
    }
    match tool {
        "Bash" => bash_pattern(spec).map(Matcher::Bash),
        "Edit" => path_pattern(spec).map(|p| Matcher::Path(PathTool::Edit, p)),
        "Write" => path_pattern(spec).map(|p| Matcher::Path(PathTool::Write, p)),
        "Read" => path_pattern(spec).map(|p| Matcher::Path(PathTool::Read, p)),
        _ if is_tool_name(tool) => Err(format!("`{tool}(...)` specifiers are not understood")),
        _ => Err("not a tool name".to_owned()),
    }
}

fn is_tool_name(text: &str) -> bool {
    !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn bash_pattern(spec: &str) -> Result<BashPattern, String> {
    if spec == "*" {
        return Ok(BashPattern::Any);
    }
    // The legacy `:*` is the same as ` *`, also after another `*` (`Bash(git push * --force:*)`).
    let spec = match spec.strip_suffix(":*") {
        Some(stem) => format!("{stem} *"),
        None => spec.to_owned(),
    };
    match spec.strip_suffix(" *") {
        Some(prefix) if !prefix.contains('*') && !prefix.trim().is_empty() => {
            Ok(BashPattern::Prefix(prefix.trim().to_owned()))
        }
        _ if spec.contains('*') => Ok(BashPattern::Glob(spec.trim().to_owned())),
        _ => Ok(BashPattern::Exact(spec.trim().to_owned())),
    }
}

fn path_pattern(spec: &str) -> Result<PathPattern, String> {
    // A `\` takes the next character as it is, as in `.gitignore`, but only before `*`, `?`, `[`, `]`, `\` or a
    // space: any other (a Windows path such as `C:\Users\me\.env`) is not understood, so it gives a notice.
    let mut chars = spec.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' if !matches!(chars.next(), Some('*' | '?' | '[' | ']' | '\\' | ' ')) => {
                return Err(
                    "a `\\` escapes only `*`, `?`, `[`, `]`, `\\` and a space; other escapes are not understood"
                        .to_owned(),
                );
            }
            '[' | ']' => return Err("character classes are not understood".to_owned()),
            _ => {}
        }
    }
    if spec.starts_with('!') {
        return Err("negation is not understood".to_owned());
    }
    let (base, rest, anchored) = if let Some(rest) = spec.strip_prefix("//") {
        (Base::Root, rest, true)
    } else if let Some(rest) = spec.strip_prefix("~/") {
        (Base::Home, rest, true)
    } else if let Some(rest) = spec.strip_prefix('/') {
        (Base::Workspace, rest, true)
    } else if let Some(rest) = spec.strip_prefix("./") {
        (Base::Workspace, rest, true)
    } else {
        (
            Base::Workspace,
            spec,
            spec.trim_end_matches('/').contains('/'),
        )
    };
    let dir_only = rest.ends_with('/');
    let parts: Vec<String> = rest
        .split('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .map(fold)
        .collect();
    if parts.iter().any(|part| part == "..") {
        return Err("`..` in a path pattern is not understood".to_owned());
    }
    Ok(PathPattern {
        base,
        parts,
        anchored,
        dir_only,
    })
}

/// The text as compared: lower case where the system ignores case (Windows).
pub(super) fn fold(text: &str) -> String {
    if cfg!(windows) {
        text.to_lowercase()
    } else {
        text.to_owned()
    }
}

/// A path as compared: its components, with `.` and `..` resolved and the root dropped, case-folded.
pub(super) fn components(path: &Path) -> Vec<String> {
    as_given(path).iter().map(|part| fold(part)).collect()
}

/// [`components`] before case folding, part for part: what a rule written from the path shows.
pub(super) fn as_given(path: &Path) -> Vec<String> {
    let mut parts: Vec<String> = Vec::new();
    for component in path.components() {
        match component {
            Component::Prefix(prefix) => parts.push(match prefix.kind() {
                Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => {
                    format!("{}:", char::from(letter).to_ascii_uppercase())
                }
                _ => prefix.as_os_str().to_string_lossy().into_owned(),
            }),
            Component::RootDir | Component::CurDir => {}
            Component::ParentDir => {
                parts.pop();
            }
            Component::Normal(name) => parts.push(name.to_string_lossy().into_owned()),
        }
    }
    parts
}

/// Where relative patterns and `~/` patterns start.
pub(super) struct Bases<'a> {
    pub root: &'a [String],
    pub home: Option<&'a [String]>,
}

impl Matcher {
    /// Whether the rule covers the call; a Bash rule is checked against `command` as given (see [`segments`]).
    pub(super) fn matches(&self, call: &ToolCall, bases: &Bases<'_>) -> bool {
        match (self, call) {
            (Self::Tool(name), call) => {
                name == call.name() || (name == "Edit" && matches!(call, ToolCall::Write { .. }))
            }
            (Self::Bash(pattern), ToolCall::Bash { command }) => pattern.matches(command),
            (Self::Path(tool, pattern), call) => {
                let path = match (tool, call) {
                    (
                        PathTool::Edit,
                        ToolCall::Edit { file_path } | ToolCall::Write { file_path },
                    )
                    | (PathTool::Write, ToolCall::Write { file_path })
                    | (PathTool::Read, ToolCall::Read { file_path }) => file_path,
                    _ => return false,
                };
                path.as_deref()
                    .is_some_and(|path| pattern.matches(&components(path), bases))
            }
            _ => false,
        }
    }

    /// Whether the rule is about `Bash`.
    pub(super) fn is_bash(&self) -> bool {
        matches!(self, Self::Bash(_)) || matches!(self, Self::Tool(name) if name == "Bash")
    }

    /// Whether the rule approves the exact text of a command, operators and all: `Bash` and `Bash(*)`, or an exact
    /// command.
    pub(super) fn is_whole_command(&self) -> bool {
        matches!(
            self,
            Self::Tool(_) | Self::Bash(BashPattern::Any | BashPattern::Exact(_))
        )
    }
}

impl BashPattern {
    fn matches(&self, command: &str) -> bool {
        let command = command.trim();
        match self {
            Self::Any => true,
            Self::Exact(exact) => command == exact,
            Self::Prefix(prefix) => {
                command == prefix
                    || command
                        .strip_prefix(prefix.as_str())
                        .is_some_and(|rest| rest.starts_with(char::is_whitespace))
            }
            Self::Glob(glob) => {
                let text: Vec<char> = command.chars().collect();
                let glob_matches =
                    |glob: &str| wildcard(&glob.chars().collect::<Vec<_>>(), &text, false);
                // A trailing ` *` also matches nothing more, as a prefix does.
                glob_matches(glob) || glob.strip_suffix(" *").is_some_and(glob_matches)
            }
        }
    }
}

/// The simple commands of a shell line, split at `;`, `&`, `|`, new lines (so also `&&`, `||` and `|&`),
/// parentheses and backticks (so the inside of `$(...)`, `<(...)`, `` `...` `` and `(...)` is a piece of its own), but
/// not at the redirections `>&`, `<&`, `&>` and `>|`. Quotes are not read: a separator inside quotes only makes more
/// pieces, which can stop an allow rule from matching and never stops a deny or ask rule.
pub(super) fn segments(command: &str) -> Vec<&str> {
    let mut pieces = Vec::new();
    let mut start = 0;
    let chars: Vec<(usize, char)> = command.char_indices().collect();
    for (position, &(index, c)) in chars.iter().enumerate() {
        let previous = position.checked_sub(1).map(|p| chars[p].1);
        let next = chars.get(position + 1).map(|&(_, c)| c);
        let split = match c {
            ';' | '\n' | '(' | ')' | '`' => true,
            '|' => previous != Some('>'),
            '&' => !matches!(previous, Some('>' | '<')) && next != Some('>'),
            _ => false,
        };
        if split {
            pieces.push(&command[start..index]);
            start = index + c.len_utf8();
        }
    }
    pieces.push(&command[start..]);
    pieces
        .into_iter()
        .map(str::trim)
        .filter(|piece| !piece.is_empty())
        .collect()
}

/// Programs that run the command after their own options: what follows them is checked too.
const WRAPPERS: [&str; 8] = [
    "sudo", "env", "command", "timeout", "nice", "nohup", "exec", "time",
];

/// Programs that run a command given as text or as their later words (`bash -c '...'`, `eval ...`, `xargs rm`,
/// `su -c ...`, `watch ...`); `find` runs the words after `-exec`/`-execdir`/`-ok`/`-okdir`. What follows them is
/// checked too, and a line holding one is never approved while deny or ask rules for `Bash` exist.
const EXECUTORS: [&str; 10] = [
    "bash", "sh", "zsh", "dash", "ksh", "su", "eval", "xargs", "watch", "find",
];

/// Running a file's commands in the current shell: never approved while deny or ask rules for `Bash` exist.
const SOURCES: [&str; 2] = ["source", "."];

/// The text with quotes and backslashes taken out, so `'r''m'`, `"rm -rf ~"` and `rm\ -rf` read as `rm -rf`.
fn unquote(text: &str) -> String {
    text.chars()
        .filter(|c| !matches!(c, '\'' | '"' | '\\'))
        .collect()
}

/// A program's name without its folder (`/bin/rm` → `rm`).
fn program(word: &str) -> &str {
    word.rsplit('/').next().unwrap_or(word)
}

/// The indexes of `words` where a command run by the piece can start: past `{`, `}`, `!`, `$` and `VAR=value`;
/// after a wrapper or an executor, every later word; after `find`, the word after each `-exec`-like option.
fn starts(words: &[String]) -> Vec<usize> {
    let mut reached = vec![false; words.len() + 1];
    let mut found = Vec::new();
    let mut queue = vec![0];
    while let Some(mut start) = queue.pop() {
        while words.get(start).is_some_and(|word| skippable(word)) {
            start += 1;
        }
        if reached[start] || start == words.len() {
            continue;
        }
        reached[start] = true;
        found.push(start);
        match program(&words[start]) {
            "find" => queue.extend((start + 1..words.len()).filter(|&i| {
                matches!(
                    words[i - 1].as_str(),
                    "-exec" | "-execdir" | "-ok" | "-okdir"
                )
            })),
            name if WRAPPERS.contains(&name) || EXECUTORS.contains(&name) => {
                queue.extend(start + 1..words.len());
            }
            _ => {}
        }
    }
    found
}

/// The forms of one piece a deny or ask rule is checked against: the piece, and, with and without its quotes, the
/// piece from each word where a command it runs can start ([`starts`]), also with the program's folder dropped.
/// Words are joined by one space.
pub(super) fn command_forms(piece: &str) -> Vec<String> {
    let mut forms = vec![piece.to_owned()];
    for text in [piece.to_owned(), unquote(piece)] {
        let words: Vec<String> = text.split_whitespace().map(str::to_owned).collect();
        for start in starts(&words) {
            forms.push(words[start..].join(" "));
            let name = program(&words[start]);
            if name != words[start] {
                let rest = &words[start + 1..];
                forms.push(
                    std::iter::once(name)
                        .chain(rest.iter().map(String::as_str))
                        .collect::<Vec<_>>()
                        .join(" "),
                );
            }
        }
    }
    forms
}

/// Whether a command runs commands the rules cannot read as written: an executor ([`EXECUTORS`]) or a sourced
/// file, anywhere a command can start.
pub(super) fn indirect(command: &str) -> bool {
    segments(command).iter().any(|piece| {
        let words: Vec<String> = unquote(piece)
            .split_whitespace()
            .map(str::to_owned)
            .collect();
        starts(&words).into_iter().any(|start| {
            let name = program(&words[start]);
            EXECUTORS.contains(&name) || SOURCES.contains(&name)
        })
    })
}

fn skippable(word: &str) -> bool {
    if matches!(word, "{" | "}" | "!" | "$") {
        return true;
    }
    word.split_once('=').is_some_and(|(name, _)| {
        !name.is_empty()
            && !name.starts_with(|c: char| c.is_ascii_digit())
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    })
}

/// Whether a command runs another inside it (`$(...)`, backticks, `<(...)`, `>(...)`), which no prefix can vouch for.
pub(super) fn substitutes(command: &str) -> bool {
    ["$(", "`", "<(", ">("]
        .iter()
        .any(|mark| command.contains(mark))
}

/// Whether a command substitutes or groups commands (`(...)`, `{ ...; }`): a rule that takes the whole line does not
/// approve it while deny or ask rules for `Bash` exist, since a piece hidden in it could escape them.
pub(super) fn nests(command: &str) -> bool {
    substitutes(command) || command.contains(['(', ')', '{', '}'])
}

/// `path` with every link followed: the deepest part that exists is made canonical and the rest added to it. When
/// nothing can be made canonical the path is returned as given.
pub(super) fn resolve(path: &Path) -> PathBuf {
    let mut existing = path;
    let mut rest = Vec::new();
    loop {
        if let Ok(real) = std::fs::canonicalize(existing) {
            let mut out = real;
            out.extend(rest.iter().rev());
            return out;
        }
        match (existing.file_name(), existing.parent()) {
            (Some(name), Some(parent)) => {
                rest.push(name);
                existing = parent;
            }
            _ => return path.to_path_buf(),
        }
    }
}

impl PathPattern {
    fn matches(&self, path: &[String], bases: &Bases<'_>) -> bool {
        let base: &[String] = match self.base {
            Base::Root => &[],
            Base::Home => match bases.home {
                Some(home) => home,
                None => return false,
            },
            Base::Workspace => bases.root,
        };
        let Some(relative) = path.strip_prefix(base) else {
            return false;
        };
        // A folder that matches covers everything under it, as an ignored folder does in `.gitignore`.
        let last = if self.dir_only {
            relative.len().saturating_sub(1)
        } else {
            relative.len()
        };
        if self.parts.is_empty() {
            return last > 0;
        }
        if self.anchored {
            (1..=last).any(|end| glob_parts(&self.parts, &relative[..end]))
        } else {
            relative[..last]
                .iter()
                .any(|name| glob_parts(&self.parts, std::slice::from_ref(name)))
        }
    }
}

/// `parts` against `names`, where a `**` part stands for any number of names.
fn glob_parts(parts: &[String], names: &[String]) -> bool {
    match parts.split_first() {
        None => names.is_empty(),
        Some((first, rest)) if first == "**" => {
            (0..=names.len()).any(|skip| glob_parts(rest, &names[skip..]))
        }
        Some((first, rest)) => names.split_first().is_some_and(|(name, others)| {
            wildcard(
                &first.chars().collect::<Vec<_>>(),
                &name.chars().collect::<Vec<_>>(),
                true,
            ) && glob_parts(rest, others)
        }),
    }
}

/// `*` (any text) and, when `question` is set (a path), `?` (one character) and `\` (the next character as it is)
/// against `text`.
fn wildcard(pattern: &[char], text: &[char], question: bool) -> bool {
    match pattern.split_first() {
        None => text.is_empty(),
        Some(('*', rest)) => (0..=text.len()).any(|skip| wildcard(rest, &text[skip..], question)),
        Some(('\\', rest)) if question => match (rest.split_first(), text.split_first()) {
            (Some((literal, rest)), Some((t, others))) => {
                t == literal && wildcard(rest, others, question)
            }
            _ => false,
        },
        Some((c, rest)) => text.split_first().is_some_and(|(t, others)| {
            (t == c || (question && *c == '?')) && wildcard(rest, others, question)
        }),
    }
}
