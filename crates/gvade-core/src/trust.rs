//! The trust gate (Q-210): for each offered agent, the repo files of table Q3 of `docs/research/approvals.md` that
//! exist in a workspace, each with its SHA-256, and the lists the person trusted, kept in `gvade/trust.json` of the
//! config folder and keyed by the workspace's canonical path.
//!
//! Paths in a list are relative to the workspace and use `/` on every system, so a hash and a stored list read the
//! same on Linux and Windows.

use std::collections::BTreeMap;
use std::error::Error;
use std::ffi::OsString;
use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// The schema of the trust file.
pub const SCHEMA: &str = "gvade.trust/1";

/// The repo paths each agent loads, from table Q3. A path is a file or a folder; a folder is hashed over its files.
/// Settings keys of those files (MCP servers, `extraKnownMarketplaces`, `headersHelper`, hooks) are covered by the
/// file that holds them.
pub fn agent_paths(agent: &str) -> &'static [&'static str] {
    match agent {
        "claude" => &[
            "CLAUDE.md",
            ".claude/settings.json",
            ".claude/settings.local.json",
            ".mcp.json",
            ".claude/skills",
            ".claude/agents",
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

/// A repo file (or folder) an agent loads, with its SHA-256 in lowercase hex.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hashed {
    /// Relative to the workspace, with `/` separators.
    pub path: String,
    pub sha256: String,
}

/// The files one agent loads from the workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentFiles {
    pub agent: String,
    pub files: Vec<Hashed>,
}

/// For each agent id, the paths of [`agent_paths`] that exist in `workspace`, hashed. An agent with none is listed
/// with an empty list.
pub fn list(workspace: &Path, agents: &[&str]) -> io::Result<Vec<AgentFiles>> {
    agents
        .iter()
        .map(|agent| {
            let mut files = Vec::new();
            for path in agent_paths(agent) {
                if let Some(sha256) = hash_path(&workspace.join(path))? {
                    files.push(Hashed {
                        path: (*path).to_owned(),
                        sha256,
                    });
                }
            }
            Ok(AgentFiles {
                agent: (*agent).to_owned(),
                files,
            })
        })
        .collect()
}

/// The files of a list once each, path to hash: two agents loading the same file share it.
pub fn flatten(list: &[AgentFiles]) -> BTreeMap<String, String> {
    list.iter()
        .flat_map(|agent| agent.files.iter())
        .map(|file| (file.path.clone(), file.sha256.clone()))
        .collect()
}

/// The hash of a file, of a folder over its files, or of a symbolic link over its target; `None` when nothing is
/// there. A folder's hash covers, for each file sorted by its `/`-separated relative path, the path and the file's
/// own hash, so a rename changes it too.
pub fn hash_path(path: &Path) -> io::Result<Option<String>> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    if !metadata.is_dir() {
        return hash_entry(path, &metadata).map(Some);
    }
    let mut entries = Vec::new();
    walk(path, "", &mut entries)?;
    entries.sort();
    let mut hasher = Sha256::new();
    for (relative, sha256) in entries {
        hasher.update(relative.as_bytes());
        hasher.update(b"\0");
        hasher.update(sha256.as_bytes());
        hasher.update(b"\n");
    }
    Ok(Some(hex(&hasher.finalize())))
}

/// Collects every file under `folder` with its hash; folders behind symbolic links are not entered.
fn walk(folder: &Path, prefix: &str, entries: &mut Vec<(String, String)>) -> io::Result<()> {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let relative = format!("{prefix}{name}");
        let metadata = fs::symlink_metadata(entry.path())?;
        if metadata.is_dir() {
            walk(&entry.path(), &format!("{relative}/"), entries)?;
        } else {
            entries.push((relative, hash_entry(&entry.path(), &metadata)?));
        }
    }
    Ok(())
}

fn hash_entry(path: &Path, metadata: &fs::Metadata) -> io::Result<String> {
    if metadata.is_symlink() {
        let target = fs::read_link(path)?;
        let target = target.to_string_lossy().replace('\\', "/");
        return Ok(hex(&Sha256::digest(format!("link:{target}").as_bytes())));
    }
    Ok(hex(&Sha256::digest(fs::read(path)?)))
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

/// The trust file at a given path.
#[derive(Debug, Clone)]
pub struct TrustStore {
    path: PathBuf,
}

impl TrustStore {
    /// The trust file at `path`.
    pub fn at(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    /// `gvade/trust.json` in `config_dir`.
    pub fn in_config_dir(config_dir: &Path) -> Self {
        Self::at(config_dir.join("gvade").join("trust.json"))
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
        match self.trusted(workspace) {
            Ok(trusted) => Checked {
                status: compare(trusted.as_ref(), &flatten(current)),
                error: None,
            },
            Err(error) => Checked {
                status: Status::NotTrusted,
                error: Some(error),
            },
        }
    }

    /// Records `current` as the trusted list of `workspace`, through a temporary file renamed over the old one. A
    /// trust file that cannot be used is renamed `*.bad` and replaced by one with this workspace alone.
    pub fn record(&self, workspace: &Path, current: &[AgentFiles]) -> Result<(), TrustError> {
        let key = key(workspace)?;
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
        stored.workspaces.insert(key, flatten(current));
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
