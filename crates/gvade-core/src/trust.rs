//! The trust gate (Q-210): for the four agents of table Q3 of `docs/research/approvals.md` (offered or not, Q-216),
//! the repo files they load that exist in a workspace, each with its SHA-256, and the lists the person trusted, kept
//! in `gvade/trust.json` of the config folder and keyed by the workspace's canonical path. [`TrustStore::gate`] joins
//! the list and the check; [`TrustStore::record`] trusts the list the dialog showed, never a fresh one.
//!
//! Paths in a list are relative to the workspace and use `/` on every system, so a hash and a stored list read the
//! same on Linux and Windows.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::ffi::OsString;
use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::git::{GitCli, GitError, line, path_from};
use crate::workflow::is_workflow_repo;

mod sources;

/// The schema of the trust file.
pub const SCHEMA: &str = "gvade.trust/1";

/// The agents of table Q3, all listed whichever are offered (Q-216): installing or removing one does not re-ask.
/// The prefix of a session worktree's paths in a list (see [`TrustStore::gate_with_worktree`]): a path relative
/// to the workspace never starts with `/`, so no workspace file can take it.
pub const WORKTREE: &str = "//worktree/";

pub const AGENTS: [&str; 4] = ["claude", "gemini", "opencode", "codex"];

/// The group of a list that holds what git operations and the check run (Q-284): the hooks folder when
/// `core.hooksPath` points inside the workspace, and the workflow's settings and scripts. Shown in the dialog like an
/// agent's files, and part of the one list the agents share.
pub const GIT: &str = "git";

/// The workflow's files the check and the workflow operations run, listed when they exist (a workflow repo).
pub const WORKFLOW_PATHS: [&str; 2] = [".claude/gw.json", ".claude/gw/scripts"];

/// The repo paths each agent loads, from table Q3. A path is a file or a folder; a folder is hashed over its files.
/// Settings keys of those files (MCP servers, `extraKnownMarketplaces`, `headersHelper`, hooks) are covered by the
/// file that holds them. Besides these, [`list`] adds the scripts hook command lines run (Q-222), Gemini's
/// `context.fileName` files (Q-223) and the targets of links inside the workspace found in a listed folder.
pub fn agent_paths(agent: &str) -> &'static [&'static str] {
    match agent {
        "claude" => &[
            "CLAUDE.md",
            "CLAUDE.local.md",
            ".claude/CLAUDE.md",
            ".claude/settings.json",
            ".claude/settings.local.json",
            ".mcp.json",
            ".claude/skills",
            ".claude/agents",
            ".claude/rules",
        ],
        "gemini" => &[
            "GEMINI.md",
            ".env",
            ".gemini/settings.json",
            ".gemini/extensions",
            ".gemini/commands",
            ".gemini/policies",
        ],
        "opencode" => &[
            "opencode.json",
            "opencode.jsonc",
            ".opencode",
            "AGENTS.md",
            "CLAUDE.md",
            ".claude/skills",
            ".agents/skills",
        ],
        "codex" => &[".codex", "AGENTS.md"],
        _ => &[],
    }
}

/// The settings files outside the workspace the list reads too.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Settings {
    /// The home folder: the hooks of `~/.claude/settings.json` and `~/.gemini/settings.json` (their scripts that are
    /// workspace files are listed, Q-215) and the `context.fileName` of the latter.
    pub home: Option<PathBuf>,
    /// Other Gemini settings files (the system's) whose `context.fileName` names files the list holds too.
    pub gemini: Vec<PathBuf>,
}

/// A path that leaves the workspace (a symbolic link, a hook's script or a context file): listed, its content not
/// checked (Q-224).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outside {
    /// Where it is named: relative to the workspace with `/` separators, or the resolved path when it was never
    /// inside (a hook's script or a context file named outside).
    pub path: String,
    /// Where it leads, canonical when it could be resolved.
    pub target: String,
}

impl Outside {
    /// What the trust dialog says of it.
    pub fn message(&self) -> String {
        format!(
            "outside the workspace: {}, its content is not checked",
            self.target
        )
    }
}

/// A repo file (or folder) an agent loads, with its SHA-256 in lowercase hex (or a marker, see [`hash_path`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hashed {
    /// Relative to the workspace, with `/` separators; an outside hook script or context file keeps its own path.
    pub path: String,
    pub sha256: String,
    /// The links leaving the workspace in it (itself, or under a folder), each to be shown apart by the dialog.
    pub outside: Vec<Outside>,
    /// What the dialog says of an entry that stands for something the list could not check: a settings file that
    /// could not be read (`could not be read: <path>`) or a hook command line it could not follow
    /// (`command not understood: <line>`). Such an entry fails closed: it is listed, so it is shown and trusted
    /// explicitly.
    pub note: Option<String>,
}

/// The files one agent loads from the workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentFiles {
    pub agent: String,
    pub files: Vec<Hashed>,
}

/// For each agent of [`AGENTS`], the paths of [`agent_paths`] that exist in `workspace`, hashed, then the scripts its
/// hook command lines run and (Gemini) the files its `context.fileName` names, read from the workspace's settings and
/// from `settings`, then the workspace files that links inside its listed folders lead to. An agent with none is
/// listed with an empty list. Only a workspace without a canonical path is an error: a path that cannot be read is
/// listed with a marker instead of a hash (see [`hash_path`]).
pub fn list(workspace: &Path, settings: &Settings) -> io::Result<Vec<AgentFiles>> {
    let root = fs::canonicalize(workspace)?;
    Ok(AGENTS
        .iter()
        .map(|agent| {
            let mut files: Vec<Hashed> = Vec::new();
            let mut linked = Vec::new();
            let fixed = agent_paths(agent)
                .iter()
                .filter_map(|path| hashed_with(&root, path, &root.join(path), &mut linked))
                .collect::<Vec<_>>();
            let add = |files: &mut Vec<Hashed>, file: Hashed| {
                if !files.iter().any(|known| known.path == file.path) {
                    files.push(file);
                }
            };
            for file in fixed
                .into_iter()
                .chain(sources::extra(&root, agent, settings))
            {
                add(&mut files, file);
            }
            // Links inside a listed folder are not followed while hashing it: their targets are listed apart, each
            // once and in order, so a link to a big folder is not hashed through every folder that links it.
            let mut pending: BTreeSet<String> = linked.into_iter().collect();
            let mut seen = BTreeSet::new();
            while let Some(target) = pending.pop_first() {
                if !seen.insert(target.clone()) {
                    continue;
                }
                let mut more = Vec::new();
                if let Some(file) = hashed_with(&root, &target, &root.join(&target), &mut more) {
                    add(&mut files, file);
                }
                pending.extend(more);
            }
            AgentFiles {
                agent: (*agent).to_owned(),
                files,
            }
        })
        .collect())
}

/// What git operations and the check run from `root` that can be hashed: [`WORKFLOW_PATHS`] that exist, the
/// hooks folder when `core.hooksPath` points inside `root` (relative to it, as git runs hooks from the top level),
/// and the workspace files that links inside them lead to. Reading `core.hooksPath` runs no program the repo's
/// config names. A setting that cannot be read, or that names the workspace itself, is listed with a note: it fails
/// closed, shown and trusted explicitly.
pub fn git_files(git: &GitCli, root: &Path) -> io::Result<Vec<Hashed>> {
    let root = fs::canonicalize(root)?;
    let mut files = Vec::new();
    let mut paths: Vec<String> = WORKFLOW_PATHS
        .iter()
        .map(|path| (*path).to_owned())
        .collect();
    match hooks_folder(git, &root) {
        Hooks::Unset => {}
        Hooks::Inside(path) => paths.push(path),
        Hooks::Note(sha256, note) => files.push(Hashed {
            path: "core.hooksPath".to_owned(),
            sha256,
            outside: Vec::new(),
            note: Some(note),
        }),
    }
    match config_files(git, &root) {
        Ok(found) => paths.extend(found),
        Err(note) => files.push(Hashed {
            path: "include.path".to_owned(),
            sha256: "unreadable:git-config".to_owned(),
            outside: Vec::new(),
            note: Some(note),
        }),
    }
    let mut seen = BTreeSet::new();
    let mut pending: Vec<String> = paths;
    pending.reverse();
    while let Some(path) = pending.pop() {
        if !seen.insert(path.clone()) {
            continue;
        }
        let mut more = Vec::new();
        if let Some(file) = hashed_with(&root, &path, &root.join(&path), &mut more) {
            files.push(file);
        }
        pending.extend(more);
    }
    Ok(files)
}

/// The config files of `root` (canonical) that lie in its tree, relative with `/` separators: those git reads and
/// those any of them includes (`include.path`, `includeIf.<condition>.path`, whatever the condition), at any depth
/// and the ones that do not exist yet among them, so a switch cannot add one. Such a file can name programs git runs
/// (`core.fsmonitor`, `core.sshCommand`, `gpg.program`). `git config --list` reads them and runs nothing.
fn config_files(git: &GitCli, root: &Path) -> Result<Vec<String>, String> {
    let mut found = BTreeSet::new();
    let mut pending = Vec::new();
    let args = ["config", "--show-origin", "--list", "--includes", "-z"];
    match read_config(git, root, &args)? {
        Some(listed) => entries(root, &listed, &mut found, &mut pending),
        None => return Ok(Vec::new()),
    }
    // An include whose condition does not hold now is not read by git: its own includes are found by reading each
    // included file alone, which evaluates no condition. A file is read once, so a cycle ends.
    let mut read = BTreeSet::new();
    while let Some(file) = pending.pop() {
        let key = fs::canonicalize(&file).unwrap_or_else(|_| file.clone());
        if !file.is_file() || !read.insert(key) {
            continue;
        }
        let Some(file_arg) = file.to_str() else {
            return Err(format!("could not be read: {}", file.display()));
        };
        let args = [
            "config",
            "--file",
            file_arg,
            "--show-origin",
            "--list",
            "-z",
        ];
        if let Some(listed) = read_config(git, root, &args)? {
            entries(root, &listed, &mut found, &mut pending);
        }
    }
    Ok(found
        .iter()
        .filter_map(|path| in_tree(root, path))
        .filter(|path| {
            let first = path.split('/').next().unwrap_or_default();
            !path.is_empty() && !first.eq_ignore_ascii_case(".git")
        })
        .collect())
}

/// The output of a `git config` listing; `None` without git or outside a repository.
fn read_config(git: &GitCli, root: &Path, args: &[&str]) -> Result<Option<Vec<u8>>, String> {
    let output = match git.run(root, args) {
        Ok(output) => output,
        Err(GitError::Missing { .. }) => return Ok(None),
        Err(error) => return Err(format!("could not be read: git config ({error})")),
    };
    if output.status.success() {
        return Ok(Some(output.stdout));
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    if stderr.contains("not a git repository") {
        return Ok(None);
    }
    Err(format!("could not be read: git config ({})", stderr.trim()))
}

/// Adds to `found` the origin files of a `--show-origin -z` listing and the files they include, each included one
/// also to `pending`.
fn entries(root: &Path, listed: &[u8], found: &mut BTreeSet<PathBuf>, pending: &mut Vec<PathBuf>) {
    // Each entry is its origin and then `key`, a newline and the value, both ended by a NUL.
    let mut fields = listed.split(|byte| *byte == 0);
    while let (Some(origin), Some(entry)) = (fields.next(), fields.next()) {
        let Some(origin) = origin.strip_prefix(b"file:") else {
            continue;
        };
        let origin = root.join(path_from(origin));
        let mut parts = entry.splitn(2, |byte| *byte == b'\n');
        let key = String::from_utf8_lossy(parts.next().unwrap_or_default()).into_owned();
        let included =
            key == "include.path" || (key.starts_with("includeif.") && key.ends_with(".path"));
        if included && let Some(value) = parts.next().filter(|value| !value.is_empty()) {
            let value = path_from(value);
            let home = value
                .strip_prefix("~")
                .ok()
                .and_then(|rest| Some(PathBuf::from(std::env::var_os("HOME")?).join(rest)));
            let target = match home {
                Some(home) => home,
                // Relative to the file that includes it.
                None => origin.parent().unwrap_or(root).join(value),
            };
            found.insert(target.clone());
            pending.push(target);
        }
        found.insert(origin);
    }
}

/// `path` relative to `root` (canonical) as git reaches it, with `/` separators, when it lies inside.
fn in_tree(root: &Path, path: &Path) -> Option<String> {
    let relative = match resolved(path).strip_prefix(root) {
        Ok(relative) => Some(relative.to_owned()),
        Err(_) => fs::canonicalize(path)
            .ok()
            .and_then(|target| target.strip_prefix(root).ok().map(Path::to_owned)),
    };
    relative.map(|relative| slashes(&relative))
}

/// Where `core.hooksPath` leads, for the list.
enum Hooks {
    /// Not set, outside the workspace, or not a repository.
    Unset,
    /// The folder, relative to the workspace with `/` separators.
    Inside(String),
    /// Listed as a marker with what the dialog says of it.
    Note(String, String),
}

fn hooks_folder(git: &GitCli, root: &Path) -> Hooks {
    let output = match git.run(root, &["config", "--path", "--get", "core.hooksPath"]) {
        Ok(output) => output,
        Err(GitError::Missing { .. }) => return Hooks::Unset,
        Err(error) => {
            return Hooks::Note(
                "unreadable:git-config".to_owned(),
                format!("could not be read: core.hooksPath ({error})"),
            );
        }
    };
    match output.status.code() {
        Some(0) => {}
        // 1: the key is not set.
        Some(1) => return Hooks::Unset,
        _ if String::from_utf8_lossy(&output.stderr).contains("not a git repository") => {
            return Hooks::Unset;
        }
        _ => {
            return Hooks::Note(
                "unreadable:git-config".to_owned(),
                format!(
                    "could not be read: core.hooksPath ({})",
                    String::from_utf8_lossy(&output.stderr).trim()
                ),
            );
        }
    }
    let value = path_from(line(&output.stdout));
    if value.as_os_str().is_empty() {
        return Hooks::Unset;
    }
    let joined = root.join(&value);
    let relative = match resolved(&joined).strip_prefix(root) {
        Ok(relative) => Some(relative.to_owned()),
        // Through a link from outside, or a form the canonical root does not share (Windows' `\\?\`).
        Err(_) => fs::canonicalize(&joined)
            .ok()
            .and_then(|target| target.strip_prefix(root).ok().map(Path::to_owned)),
    };
    match relative {
        None => Hooks::Unset,
        Some(relative) if relative.as_os_str().is_empty() => Hooks::Note(
            format!("hooks-folder:{}", slashes(&value)),
            "the hooks folder is the workspace itself: its hooks are not checked".to_owned(),
        ),
        Some(relative) => Hooks::Inside(slashes(&relative)),
    }
}

/// The tree paths of `root` that git or the workflow run during an operation (Q-289): the config files in the tree
/// that git reads or includes, the hooks folder when `core.hooksPath` points inside `root`, both where git reaches it and as it is named (a link on the way that a
/// commit replaces moves it), the workflow's paths and the workspace files links in them lead to. Empty when the hooks
/// are outside the tree and `root` is no workflow repo. An empty path stands for the whole tree (the hooks folder is
/// the workspace itself); a `core.hooksPath` that cannot be read refuses. Relative, with `/` separators.
pub(crate) fn git_watched(git: &GitCli, root: &Path) -> Result<Vec<String>, GitError> {
    let unreadable = |reason: String| GitError::Untrusted {
        path: root.to_owned(),
        reason,
    };
    let canonical = fs::canonicalize(root)
        .map_err(|error| unreadable(format!("could not read the workspace ({error})")))?;
    let mut watched = BTreeSet::new();
    match hooks_folder(git, &canonical) {
        Hooks::Unset => {}
        Hooks::Inside(path) => {
            watched.insert(path);
        }
        Hooks::Note(marker, _) if marker.starts_with("hooks-folder:") => {
            watched.insert(String::new());
        }
        Hooks::Note(_, note) => return Err(unreadable(note)),
    }
    let output = git.run(&canonical, &["config", "--path", "--get", "core.hooksPath"])?;
    if output.status.success() {
        let value = path_from(line(&output.stdout));
        if !value.as_os_str().is_empty() {
            let named = lexical(&canonical.join(&value));
            let given = lexical(&root.join(&value));
            let given_root = lexical(root);
            let inside = named
                .strip_prefix(&canonical)
                .or_else(|_| given.strip_prefix(&given_root));
            if let Ok(inside) = inside {
                watched.insert(slashes(inside));
            }
        }
    }
    watched.extend(config_files(git, &canonical).map_err(unreadable)?);
    // No tree path is in the git folder (git refuses `.git` in a tree, in any case), so hooks kept there are no
    // reason to watch anything.
    watched.retain(|path| {
        let first = path.split('/').next().unwrap_or_default();
        path.is_empty() || !first.eq_ignore_ascii_case(".git")
    });
    if !watched.is_empty() || is_workflow_repo(&canonical) {
        watched.extend(WORKFLOW_PATHS.iter().map(|path| (*path).to_owned()));
        let listed = git_files(git, &canonical)
            .map_err(|error| unreadable(format!("could not read what git runs ({error})")))?;
        watched.extend(
            listed
                .into_iter()
                .filter(|file| file.note.is_none())
                .map(|file| file.path),
        );
        // A path that is a link, or has one on its way, is also watched where it leads inside the tree.
        let led: Vec<String> = watched
            .iter()
            .filter(|path| !path.is_empty())
            .filter_map(|path| fs::canonicalize(canonical.join(path)).ok())
            .filter_map(|target| target.strip_prefix(&canonical).ok().map(slashes))
            .collect();
        watched.extend(led);
    }
    Ok(watched.into_iter().collect())
}

/// Where `path` leads as git reaches it: the deepest folder on the way that exists, made canonical (a link on the
/// way is followed, so `link/../x` is `x` beside the link's target, not beside the link), then the rest by name.
/// A last part that exists is not followed itself: a hooks folder that is a link stays named where it is, so a
/// link leaving the workspace is listed with its outside marker rather than dropped.
fn resolved(path: &Path) -> PathBuf {
    use std::path::Component;
    let parts: Vec<Component> = path.components().collect();
    let last_named = matches!(parts.last(), Some(Component::Normal(_)));
    let ancestors = if last_named {
        parts.len() - 1
    } else {
        parts.len()
    };
    for depth in (0..=ancestors).rev() {
        let head: PathBuf = parts[..depth].iter().collect();
        let Ok(mut out) = fs::canonicalize(&head) else {
            continue;
        };
        // Nothing past `head` exists, so no link is left to follow: the rest is resolved by name.
        out.extend(&parts[depth..]);
        return lexical(&out);
    }
    lexical(path)
}

/// `path` with its `.` and `..` resolved by name, without following links.
fn lexical(path: &Path) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

/// The files of a list once each, path to hash: two agents loading the same file share it.
pub fn flatten(list: &[AgentFiles]) -> BTreeMap<String, String> {
    list.iter()
        .flat_map(|agent| agent.files.iter())
        .map(|file| (file.path.clone(), file.sha256.clone()))
        .collect()
}

/// The hash of `path` inside `workspace`; `None` when nothing is there (also when a folder on the way is a file).
///
/// - A regular file is hashed over its content.
/// - A folder is hashed over its files: for each, sorted by its `/`-separated relative path, the path and the file's
///   own hash, so a rename changes it too.
/// - A symbolic link given as `path` whose target stays inside the workspace is followed: its content is what an
///   agent loads. A link met while hashing a folder is not followed: it is hashed as `link:<target>`, the target's
///   path relative to the workspace, and [`list`] lists that target apart.
/// - What is not hashed gets a marker in place of the hash, never an error for the whole list and never a read that
///   could block: `outside:<canonical target>` (a link leaving the workspace), `broken-link:<target>`,
///   `special:<fifo|socket|block-device|char-device|other>` and `unreadable:<error kind>`.
pub fn hash_path(workspace: &Path, path: &Path) -> io::Result<Option<String>> {
    let root = fs::canonicalize(workspace)?;
    Ok(hashed_with(&root, "", path, &mut Vec::new()).map(|file| file.sha256))
}

/// `path` hashed under the name `shown`; `None` when nothing is there.
fn hashed(root: &Path, shown: &str, path: &Path) -> Option<Hashed> {
    hashed_with(root, shown, path, &mut Vec::new())
}

/// [`hashed`], adding to `linked` the workspace paths that links inside a folder lead to.
fn hashed_with(root: &Path, shown: &str, path: &Path, linked: &mut Vec<String>) -> Option<Hashed> {
    let mut outside = Vec::new();
    let sha256 = hash_node(root, shown, path, &mut outside, linked)?;
    Some(Hashed {
        path: shown.to_owned(),
        sha256,
        outside,
        note: None,
    })
}

fn hash_node(
    root: &Path,
    shown: &str,
    path: &Path,
    outside: &mut Vec<Outside>,
    linked: &mut Vec<String>,
) -> Option<String> {
    match Node::of(root, path)? {
        Node::Marker(marker) => Some(marker),
        Node::Outside(target) => {
            let marker = format!("outside:{target}");
            outside.push(Outside {
                path: shown.to_owned(),
                target,
            });
            Some(marker)
        }
        Node::File(file) => Some(hash_file(&file)),
        Node::Folder(folder) => {
            let base = if shown.is_empty() {
                String::new()
            } else {
                format!("{shown}/")
            };
            let mut walker = Walker {
                root,
                base: &base,
                entries: Vec::new(),
                outside,
                linked,
            };
            walker.walk(&folder, "");
            let mut entries = walker.entries;
            entries.sort();
            let mut hasher = Sha256::new();
            for (relative, sha256) in entries {
                hasher.update(relative.as_bytes());
                hasher.update(b"\0");
                hasher.update(sha256.as_bytes());
                hasher.update(b"\n");
            }
            Some(hex(&hasher.finalize()))
        }
    }
}

/// What a path is, once a symbolic link inside the workspace is followed.
enum Node {
    File(PathBuf),
    /// Its canonical path.
    Folder(PathBuf),
    /// A link leaving the workspace, with its canonical target.
    Outside(String),
    Marker(String),
}

impl Node {
    fn of(root: &Path, path: &Path) -> Option<Self> {
        let metadata = match fs::symlink_metadata(path) {
            Ok(metadata) => metadata,
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
                ) =>
            {
                return None;
            }
            Err(error) => return Some(Self::Marker(format!("unreadable:{:?}", error.kind()))),
        };
        let (path, metadata) = if metadata.is_symlink() {
            let target = match Leads::of(root, path) {
                Leads::Inside(target) => target,
                Leads::Outside(target) => return Some(Self::Outside(target)),
                Leads::Broken(marker) => return Some(Self::Marker(marker)),
            };
            match fs::metadata(&target) {
                Ok(metadata) => (target, metadata),
                Err(error) => {
                    return Some(Self::Marker(format!("unreadable:{:?}", error.kind())));
                }
            }
        } else {
            (path.to_owned(), metadata)
        };
        let kind = metadata.file_type();
        if kind.is_file() {
            Some(Self::File(path))
        } else if kind.is_dir() {
            match fs::canonicalize(&path) {
                Ok(folder) => Some(Self::Folder(folder)),
                Err(error) => Some(Self::Marker(format!("unreadable:{:?}", error.kind()))),
            }
        } else {
            Some(Self::Marker(format!("special:{}", special(&kind))))
        }
    }
}

/// Where a symbolic link leads.
enum Leads {
    /// Its canonical target, inside the workspace.
    Inside(PathBuf),
    /// Its canonical target, outside the workspace.
    Outside(String),
    /// The `broken-link:<target>` marker.
    Broken(String),
}

impl Leads {
    fn of(root: &Path, path: &Path) -> Self {
        match fs::canonicalize(path) {
            Ok(target) if target.starts_with(root) => Self::Inside(target),
            Ok(target) => Self::Outside(slashes(&target)),
            Err(_) => {
                let shown = fs::read_link(path)
                    .map(|target| slashes(&target))
                    .unwrap_or_default();
                Self::Broken(format!("broken-link:{shown}"))
            }
        }
    }
}

#[cfg(unix)]
fn special(kind: &fs::FileType) -> &'static str {
    use std::os::unix::fs::FileTypeExt;
    if kind.is_fifo() {
        "fifo"
    } else if kind.is_socket() {
        "socket"
    } else if kind.is_block_device() {
        "block-device"
    } else if kind.is_char_device() {
        "char-device"
    } else {
        "other"
    }
}

#[cfg(not(unix))]
fn special(_kind: &fs::FileType) -> &'static str {
    "other"
}

/// A path as the trust dialog and the store show it, by one rule on every system: every `\` becomes `/`, and on
/// Windows the `\\?\` prefix of a canonical path is dropped first (`\\?\C:\x` is shown `C:/x`, `\\?\UNC\host\s`
/// is shown `//host/s`).
pub fn slashes(path: &Path) -> String {
    let text = path.to_string_lossy();
    let text = if !cfg!(windows) {
        text.into_owned()
    } else if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = text.strip_prefix(r"\\?\") {
        rest.to_owned()
    } else {
        text.into_owned()
    };
    text.replace('\\', "/")
}

/// Collects every file under a folder with its hash, without following links.
struct Walker<'a> {
    root: &'a Path,
    /// The folder's own path in the workspace with a trailing `/` (empty for the workspace itself).
    base: &'a str,
    entries: Vec<(String, String)>,
    outside: &'a mut Vec<Outside>,
    linked: &'a mut Vec<String>,
}

impl Walker<'_> {
    fn walk(&mut self, folder: &Path, prefix: &str) {
        let read = match fs::read_dir(folder) {
            Ok(read) => read,
            Err(error) => {
                let marker = format!("unreadable:{:?}", error.kind());
                self.entries.push((prefix.to_owned(), marker));
                return;
            }
        };
        for entry in read {
            let entry = match entry {
                Ok(entry) => entry,
                Err(error) => {
                    let marker = format!("unreadable:{:?}", error.kind());
                    self.entries.push((prefix.to_owned(), marker));
                    continue;
                }
            };
            let relative = format!("{prefix}{}", entry.file_name().to_string_lossy());
            let path = entry.path();
            if entry.file_type().is_ok_and(|kind| kind.is_symlink()) {
                let marker = match Leads::of(self.root, &path) {
                    Leads::Inside(target) => {
                        let target = target
                            .strip_prefix(self.root)
                            .map(slashes)
                            .unwrap_or_default();
                        if !target.is_empty() {
                            self.linked.push(target.clone());
                        }
                        format!("link:{target}")
                    }
                    Leads::Outside(target) => {
                        let marker = format!("outside:{target}");
                        self.outside.push(Outside {
                            path: format!("{}{relative}", self.base),
                            target,
                        });
                        marker
                    }
                    Leads::Broken(marker) => marker,
                };
                self.entries.push((relative, marker));
                continue;
            }
            match Node::of(self.root, &path) {
                None => {}
                Some(Node::Marker(marker)) => self.entries.push((relative, marker)),
                Some(Node::Outside(target)) => {
                    let marker = format!("outside:{target}");
                    self.entries.push((relative, marker));
                }
                Some(Node::File(file)) => self.entries.push((relative, hash_file(&file))),
                Some(Node::Folder(inner)) => self.walk(&inner, &format!("{relative}/")),
            }
        }
    }
}

/// The hash of a regular file, read from the opened handle: one that is no longer a regular file once opened (swapped
/// for something else) is marked, not read.
fn hash_file(file: &Path) -> String {
    let hashed = fs::File::open(file).and_then(|mut opened| {
        if !opened.metadata()?.is_file() {
            return Ok(format!(
                "special:{}",
                special(&opened.metadata()?.file_type())
            ));
        }
        let mut hasher = Sha256::new();
        io::copy(&mut opened, &mut hasher)?;
        Ok(hex(&hasher.finalize()))
    });
    hashed.unwrap_or_else(|error| format!("unreadable:{:?}", error.kind()))
}

/// The hash of `bytes`, as [`hash_path`] gives it for a regular file with that content.
pub fn hash_bytes(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

/// A workspace path read once: what [`hash_path`] would give, and for a regular file the very bytes hashed, so a
/// reader parses what was checked and not a later version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileRead {
    /// Nothing is there.
    Missing,
    /// A regular file, or a link to one inside the workspace: its hash and the bytes hashed.
    File { sha256: String, bytes: Vec<u8> },
    /// Anything else, with its hash or marker (`outside:…`, `unreadable:…`, `special:…`, a folder's hash…).
    Other(String),
}

impl FileRead {
    /// The hash or marker, `None` when nothing is there: what a trusted list holds for the path.
    pub fn sha256(&self) -> Option<&str> {
        match self {
            Self::Missing => None,
            Self::File { sha256, .. } | Self::Other(sha256) => Some(sha256),
        }
    }
}

/// Reads `path` inside `workspace` once (see [`FileRead`]); the hash is the one [`hash_path`] gives.
pub fn read_file(workspace: &Path, path: &Path) -> io::Result<FileRead> {
    let root = fs::canonicalize(workspace)?;
    Ok(match Node::of(&root, path) {
        None => FileRead::Missing,
        Some(Node::File(file)) => read_regular(&file),
        Some(_) => match hashed(&root, "", path) {
            Some(file) => FileRead::Other(file.sha256),
            None => FileRead::Missing,
        },
    })
}

/// [`hash_file`], keeping the bytes read.
fn read_regular(file: &Path) -> FileRead {
    let read = fs::File::open(file).and_then(|mut opened| {
        let metadata = opened.metadata()?;
        if !metadata.is_file() {
            return Ok(FileRead::Other(format!(
                "special:{}",
                special(&metadata.file_type())
            )));
        }
        let mut bytes = Vec::new();
        opened.read_to_end(&mut bytes)?;
        Ok(FileRead::File {
            sha256: hash_bytes(&bytes),
            bytes,
        })
    });
    read.unwrap_or_else(|error| FileRead::Other(format!("unreadable:{:?}", error.kind())))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// How a file differs from the trusted list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    New,
    Changed,
    Gone,
}

/// Whether a workspace's current list is the one the person trusted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    /// The list is the trusted one.
    Trusted,
    /// Nothing was trusted for this workspace (or the trust file could not be used).
    NotTrusted,
    /// The list differs from the trusted one; each differing path, sorted, with how.
    Changed(Vec<(String, Change)>),
}

/// The status of `current` against the `trusted` list, both path to hash.
pub fn compare(
    trusted: Option<&BTreeMap<String, String>>,
    current: &BTreeMap<String, String>,
) -> Status {
    let Some(trusted) = trusted else {
        return Status::NotTrusted;
    };
    let mut changes: Vec<(String, Change)> = current
        .iter()
        .filter_map(|(path, hash)| match trusted.get(path) {
            None => Some((path.clone(), Change::New)),
            Some(old) if old != hash => Some((path.clone(), Change::Changed)),
            Some(_) => None,
        })
        .chain(
            trusted
                .keys()
                .filter(|path| !current.contains_key(*path))
                .map(|path| (path.clone(), Change::Gone)),
        )
        .collect();
    if changes.is_empty() {
        return Status::Trusted;
    }
    changes.sort_by(|a, b| a.0.cmp(&b.0));
    Status::Changed(changes)
}

/// A trust file that could not be used, or a workspace whose path could not be made canonical.
#[derive(Debug)]
pub enum TrustError {
    /// The file could not be read or decoded.
    Unusable { path: PathBuf, reason: String },
    /// The workspace's canonical path could not be found.
    Workspace { path: PathBuf, source: io::Error },
    /// The file could not be written.
    Write { path: PathBuf, source: io::Error },
}

impl fmt::Display for TrustError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unusable { path, reason } => {
                write!(f, "`{}` could not be used: {reason}", path.display())
            }
            Self::Workspace { path, source } => {
                write!(f, "`{}` has no canonical path: {source}", path.display())
            }
            Self::Write { path, source } => {
                write!(f, "`{}` could not be written: {source}", path.display())
            }
        }
    }
}

impl Error for TrustError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Unusable { .. } => None,
            Self::Workspace { source, .. } | Self::Write { source, .. } => Some(source),
        }
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Stored {
    schema: String,
    /// Canonical workspace path to its trusted list, path to hash.
    workspaces: BTreeMap<String, BTreeMap<String, String>>,
}

/// The result of a check: the status, and the error that made a trust file count as empty, if any.
#[derive(Debug)]
pub struct Checked {
    pub status: Status,
    pub error: Option<TrustError>,
}

/// What the trust dialog shows: the list as it was when the gate asked, and how it differs from the trusted one.
/// Only [`TrustStore::gate`] makes one, and [`TrustStore::record`] trusts exactly this list, so a file changed after
/// the dialog opened is not trusted unseen.
#[derive(Debug)]
pub struct Shown {
    workspace: PathBuf,
    list: Vec<AgentFiles>,
    status: Status,
    error: Option<TrustError>,
    scope: Scope,
}

/// Which entries of a workspace's trusted list a gate compares, and so which ones trusting what it shows replaces:
/// the others are kept as they were.
#[derive(Debug, Clone)]
enum Scope {
    /// Every entry: the agents' gates.
    All,
    /// The workspace's own entries: a git operation in the workspace does not run what a session worktree holds.
    Workspace,
    /// The workspace's entries and the [`GIT`] group of the session worktree (its current paths, given with
    /// [`WORKTREE`]): what the agent edits in its worktree for itself does not hold back git there.
    GitWorktree(BTreeSet<String>),
}

impl Scope {
    fn covers(&self, path: &str) -> bool {
        match (self, path.strip_prefix(WORKTREE)) {
            (_, None) | (Self::All, _) => true,
            (Self::Workspace, Some(_)) => false,
            // A workflow path or the hooks note that is gone is still compared, as gone.
            (Self::GitWorktree(git), Some(relative)) => {
                git.contains(path)
                    || relative == "core.hooksPath"
                    || WORKFLOW_PATHS.contains(&relative)
            }
        }
    }

    /// The entries of `trusted` this scope compares.
    fn of(&self, trusted: BTreeMap<String, String>) -> BTreeMap<String, String> {
        trusted
            .into_iter()
            .filter(|(path, _)| self.covers(path))
            .collect()
    }
}

impl Shown {
    /// The workspace's canonical path.
    pub fn workspace(&self) -> &Path {
        &self.workspace
    }

    /// The list, per agent.
    pub fn list(&self) -> &[AgentFiles] {
        &self.list
    }

    /// [`Status::NotTrusted`], or [`Status::Changed`] with each file marked new, changed or gone.
    pub fn status(&self) -> &Status {
        &self.status
    }

    /// The error that made the trust file count as empty, if any.
    pub fn error(&self) -> Option<&TrustError> {
        self.error.as_ref()
    }

    /// Why the gate did not let a git operation through, as the refusal says it: nothing trusted, or the files that
    /// differ from the trusted list and how, then the trust file's error, if any.
    pub fn reason(&self) -> String {
        let mut reason = match &self.status {
            Status::Trusted => "the workspace is trusted".to_owned(),
            Status::NotTrusted => "the workspace is not trusted".to_owned(),
            Status::Changed(changes) => {
                let listed: Vec<String> = changes
                    .iter()
                    .map(|(path, change)| {
                        let how = match change {
                            Change::New => "new",
                            Change::Changed => "changed",
                            Change::Gone => "gone",
                        };
                        format!("{path} ({how})")
                    })
                    .collect();
                format!("trusted files changed: {}", listed.join(", "))
            }
        };
        if let Some(error) = &self.error {
            reason.push_str(&format!("; {error}"));
        }
        reason
    }

    /// The refusal of a git operation the gate did not let through, with [`Self::reason`].
    pub fn refusal(&self) -> GitError {
        GitError::Untrusted {
            path: self.workspace.clone(),
            reason: self.reason(),
        }
    }

    /// How `path` differs from the trusted list; `None` when it does not, or when nothing was trusted.
    pub fn change(&self, path: &str) -> Option<Change> {
        match &self.status {
            Status::Changed(changes) => changes
                .iter()
                .find(|(changed, _)| changed == path)
                .map(|(_, change)| *change),
            _ => None,
        }
    }
}

/// What starting a session in a workspace needs.
#[derive(Debug)]
pub enum Gate {
    /// The list is the trusted one: start.
    Trusted,
    /// Show the list and start only once the person trusts it.
    Ask(Shown),
}

/// Proof that the gate found a workspace's list trusted (Q-263): every git operation that can run repo code (hooks,
/// the check's commands, the workflow's scripts) takes one, and only [`TrustStore::git_gate`] and
/// [`TrustStore::git_gate_with_worktree`] make one. It is spent by the operation it lets through, so each operation
/// asks the gate again and a file changed since then asks the person again. It lets through only the checkouts the
/// gate listed: the workspace and, from [`TrustStore::git_gate_with_worktree`], the session's worktree.
#[derive(Debug)]
pub struct TrustProof {
    workspace: PathBuf,
    worktree: Option<PathBuf>,
}

impl TrustProof {
    /// The workspace's canonical path.
    pub fn workspace(&self) -> &Path {
        &self.workspace
    }

    /// Lets an operation on `root` through when `root` is a checkout the gate listed, before any process starts;
    /// otherwise the refusal says so.
    pub fn allows(&self, root: &Path) -> Result<(), GitError> {
        let canonical = fs::canonicalize(root).ok();
        let listed = canonical
            .as_deref()
            .is_some_and(|root| root == self.workspace || self.worktree.as_deref() == Some(root));
        if listed {
            Ok(())
        } else {
            Err(GitError::Untrusted {
                path: root.to_owned(),
                reason: format!(
                    "the trust given is for `{}`, not for this checkout",
                    self.workspace.display()
                ),
            })
        }
    }
}

/// What a git operation in a workspace needs.
#[derive(Debug)]
pub enum GitGate {
    /// The list is the trusted one: the proof the operation takes.
    Trusted(TrustProof),
    /// Show the list; the operation waits for the person to trust it ([`Shown::refusal`] says why).
    Ask(Shown),
}

impl GitGate {
    /// The proof, or the refusal with the gate's reason.
    pub fn proof(self) -> Result<TrustProof, GitError> {
        match self {
            Self::Trusted(proof) => Ok(proof),
            Self::Ask(shown) => Err(shown.refusal()),
        }
    }
}

/// The trust file at a given path.
#[derive(Debug, Clone)]
pub struct TrustStore {
    path: PathBuf,
    settings: Settings,
    git: GitCli,
}

impl TrustStore {
    /// The trust file at `path`.
    pub fn at(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            settings: Settings::default(),
            git: GitCli::default(),
        }
    }

    /// `gvade/trust.json` in `config_dir`.
    pub fn in_config_dir(config_dir: &Path) -> Self {
        Self::at(config_dir.join("gvade").join("trust.json"))
    }

    /// Gemini settings files outside the workspace (the system's) whose `context.fileName` names files the gate lists
    /// too.
    pub fn with_gemini_settings(mut self, paths: Vec<PathBuf>) -> Self {
        self.settings.gemini = paths;
        self
    }

    /// The home folder whose user settings the gate reads too (see [`Settings::home`]).
    pub fn with_home(mut self, home: PathBuf) -> Self {
        self.settings.home = Some(home);
        self
    }

    /// The `git` binary that reads `core.hooksPath` for the list (see [`git_files`]).
    pub fn with_git(mut self, git: GitCli) -> Self {
        self.git = git;
        self
    }

    /// Where the file is.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The trusted list of every workspace; empty with no file.
    fn load(&self) -> Result<Stored, TrustError> {
        let unusable = |reason: String| TrustError::Unusable {
            path: self.path.clone(),
            reason,
        };
        let bytes = match fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(Stored {
                    schema: SCHEMA.to_owned(),
                    ..Stored::default()
                });
            }
            Err(error) => return Err(unusable(error.to_string())),
        };
        let stored: Stored =
            serde_json::from_slice(&bytes).map_err(|error| unusable(error.to_string()))?;
        if stored.schema != SCHEMA {
            return Err(unusable(format!("schema `{}`", stored.schema)));
        }
        Ok(stored)
    }

    /// The list trusted for `workspace`, if any.
    pub fn trusted(
        &self,
        workspace: &Path,
    ) -> Result<Option<BTreeMap<String, String>>, TrustError> {
        let key = key(workspace)?;
        Ok(self.load()?.workspaces.remove(&key))
    }

    /// The status of `current` in `workspace`. A trust file that cannot be used counts as no trust and its error is
    /// returned beside the status.
    pub fn check(&self, workspace: &Path, current: &[AgentFiles]) -> Checked {
        self.check_in(workspace, current, &Scope::All)
    }

    fn check_in(&self, workspace: &Path, current: &[AgentFiles], scope: &Scope) -> Checked {
        match self.trusted(workspace) {
            Ok(trusted) => Checked {
                status: compare(
                    trusted.map(|trusted| scope.of(trusted)).as_ref(),
                    &flatten(current),
                ),
                error: None,
            },
            Err(error) => Checked {
                status: Status::NotTrusted,
                error: Some(error),
            },
        }
    }

    /// Lists `workspace` and checks the list: [`Gate::Trusted`], or what the dialog must show. Only a workspace
    /// without a canonical path is an error.
    pub fn gate(&self, workspace: &Path) -> Result<Gate, TrustError> {
        self.gate_in(workspace, None)
    }

    /// [`Self::gate`] over the workspace's files and those of the session `worktree` the agent will run in (checked
    /// out from `HEAD`, so it may hold files the workspace's working tree changed or deleted). The worktree's paths
    /// carry [`WORKTREE`] in front, so a workspace file and its worktree twin never collide, and they do not name
    /// the worktree's folder, so a later session from the same `HEAD` matches the trusted list. Trust stays keyed
    /// by the workspace.
    pub fn gate_with_worktree(
        &self,
        workspace: &Path,
        worktree: &Path,
    ) -> Result<Gate, TrustError> {
        self.gate_in(workspace, Some(worktree))
    }

    /// [`Self::gate`] for a git operation in `workspace`: the proof the operation takes, or what the dialog shows.
    pub fn git_gate(&self, workspace: &Path) -> Result<GitGate, TrustError> {
        self.git_gate_in(workspace, None)
    }

    /// [`Self::gate_with_worktree`] for a git operation in a session's `worktree` (accept, reject, commit…): its
    /// proof lets through the workspace and that worktree.
    pub fn git_gate_with_worktree(
        &self,
        workspace: &Path,
        worktree: &Path,
    ) -> Result<GitGate, TrustError> {
        self.git_gate_in(workspace, Some(worktree))
    }

    fn git_gate_in(
        &self,
        workspace: &Path,
        worktree: Option<&Path>,
    ) -> Result<GitGate, TrustError> {
        let (gate, root, tree) = self.listed(workspace, worktree, true)?;
        Ok(match gate {
            Gate::Trusted => GitGate::Trusted(TrustProof {
                workspace: root,
                worktree: tree,
            }),
            Gate::Ask(shown) => GitGate::Ask(shown),
        })
    }

    fn gate_in(&self, workspace: &Path, worktree: Option<&Path>) -> Result<Gate, TrustError> {
        self.listed(workspace, worktree, false)
            .map(|(gate, ..)| gate)
    }

    /// The gate, with the canonical paths of the workspace and of the worktree. For a `git` operation the worktree
    /// adds only its [`GIT`] group, and with no worktree the worktree's trusted entries are not compared.
    fn listed(
        &self,
        workspace: &Path,
        worktree: Option<&Path>,
        git: bool,
    ) -> Result<(Gate, PathBuf, Option<PathBuf>), TrustError> {
        let as_workspace = |path: &Path| {
            let path = path.to_owned();
            move |source| TrustError::Workspace { path, source }
        };
        let root = fs::canonicalize(workspace).map_err(as_workspace(workspace))?;
        let mut current = self.current_list(&root).map_err(as_workspace(workspace))?;
        let mut tree = None;
        let mut scope = if git { Scope::Workspace } else { Scope::All };
        if let Some(worktree) = worktree {
            let canonical = fs::canonicalize(worktree).map_err(as_workspace(worktree))?;
            let mut listed = self
                .current_list(&canonical)
                .map_err(as_workspace(worktree))?;
            if git {
                listed.retain(|group| group.agent == GIT);
            }
            tree = Some(canonical);
            current.extend(listed.into_iter().map(|mut group| {
                for file in &mut group.files {
                    file.path = format!("{WORKTREE}{}", file.path);
                }
                group
            }));
            if git {
                let paths = current.iter().flat_map(|group| &group.files);
                scope = Scope::GitWorktree(
                    paths
                        .filter(|file| file.path.starts_with(WORKTREE))
                        .map(|file| file.path.clone())
                        .collect(),
                );
            }
        }
        let checked = self.check_in(&root, &current, &scope);
        let gate = match checked.status {
            Status::Trusted => Gate::Trusted,
            status => Gate::Ask(Shown {
                workspace: root.clone(),
                list: current,
                status,
                error: checked.error,
                scope,
            }),
        };
        Ok((gate, root, tree))
    }

    /// The agents' list of `root` and, when it holds any, the [`GIT`] group of [`git_files`]: one list for both.
    fn current_list(&self, root: &Path) -> io::Result<Vec<AgentFiles>> {
        let mut current = list(root, &self.settings)?;
        let files = git_files(&self.git, root)?;
        if !files.is_empty() {
            current.push(AgentFiles {
                agent: GIT.to_owned(),
                files,
            });
        }
        Ok(current)
    }

    /// Records the list the dialog showed as the trusted list of its workspace (the entries its gate did not
    /// compare, such as a session worktree's for a git operation in the workspace, are kept), under the canonical path the gate
    /// found (not made canonical again: a path swapped for a link since then does not move the list to another
    /// workspace), through a temporary file renamed over the old one. A trust file that cannot be used is renamed
    /// `*.bad` and replaced by one with this workspace alone.
    pub fn record(&self, shown: &Shown) -> Result<(), TrustError> {
        let key = shown.workspace.to_string_lossy().into_owned();
        let write = |source| TrustError::Write {
            path: self.path.clone(),
            source,
        };
        let mut stored = match self.load() {
            Ok(stored) => stored,
            Err(_) => {
                fs::rename(&self.path, self.beside(".bad")).map_err(write)?;
                Stored {
                    schema: SCHEMA.to_owned(),
                    ..Stored::default()
                }
            }
        };
        // The entries the gate did not compare stay as they were trusted.
        let kept = stored.workspaces.remove(&key).unwrap_or_default();
        let mut list: BTreeMap<String, String> = kept
            .into_iter()
            .filter(|(path, _)| !shown.scope.covers(path))
            .collect();
        list.extend(flatten(&shown.list));
        stored.workspaces.insert(key, list);
        let content =
            serde_json::to_vec_pretty(&stored).map_err(|error| write(io::Error::other(error)))?;
        self.replace(&content).map_err(write)
    }

    fn beside(&self, suffix: &str) -> PathBuf {
        let mut name = OsString::from(&self.path);
        name.push(suffix);
        name.into()
    }

    fn replace(&self, content: &[u8]) -> io::Result<()> {
        static WRITES: AtomicU64 = AtomicU64::new(0);
        if let Some(folder) = self.path.parent() {
            fs::create_dir_all(folder)?;
        }
        // One name per process and write, so that two writers never share a temporary file.
        let temporary = self.beside(&format!(
            ".{}.{}.tmp",
            std::process::id(),
            WRITES.fetch_add(1, Ordering::Relaxed)
        ));
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)?;
        let written = file.write_all(content).and_then(|()| file.sync_all());
        // Windows does not rename a file that is open.
        drop(file);
        let renamed = written.and_then(|()| fs::rename(&temporary, &self.path));
        if renamed.is_err() {
            let _ = fs::remove_file(&temporary);
        }
        renamed
    }
}

/// The key of a workspace: its canonical path.
fn key(workspace: &Path) -> Result<String, TrustError> {
    fs::canonicalize(workspace)
        .map(|path| path.to_string_lossy().into_owned())
        .map_err(|source| TrustError::Workspace {
            path: workspace.to_owned(),
            source,
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_worktree_file_is_listed_apart_from_its_workspace_twin() {
        let dir = std::env::temp_dir().join(format!("gvade-trust-wt-{}", std::process::id()));
        let (root, tree, home) = (dir.join("root"), dir.join("root/wt"), dir.join("home"));
        for folder in [&tree, &home] {
            fs::create_dir_all(folder).expect("folders");
        }
        fs::write(root.join("CLAUDE.md"), "root\n").expect("writes");
        fs::write(tree.join("CLAUDE.md"), "worktree\n").expect("writes");
        let store = TrustStore::at(dir.join("trust.json")).with_home(home);
        let Ok(Gate::Ask(shown)) = store.gate_with_worktree(&root, &tree) else {
            panic!("an untrusted workspace asks");
        };
        let flat = flatten(shown.list());
        let paths: Vec<&str> = flat.keys().map(String::as_str).collect();
        assert_eq!(paths, vec!["//worktree/CLAUDE.md", "CLAUDE.md"]);
        assert_ne!(flat["CLAUDE.md"], flat["//worktree/CLAUDE.md"]);
        store.record(&shown).expect("records");
        assert!(matches!(
            store.gate_with_worktree(&root, &tree),
            Ok(Gate::Trusted)
        ));
        // The workspace alone is a different list: its worktree twin is gone.
        let Ok(Gate::Ask(alone)) = store.gate(&root) else {
            panic!("the list without the worktree differs");
        };
        assert_eq!(alone.change("//worktree/CLAUDE.md"), Some(Change::Gone));
        let _ = fs::remove_dir_all(&dir);
    }
}
