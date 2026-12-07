//! The paths read out of settings files: the scripts hook command lines run (Q-222) and Gemini's `context.fileName`
//! (Q-223). A settings file that is missing, empty, not a regular file or not JSON (comments allowed) adds nothing;
//! its own hash is in the list anyway, so a change to it still asks again.

use std::fs;
use std::path::{Component, Path, PathBuf};

use serde_json::Value;

use super::{Hashed, Node, Outside, hashed, slashes};

/// The settings files in the workspace whose hooks run command lines, per agent.
const HOOK_SETTINGS: &[(&str, &str)] = &[
    ("claude", ".claude/settings.json"),
    ("claude", ".claude/settings.local.json"),
    ("gemini", ".gemini/settings.json"),
];

/// The variables hook command lines use for the workspace.
const WORKSPACE_VARIABLES: [&str; 2] = ["CLAUDE_PROJECT_DIR", "GEMINI_PROJECT_DIR"];

/// What `agent` loads beyond its fixed paths: its hooks' scripts and (Gemini) its context files.
pub(super) fn extra(root: &Path, agent: &str, gemini_settings: &[PathBuf]) -> Vec<Hashed> {
    let mut found = Vec::new();
    for (owner, settings) in HOOK_SETTINGS {
        if *owner != agent {
            continue;
        }
        let Some(value) = read_inside(root, settings) else {
            continue;
        };
        let mut lines = Vec::new();
        if let Some(hooks) = value.get("hooks") {
            commands(hooks, &mut lines);
        }
        for line in lines {
            found.extend(words(&line).iter().filter_map(|word| resolve(root, word)));
        }
    }
    if agent == "gemini" {
        let own = read_inside(root, ".gemini/settings.json");
        let others = gemini_settings.iter().filter_map(|path| read_outside(path));
        for value in own.into_iter().chain(others) {
            found.extend(
                context_names(&value)
                    .iter()
                    .filter_map(|name| resolve(root, name)),
            );
        }
    }
    found
}

/// A settings file inside the workspace, read only when it is a regular file there (never a fifo, never through a
/// link leaving the workspace).
fn read_inside(root: &Path, relative: &str) -> Option<Value> {
    match Node::of(root, &root.join(relative))? {
        Node::File(file) => parse(&fs::read(file).ok()?),
        _ => None,
    }
}

/// A settings file outside the workspace, read only when it is a regular file.
fn read_outside(path: &Path) -> Option<Value> {
    if !fs::metadata(path).ok()?.is_file() {
        return None;
    }
    parse(&fs::read(path).ok()?)
}

fn parse(bytes: &[u8]) -> Option<Value> {
    let text = std::str::from_utf8(bytes).ok()?;
    serde_json::from_str(&strip_comments(text)).ok()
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

/// Gemini's context file names: `context.fileName` (or the older `contextFileName`), a string or a list.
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

/// A command line split into words as a POSIX shell would (quotes, backslashes), with `;`, `&`, `|`, `(`, `)`, `<`
/// and `>` outside quotes splitting words too. Variables are left as written.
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
            c if c.is_whitespace() || ";&|()<>".contains(c) => {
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

/// A word of a command line (or a context file name) as a path: resolved against the workspace, after the workspace
/// variables. Inside the workspace, what exists there is hashed (not the workspace itself); outside it (absolute,
/// `~`, or `..` leaving it), an existing regular file is listed as outside, its content not checked.
fn resolve(root: &Path, word: &str) -> Option<Hashed> {
    let mut expanded = word.to_owned();
    let workspace = root.to_string_lossy();
    for variable in WORKSPACE_VARIABLES {
        expanded = expanded
            .replace(&format!("${{{variable}}}"), &workspace)
            .replace(&format!("${variable}"), &workspace);
    }
    if expanded.is_empty() {
        return None;
    }
    if expanded == "~" || expanded.starts_with("~/") {
        return Some(outside(expanded.clone(), expanded));
    }
    let path = normalize(&root.join(&expanded));
    match path.strip_prefix(root) {
        Ok(relative) if relative.as_os_str().is_empty() => None,
        Ok(relative) => hashed(root, &slashes(relative), &path),
        Err(_) => {
            if !fs::metadata(&path).ok()?.is_file() {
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
    }
}

/// `path` with `.` and `..` taken out by name, without reading the disk.
fn normalize(path: &Path) -> PathBuf {
    let mut plain = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                plain.pop();
            }
            other => plain.push(other),
        }
    }
    plain
}
