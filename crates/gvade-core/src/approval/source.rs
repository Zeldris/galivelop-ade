//! Where the rules come from: the repo's `.claude/settings.json`, the person's `.claude/settings.local.json` in the
//! workspace, and the ADE's own `gvade/rules/<workspace key>.json` in the config folder. The ADE reads the first two
//! and only ever writes the last.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use serde_json::{Map, Value};

use super::rule;

/// The file a rule was read from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// `.claude/settings.json` of the workspace, shared through the repo.
    Repo,
    /// `.claude/settings.local.json` of the workspace, the person's and git-ignored.
    Local,
    /// `gvade/rules/<workspace key>.json` in the config folder, written by the ADE ("Always").
    Personal,
}

/// What a rule does when it matches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Behavior {
    Allow,
    Ask,
    Deny,
}

impl Behavior {
    pub(super) const ALL: [Self; 3] = [Self::Allow, Self::Ask, Self::Deny];

    /// The key of the `permissions` object that holds these rules.
    pub fn key(self) -> &'static str {
        match self {
            Self::Allow => "allow",
            Self::Ask => "ask",
            Self::Deny => "deny",
        }
    }
}

/// The three files of a workspace, in the order they are read.
pub fn source_paths(root: &Path, config_dir: &Path) -> [(Source, PathBuf); 3] {
    [
        (Source::Repo, root.join(".claude").join("settings.json")),
        (
            Source::Local,
            root.join(".claude").join("settings.local.json"),
        ),
        (Source::Personal, personal_rules_path(config_dir, root)),
    ]
}

/// The user's config folder (`dirs::config_dir`, as for the state file); `None` when the system names none.
pub fn config_dir() -> Option<PathBuf> {
    dirs::config_dir()
}

/// `<config dir>/gvade/rules/<workspace key>.json`.
pub fn personal_rules_path(config_dir: &Path, root: &Path) -> PathBuf {
    config_dir
        .join("gvade")
        .join("rules")
        .join(format!("{}.json", workspace_key(root)))
}

/// The name of a workspace's personal rules file: the root's folder name, reduced to ASCII letters, digits, `-` and
/// `_` (at most 40), then `-` and the 64-bit FNV-1a hash of the canonical root in hex. The canonical path is used when
/// it can be had (else the path as given), lower-cased on Windows, so the same folder reached by another spelling
/// gets the same key. FNV-1a is written here because `std`'s hasher may change between Rust releases.
pub fn workspace_key(root: &Path) -> String {
    let canonical = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let mut text = canonical.to_string_lossy().into_owned();
    if cfg!(windows) {
        text = text.to_lowercase();
    }
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    let name: String = canonical
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(40)
        .collect();
    let name = if name.is_empty() { "workspace" } else { &name };
    format!("{name}-{hash:016x}")
}

/// The rule texts of one file, by behaviour, or why the file could not be read. A missing file has none.
pub(super) type Lists = Vec<(Behavior, Vec<Result<String, String>>)>;

pub(super) fn read_lists(path: &Path) -> Result<Lists, String> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.to_string()),
    };
    parse_lists(text.as_bytes())
}

/// The rule texts of a file's content, by behaviour, or why it cannot be used.
pub(super) fn parse_lists(bytes: &[u8]) -> Result<Lists, String> {
    let value: Value = serde_json::from_slice(bytes).map_err(|error| error.to_string())?;
    let Some(object) = value.as_object() else {
        return Err("not a JSON object".to_owned());
    };
    let Some(permissions) = object.get("permissions") else {
        return Ok(Vec::new());
    };
    let Some(permissions) = permissions.as_object() else {
        return Err("`permissions` is not an object".to_owned());
    };
    let mut lists = Vec::new();
    for behavior in Behavior::ALL {
        let Some(list) = permissions.get(behavior.key()) else {
            continue;
        };
        let Some(list) = list.as_array() else {
            return Err(format!("`permissions.{}` is not a list", behavior.key()));
        };
        let texts = list
            .iter()
            .map(|item| {
                item.as_str()
                    .map(str::to_owned)
                    .ok_or_else(|| item.to_string())
            })
            .collect();
        lists.push((behavior, texts));
    }
    Ok(lists)
}

/// Adds `rule` to `permissions.allow` of the workspace's personal rules file, creating it, through a temporary file
/// renamed over the old one; `Ok(false)` when it was already there. A rule the ADE does not understand, or a file it
/// cannot read, is refused and the file left as it was. Calls of one process run one at a time, so that two at once
/// keep both rules.
pub fn append_allow(config_dir: &Path, root: &Path, rule_text: &str) -> io::Result<bool> {
    let rule_text = rule_text.trim();
    rule::parse(rule_text).map_err(|reason| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("`{rule_text}`: {reason}"),
        )
    })?;
    // Held over the read, the change and the rename. It guards no data, so a poisoned lock is as good as new.
    static WRITING: Mutex<()> = Mutex::new(());
    let _writing = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
    let path = personal_rules_path(config_dir, root);
    let invalid = |reason: String| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{}: {reason}", path.display()),
        )
    };
    let mut document = match fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str::<Value>(&text).map_err(|e| invalid(e.to_string()))?,
        Err(error) if error.kind() == io::ErrorKind::NotFound => Value::Object(Map::new()),
        Err(error) => return Err(error),
    };
    let allow = document
        .as_object_mut()
        .ok_or_else(|| invalid("not a JSON object".to_owned()))?
        .entry("permissions")
        .or_insert_with(|| Value::Object(Map::new()))
        .as_object_mut()
        .ok_or_else(|| invalid("`permissions` is not an object".to_owned()))?
        .entry("allow")
        .or_insert_with(|| Value::Array(Vec::new()))
        .as_array_mut()
        .ok_or_else(|| invalid("`permissions.allow` is not a list".to_owned()))?;
    if allow.iter().any(|item| item.as_str() == Some(rule_text)) {
        return Ok(false);
    }
    allow.push(Value::String(rule_text.to_owned()));
    let folder = path.parent().unwrap_or(config_dir);
    fs::create_dir_all(folder)?;
    let temporary = path.with_extension("json.tmp");
    let mut text = serde_json::to_string_pretty(&document).map_err(io::Error::other)?;
    text.push('\n');
    fs::write(&temporary, text)?;
    fs::rename(&temporary, &path)?;
    Ok(true)
}
