//! The paths read out of settings files: the scripts hook command lines run (Q-222) and Gemini's `context.fileName`
//! (Q-223). A settings file that is missing, empty or a folder adds nothing. One that cannot be read or understood
//! (not JSON once comments are taken out, nested deeper than [`MAX_DEPTH`], a fifo) adds a marker entry the dialog
//! shows, `could not be read: <path>`, so the list fails closed; bytes that are not UTF-8 are read as U+FFFD. A hook
//! command line the list cannot follow (an unknown variable, a backtick, a `cd`) adds a `command not understood`
//! marker beside the scripts it does find.
//!
//! Sources, none verified for this list [U, 2026-12-07]: Claude Code hooks are read from `~/.claude/settings.json`,
//! `.claude/settings.json` and `.claude/settings.local.json` and get `CLAUDE_PROJECT_DIR`
//! (https://code.claude.com/docs/en/hooks); Gemini CLI hooks are read from its settings files and get
//! `GEMINI_PROJECT_DIR`, and its context files are named by `context.fileName` (older `contextFileName`)
//! (https://github.com/google-gemini/gemini-cli/blob/main/docs/reference/configuration.md and docs/hooks/).

use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use serde::Deserialize;
use serde_json::Value;

use super::{Hashed, Node, Outside, Settings, hashed, slashes};

/// The settings files in the workspace whose hooks run command lines, per agent [U, 2026-12-07, see the module].
const HOOK_SETTINGS: &[(&str, &str)] = &[
    ("claude", ".claude/settings.json"),
    ("claude", ".claude/settings.local.json"),
    ("gemini", ".gemini/settings.json"),
];

/// The user settings files, under the home folder, whose hooks run command lines, per agent [U, 2026-12-07].
const USER_SETTINGS: &[(&str, &str)] = &[
    ("claude", ".claude/settings.json"),
    ("gemini", ".gemini/settings.json"),
];

/// The variables hook command lines get for the workspace: `CLAUDE_PROJECT_DIR` (Claude Code) and
/// `GEMINI_PROJECT_DIR` (Gemini CLI) [U, 2026-12-07, see the module].
const WORKSPACE_VARIABLES: [&str; 2] = ["CLAUDE_PROJECT_DIR", "GEMINI_PROJECT_DIR"];

/// The deepest nesting a settings file may have: deeper, it counts as not read (the parser has no recursion limit,
/// this keeps the stack safe).
const MAX_DEPTH: usize = 512;

/// How many times a word holding a command line (the argument of `sh -c`) is split again.
const MAX_SPLITS: usize = 4;

/// What `agent` loads beyond its fixed paths: its hooks' scripts and (Gemini) its context files.
pub(super) fn extra(root: &Path, agent: &str, settings: &Settings) -> Vec<Hashed> {
    let mut found = Vec::new();
    let mut gemini = Vec::new();
    for (owner, file) in HOOK_SETTINGS {
        if *owner != agent {
            continue;
        }
        match read_inside(root, file) {
            Parsed::Value(value) => {
                hooks(root, file, &value, true, &mut found);
                gemini.push(value);
            }
            Parsed::Unreadable => found.push(not_read(file)),
            Parsed::Absent => {}
        }
    }
    if let Some(home) = &settings.home {
        for (owner, file) in USER_SETTINGS {
            if *owner != agent {
                continue;
            }
            let path = home.join(file);
            match read_outside(&path) {
                Parsed::Value(value) => {
                    hooks(root, &slashes(&path), &value, false, &mut found);
                    gemini.push(value);
                }
                Parsed::Unreadable => found.push(not_read(&slashes(&path))),
                Parsed::Absent => {}
            }
        }
    }
    if agent != "gemini" {
        return found;
    }
    for path in &settings.gemini {
        match read_outside(path) {
            Parsed::Value(value) => gemini.push(value),
            Parsed::Unreadable => found.push(not_read(&slashes(path))),
            Parsed::Absent => {}
        }
    }
    for value in &gemini {
        found.extend(
            context_names(value)
                .iter()
                .filter_map(|name| resolve(root, name, true)),
        );
    }
    found
}

/// The scripts the hook command lines of one settings file run. From the workspace's settings (`project`), a script
/// outside the workspace is listed as such and a line not understood adds a marker; from the user's, only workspace
/// files are listed (Q-215).
fn hooks(root: &Path, file: &str, value: &Value, project: bool, found: &mut Vec<Hashed>) {
    let mut lines = Vec::new();
    if let Some(hooks) = value.get("hooks") {
        commands(hooks, &mut lines);
    }
    let workspace = root.to_string_lossy();
    for line in lines {
        let mut all = Vec::new();
        split(&line, 0, &mut all);
        found.extend(all.iter().filter_map(|word| resolve(root, word, project)));
        let unknown = line.contains('`')
            || all.iter().any(|word| {
                word == "cd" || word == "pushd" || expand(word, &workspace).contains('$')
            });
        if project && unknown {
            found.push(Hashed {
                path: format!("{file} command: {line}"),
                sha256: "not-understood".to_owned(),
                outside: Vec::new(),
                note: Some(format!("command not understood: {line}")),
            });
        }
    }
}

/// The marker entry of a settings file that could not be read.
fn not_read(file: &str) -> Hashed {
    Hashed {
        path: format!("{file}#settings"),
        sha256: "not-read".to_owned(),
        outside: Vec::new(),
        note: Some(format!("could not be read: {file}")),
    }
}

/// A settings file, read.
enum Parsed {
    /// Missing, empty or a folder.
    Absent,
    Value(Value),
    /// Not a regular file, not readable or not understood.
    Unreadable,
}

/// A settings file inside the workspace, read only when it is a regular file (never a fifo); through a link leaving
/// the workspace, its target is read as an outside file.
fn read_inside(root: &Path, relative: &str) -> Parsed {
    match Node::of(root, &root.join(relative)) {
        None | Some(Node::Folder(_)) => Parsed::Absent,
        Some(Node::File(file)) => read_file(&file),
        Some(Node::Outside(target)) => read_outside(Path::new(&target)),
        Some(Node::Marker(_)) => Parsed::Unreadable,
    }
}

/// A settings file outside the workspace, read only when it is a regular file.
fn read_outside(path: &Path) -> Parsed {
    match fs::metadata(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Parsed::Absent,
        Err(_) => Parsed::Unreadable,
        Ok(metadata) if metadata.is_dir() => Parsed::Absent,
        Ok(metadata) if metadata.is_file() => read_file(path),
        Ok(_) => Parsed::Unreadable,
    }
}

/// A file checked to be a regular file, read through its handle (checked again, in case it was swapped).
fn read_file(path: &Path) -> Parsed {
    let read = fs::File::open(path).and_then(|mut file| {
        if !file.metadata()?.is_file() {
            return Ok(None);
        }
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        Ok(Some(bytes))
    });
    match read {
        Ok(Some(bytes)) => parse(&bytes),
        _ => Parsed::Unreadable,
    }
}

fn parse(bytes: &[u8]) -> Parsed {
    let plain = strip_comments(&String::from_utf8_lossy(bytes));
    if plain.trim().is_empty() {
        return Parsed::Absent;
    }
    if depth(&plain) > MAX_DEPTH {
        return Parsed::Unreadable;
    }
    let mut reader = serde_json::Deserializer::from_str(&plain);
    reader.disable_recursion_limit();
    match Value::deserialize(&mut reader).and_then(|value| reader.end().map(|()| value)) {
        Ok(value) => Parsed::Value(value),
        Err(_) => Parsed::Unreadable,
    }
}

/// The deepest nesting of `[` and `{` outside strings.
fn depth(plain: &str) -> usize {
    let (mut deepest, mut current, mut in_string, mut escaped) = (0, 0usize, false, false);
    for c in plain.chars() {
        if in_string {
            match (escaped, c) {
                (true, _) => escaped = false,
                (false, '\\') => escaped = true,
                (false, '"') => in_string = false,
                _ => {}
            }
            continue;
        }
        match c {
            '"' => in_string = true,
            '[' | '{' => {
                current += 1;
                deepest = deepest.max(current);
            }
            ']' | '}' => current = current.saturating_sub(1),
            _ => {}
        }
    }
    deepest
}

/// JSON with `//` and `/* */` comments (Gemini's settings allow them) made plain JSON.
fn strip_comments(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut in_string = false;
    while let Some(c) = chars.next() {
        if in_string {
            plain.push(c);
            if c == '\\' {
                plain.extend(chars.next());
            } else if c == '"' {
                in_string = false;
            }
            continue;
        }
        match (c, chars.peek()) {
            ('"', _) => {
                in_string = true;
                plain.push(c);
            }
            ('/', Some('/')) => {
                for next in chars.by_ref() {
                    if next == '\n' {
                        plain.push('\n');
                        break;
                    }
                }
            }
            ('/', Some('*')) => {
                chars.next();
                let mut previous = ' ';
                for next in chars.by_ref() {
                    if previous == '*' && next == '/' {
                        break;
                    }
                    previous = next;
                }
                plain.push(' ');
            }
            _ => plain.push(c),
        }
    }
    plain
}

/// Every string under a `command` key, at any depth: Claude's and Gemini's hooks share that shape.
fn commands(value: &Value, lines: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            for (key, inner) in map {
                match inner {
                    Value::String(line) if key == "command" => lines.push(line.clone()),
                    _ => commands(inner, lines),
                }
            }
        }
        Value::Array(items) => items.iter().for_each(|item| commands(item, lines)),
        _ => {}
    }
}

/// Gemini's context file names: `context.fileName` (or the older `contextFileName`), a string or a list
/// [U, 2026-12-07, see the module].
fn context_names(value: &Value) -> Vec<String> {
    let names = value
        .pointer("/context/fileName")
        .or_else(|| value.get("contextFileName"));
    match names {
        Some(Value::String(name)) => vec![name.clone()],
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect(),
        _ => Vec::new(),
    }
}

/// The characters that split words outside quotes, besides whitespace.
const SEPARATORS: &str = ";&|()<>`";

/// The words of `line` and, for a word that is itself a command line (the argument of `sh -c`, a backtick's
/// content), its words too, up to [`MAX_SPLITS`] levels.
fn split(line: &str, level: usize, all: &mut Vec<String>) {
    for word in words(line) {
        let nested = word
            .chars()
            .any(|c| c.is_whitespace() || SEPARATORS.contains(c) || "'\"\\".contains(c));
        if nested && level < MAX_SPLITS {
            split(&word, level + 1, all);
        }
        all.push(word);
    }
}

/// A command line split into words as a POSIX shell would (quotes, backslashes), with [`SEPARATORS`] outside quotes
/// splitting words too. Variables are left as written.
fn words(line: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut word = String::new();
    let mut started = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\'' => {
                started = true;
                for next in chars.by_ref() {
                    if next == '\'' {
                        break;
                    }
                    word.push(next);
                }
            }
            '"' => {
                started = true;
                while let Some(next) = chars.next() {
                    match next {
                        '"' => break,
                        '\\' => match chars.peek() {
                            Some(&escaped @ ('"' | '\\' | '$' | '`')) => {
                                word.push(escaped);
                                chars.next();
                            }
                            _ => word.push('\\'),
                        },
                        _ => word.push(next),
                    }
                }
            }
            '\\' => {
                started = true;
                word.extend(chars.next());
            }
            c if c.is_whitespace() || SEPARATORS.contains(c) => {
                if started {
                    found.push(std::mem::take(&mut word));
                    started = false;
                }
            }
            _ => {
                started = true;
                word.push(c);
            }
        }
    }
    if started {
        found.push(word);
    }
    found
}

/// `word` with the workspace variables replaced by `workspace`: `$V`, `${V}`, and `${V:-x}`, `${V-x}`, `${V:=x}`,
/// `${V=x}` (the variable is always set, so the default is never used). Any other `$` stays.
fn expand(word: &str, workspace: &str) -> String {
    let mut expanded = String::with_capacity(word.len());
    let mut rest = word;
    while let Some(at) = rest.find('$') {
        expanded.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        match WORKSPACE_VARIABLES
            .iter()
            .find_map(|variable| after_variable(after, variable))
        {
            Some(tail) => {
                expanded.push_str(workspace);
                rest = tail;
            }
            None => {
                expanded.push('$');
                rest = after;
            }
        }
    }
    expanded.push_str(rest);
    expanded
}

/// What follows a use of `variable` at the start of `text` (the text after a `$`), if `text` starts with one.
fn after_variable<'a>(text: &'a str, variable: &str) -> Option<&'a str> {
    if let Some(braced) = text
        .strip_prefix('{')
        .and_then(|inner| inner.strip_prefix(variable))
    {
        if let Some(tail) = braced.strip_prefix('}') {
            return Some(tail);
        }
        let default = [":-", "-", ":=", "="]
            .iter()
            .find_map(|operator| braced.strip_prefix(operator))?;
        return default.find('}').map(|close| &default[close + 1..]);
    }
    let tail = text.strip_prefix(variable)?;
    let more = tail.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_');
    (!more).then_some(tail)
}

/// A word of a command line (or a context file name) as a path: resolved against the workspace, after the workspace
/// variables, through the links on the way (see [`physical`]). Inside the workspace, a file there is hashed (not a
/// folder, not the workspace itself); outside it (absolute, `~`, or `..` leaving it), an existing regular file is
/// listed as outside, its content not checked, when `outside_too`.
fn resolve(root: &Path, word: &str, outside_too: bool) -> Option<Hashed> {
    let expanded = expand(word, &root.to_string_lossy());
    if expanded.is_empty() || expanded.contains('$') {
        return None;
    }
    if expanded == "~" || expanded.starts_with("~/") {
        return outside_too.then(|| outside(expanded.clone(), expanded));
    }
    let path = physical(&root.join(&expanded));
    match path.strip_prefix(root) {
        Ok(relative) if relative.as_os_str().is_empty() => None,
        Ok(relative) => match Node::of(root, &path)? {
            Node::Folder(_) => None,
            _ => hashed(root, &slashes(relative), &path),
        },
        Err(_) => {
            if !outside_too || !fs::metadata(&path).ok()?.is_file() {
                return None;
            }
            let target = fs::canonicalize(&path).map_or_else(|_| slashes(&path), |t| slashes(&t));
            Some(outside(slashes(&path), target))
        }
    }
}

fn outside(path: String, target: String) -> Hashed {
    Hashed {
        sha256: format!("outside:{target}"),
        outside: vec![Outside {
            path: path.clone(),
            target,
        }],
        path,
        note: None,
    }
}

/// `path` as the system reads it: a `..` goes up from where the links before it lead, and the folder holding the last
/// name is made canonical, so `link/../x.sh` names the file that really runs. What does not exist keeps its name.
fn physical(path: &Path) -> PathBuf {
    let mut plain = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if let Ok(real) = fs::canonicalize(&plain) {
                    plain = real;
                }
                plain.pop();
            }
            other => plain.push(other),
        }
    }
    match (plain.parent(), plain.file_name()) {
        (Some(parent), Some(name)) => fs::canonicalize(parent)
            .map(|parent| parent.join(name))
            .unwrap_or(plain),
        _ => plain,
    }
}
