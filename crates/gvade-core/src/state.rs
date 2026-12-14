//! The app state file, schema [`SCHEMA`] (Q-82, Q-83, Q-90), and which of its repositories are gone (Q-97).

use std::collections::BTreeMap;
use std::error::Error;
use std::ffi::OsString;
use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::git::{Git, GitError};
use crate::repos::is_top_level;
use crate::session::{SessionRecord, SessionState};
use crate::workspace::{OpenError, Workspace, folder_name};

/// The schema written in the file. A `gvade.recent/1` file is read as this one with no sessions; any other schema is
/// set aside.
pub const SCHEMA: &str = "gvade.recent/2";

/// The schema before sessions were kept: read as [`SCHEMA`] with no sessions, never set aside (Q-193).
const SCHEMA_V1: &str = "gvade.recent/1";

/// How many recent entries are kept.
pub const RECENT_LIMIT: usize = 20;

/// A repository opened before.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecentEntry {
    /// The root of its working tree.
    pub path: PathBuf,
    /// The name of the root folder.
    pub name: String,
    /// When it was last opened, in whole seconds.
    pub last_opened: SystemTime,
    /// Whether it used Galivelop-workflow then.
    pub uses_workflow: bool,
}

/// What the ADE remembers between runs. Nothing leaves it except through an explicit call, and the oldest recent
/// entry past [`RECENT_LIMIT`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AppState {
    recent: Vec<RecentEntry>,
    repos_folders: Vec<PathBuf>,
    open_workspaces: Vec<PathBuf>,
    active_workspace: Option<PathBuf>,
    sessions: Vec<SessionRecord>,
    terminal_height: Option<u32>,
}

/// A session that ends is `Ended`, except one that failed: it keeps the failure.
fn end_state(session: &mut SessionRecord) {
    if session.state != Some(SessionState::Failed) {
        session.state = Some(SessionState::Ended);
    }
}

impl AppState {
    /// The height the person gave the terminal panel, in logical pixels; `None` until they drag it.
    pub fn terminal_height(&self) -> Option<u32> {
        self.terminal_height
    }

    /// Remembers the height of the terminal panel.
    pub fn set_terminal_height(&mut self, height: u32) {
        self.terminal_height = Some(height);
    }

    /// The recorded sessions, oldest first.
    pub fn sessions(&self) -> &[SessionRecord] {
        &self.sessions
    }

    /// The session with this ADE id.
    pub fn session(&self, id: &str) -> Option<&SessionRecord> {
        self.sessions.iter().find(|session| session.id == id)
    }

    /// Records a session; one with the same id is replaced where it stands.
    pub fn add_session(&mut self, record: SessionRecord) {
        match self.sessions.iter_mut().find(|one| one.id == record.id) {
            Some(one) => *one = record,
            None => self.sessions.push(record),
        }
    }

    /// Forgets the session with this id when its worktree is gone from the disk (Q-179); false when there is no such
    /// session, it is not ended, or its worktree is still there or cannot be told (an I/O error is not "gone").
    pub fn forget_missing_session(&mut self, id: &str) -> bool {
        let Some(at) = self.sessions.iter().position(|session| session.id == id) else {
            return false;
        };
        let session = &self.sessions[at];
        if session.ended.is_none() || !matches!(session.worktree.try_exists(), Ok(false)) {
            return false;
        }
        self.sessions.remove(at);
        true
    }

    fn session_mut(&mut self, id: &str) -> Option<&mut SessionRecord> {
        self.sessions.iter_mut().find(|session| session.id == id)
    }

    /// Sets the last state of a session; false when there is none with that id.
    pub fn set_session_state(&mut self, id: &str, state: SessionState) -> bool {
        self.session_mut(id)
            .map(|session| session.state = Some(state))
            .is_some()
    }

    /// Records the id the agent gave the session; false when there is none with that id.
    pub fn set_agent_session_id(&mut self, id: &str, agent_session_id: &str) -> bool {
        self.session_mut(id)
            .map(|session| session.agent_session_id = Some(agent_session_id.to_owned()))
            .is_some()
    }

    /// Records the session as ended at `now` (the first end time is kept); false when there is none with that id.
    pub fn end_session(&mut self, id: &str, now: SystemTime) -> bool {
        self.session_mut(id)
            .map(|session| {
                session.ended.get_or_insert(now);
                end_state(session);
            })
            .is_some()
    }

    /// On start: every session that was not ended is recorded as ended at `now`, since no agent survives a
    /// restart. Returns how many were.
    pub fn end_unfinished_sessions(&mut self, now: SystemTime) -> usize {
        let mut count = 0;
        for session in self.sessions.iter_mut().filter(|one| one.ended.is_none()) {
            session.ended = Some(now);
            end_state(session);
            count += 1;
        }
        count
    }

    /// The recent list, newest first.
    pub fn recent(&self) -> &[RecentEntry] {
        &self.recent
    }

    /// The repos folders, in the order they were added.
    pub fn repos_folders(&self) -> &[PathBuf] {
        &self.repos_folders
    }

    /// The roots of the open workspaces, in the order they were opened.
    pub fn open_workspaces(&self) -> &[PathBuf] {
        &self.open_workspaces
    }

    /// The active one among the open workspaces; `None` only when none is open.
    pub fn active_workspace(&self) -> Option<&Path> {
        self.active_workspace.as_deref()
    }

    /// Puts `workspace`, opened at `now`, at the top of the recent list.
    pub fn remember(&mut self, workspace: &Workspace, now: SystemTime) {
        self.recent.retain(|entry| entry.path != workspace.root);
        self.recent.insert(
            0,
            RecentEntry {
                path: workspace.root.clone(),
                name: workspace.name.clone(),
                last_opened: from_seconds(seconds(now)).unwrap_or(UNIX_EPOCH),
                uses_workflow: workspace.uses_workflow,
            },
        );
        self.recent.truncate(RECENT_LIMIT);
    }

    /// Removes `path` from the recent list; whether it was there.
    pub fn remove_recent(&mut self, path: &Path) -> bool {
        let before = self.recent.len();
        self.recent.retain(|entry| entry.path != path);
        self.recent.len() != before
    }

    /// Adds a repos folder, once.
    pub fn add_repos_folder(&mut self, folder: PathBuf) {
        if !self.repos_folders.contains(&folder) {
            self.repos_folders.push(folder);
        }
    }

    /// Removes a repos folder.
    pub fn remove_repos_folder(&mut self, folder: &Path) {
        self.repos_folders.retain(|kept| kept != folder);
    }

    /// Adds a workspace to the open ones, once, and makes it the active one.
    pub fn open_workspace(&mut self, root: PathBuf) {
        if !self.open_workspaces.contains(&root) {
            self.open_workspaces.push(root.clone());
        }
        self.active_workspace = Some(root);
    }

    /// Makes an open workspace the active one; a path that is not open changes nothing.
    pub fn activate(&mut self, root: &Path) {
        if self.open_workspaces.iter().any(|open| open == root) {
            self.active_workspace = Some(root.to_path_buf());
        }
    }

    /// Makes the open workspace after the active one active, the first after the last (Ctrl+Tab).
    pub fn activate_next(&mut self) {
        self.cycle(1);
    }

    /// Makes the open workspace before the active one active, the last before the first (Ctrl+Shift+Tab).
    pub fn activate_previous(&mut self) {
        self.cycle(self.open_workspaces.len().saturating_sub(1));
    }

    /// Moves the active one `steps` places forward, wrapping around; with none open there is nothing to activate.
    fn cycle(&mut self, steps: usize) {
        let open = &self.open_workspaces;
        let Some(index) = open
            .iter()
            .position(|root| Some(root) == self.active_workspace.as_ref())
        else {
            return;
        };
        self.active_workspace = Some(open[(index + steps) % open.len()].clone());
    }

    /// Opens again, in order, the workspaces open at the last close; the active one stays
    /// [`AppState::active_workspace`]. One that cannot be opened is still returned, and nothing leaves the state. It
    /// runs git per workspace: the interface calls it on a thread of its own, over a copy of the state.
    pub fn restore(&self, git: &dyn Git) -> Vec<Restored> {
        self.open_workspaces
            .iter()
            .map(|root| Restored {
                root: root.clone(),
                name: folder_name(root),
                workspace: reopen(git, root),
            })
            .collect()
    }

    /// Closes a workspace; it stays in the recent list. Closing the active one activates the next, or else the
    /// previous.
    pub fn close_workspace(&mut self, root: &Path) {
        let Some(index) = self.open_workspaces.iter().position(|open| open == root) else {
            return;
        };
        self.open_workspaces.remove(index);
        if self.active_workspace.as_deref() == Some(root) {
            let next = self.open_workspaces.get(index);
            self.active_workspace = next.or(self.open_workspaces.last()).cloned();
        }
    }

    /// Looks at every path of the recent list and the open workspaces, each once. It runs git per path and changes
    /// nothing: the interface calls it on a thread of its own, over a copy of the state.
    pub fn presences(&self, git: &dyn Git) -> BTreeMap<PathBuf, Presence> {
        let mut found = BTreeMap::new();
        let recent = self.recent.iter().map(|entry| &entry.path);
        for path in recent.chain(&self.open_workspaces) {
            found
                .entry(path.clone())
                .or_insert_with(|| presence_of(git, path));
        }
        found
    }
}

/// Whether the repository of a stored path is still there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Presence {
    /// The path is the root of a working tree.
    Present,
    /// The path is gone, or is no longer the root of a git working tree.
    Missing,
    /// It could not be told: git or the filesystem failed ("dubious ownership", no git binary, no permission), which
    /// is no proof that the repository is gone.
    Unverified { reason: String },
}

impl Presence {
    /// Whether the entry is to be marked missing.
    pub fn is_missing(&self) -> bool {
        *self == Self::Missing
    }
}

/// Looks for the repository whose root is `path`.
pub fn presence_of(git: &dyn Git, path: &Path) -> Presence {
    let unverified = |reason: String| Presence::Unverified { reason };
    match fs::metadata(path) {
        Ok(found) if !found.is_dir() => return Presence::Missing,
        Ok(_) => {}
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
            ) =>
        {
            return Presence::Missing;
        }
        Err(error) => return unverified(error.to_string()),
    }
    match is_top_level(git, path) {
        Ok(true) => Presence::Present,
        Ok(false) | Err(GitError::NotAWorkTree { .. } | GitError::Bare { .. }) => Presence::Missing,
        Err(error) => unverified(error.to_string()),
    }
}

/// A workspace open at the last close, as found at start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Restored {
    /// Its root as the state holds it.
    pub root: PathBuf,
    /// The name of the root folder, also when it could not be opened.
    pub name: String,
    /// The workspace, or why there is none.
    pub workspace: Result<Workspace, Unopened>,
}

/// Why a workspace was not opened again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unopened {
    /// As [`Presence::Missing`] (Q-97).
    Missing,
    /// As [`Presence::Unverified`], or git failed while opening it.
    Unverified { reason: String },
}

/// Opens the workspace at `root` only once it is known to be there: [`Workspace::open`] alone, on a folder that lost
/// its `.git`, opens a parent repository.
fn reopen(git: &dyn Git, root: &Path) -> Result<Workspace, Unopened> {
    match presence_of(git, root) {
        Presence::Present => Workspace::open(git, root).map_err(|error| match error {
            OpenError::PathNotFound { .. }
            | OpenError::NotARepository { .. }
            | OpenError::BareRepository { .. } => Unopened::Missing,
            OpenError::Git(error) => Unopened::Unverified {
                reason: error.to_string(),
            },
        }),
        Presence::Missing => Err(Unopened::Missing),
        Presence::Unverified { reason } => Err(Unopened::Unverified { reason }),
    }
}

/// A state file that could not be used and was renamed, to be told to the person.
#[must_use]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetAside {
    /// Where the file is now.
    pub moved_to: PathBuf,
    /// Why it could not be used.
    pub reason: String,
}

impl fmt::Display for SetAside {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "the state file could not be used ({}); it was kept as `{}`",
            self.reason,
            self.moved_to.display()
        )
    }
}

/// What loading the state file gives.
#[derive(Debug)]
pub struct Loaded {
    /// The state; empty when there is no file or it was set aside.
    pub state: AppState,
    /// The report of a file set aside.
    pub set_aside: Option<SetAside>,
}

/// Why the state file cannot be loaded or saved.
#[derive(Debug)]
pub enum StateError {
    /// A file that cannot be used could not be renamed either; it is left untouched.
    SetAside {
        path: PathBuf,
        reason: String,
        source: io::Error,
    },
    /// The new state could not be written.
    Write {
        path: PathBuf,
        source: io::Error,
        /// The report of the previous file, when it had already been set aside.
        set_aside: Option<SetAside>,
    },
}

impl fmt::Display for StateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SetAside {
                path,
                reason,
                source,
            } => write!(
                f,
                "`{}` could not be used ({reason}) and could not be renamed to keep it: {source}",
                path.display()
            ),
            Self::Write {
                path,
                source,
                set_aside,
            } => {
                write!(f, "could not write `{}`: {source}", path.display())?;
                match set_aside {
                    Some(set_aside) => write!(f, "; {set_aside}"),
                    None => Ok(()),
                }
            }
        }
    }
}

impl Error for StateError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::SetAside { source, .. } | Self::Write { source, .. } => Some(source),
        }
    }
}

/// What is at the path of the state file.
enum Found {
    Nothing,
    State(AppState),
    Unusable(String),
}

/// The state file at a given path.
#[derive(Debug, Clone)]
pub struct StateFile {
    path: PathBuf,
}

impl StateFile {
    /// The state file at `path`.
    pub fn at(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    /// `gvade/recent.json` in the user's config folder; `None` when the system names none.
    pub fn in_config_dir() -> Option<Self> {
        Some(Self::at(
            dirs::config_dir()?.join("gvade").join("recent.json"),
        ))
    }

    /// Where the file is.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Reads the state. With no file it is empty; a file that cannot be read or is of a schema other than [`SCHEMA`]
    /// (and `gvade.recent/1`, which is read as it) is renamed `*.bad` and reported.
    pub fn load(&self) -> Result<Loaded, StateError> {
        let (state, set_aside) = match self.find() {
            Found::Nothing => (AppState::default(), None),
            Found::State(state) => (state, None),
            Found::Unusable(reason) => (AppState::default(), Some(self.set_aside(reason)?)),
        };
        Ok(Loaded { state, set_aside })
    }

    /// Writes the state through a temporary file renamed over the old one, creating the folder. A file in the way that
    /// cannot be used (written since the load by something else) is set aside first and reported.
    pub fn save(&self, state: &AppState) -> Result<Option<SetAside>, StateError> {
        let set_aside = match self.find() {
            Found::Unusable(reason) => Some(self.set_aside(reason)?),
            Found::Nothing | Found::State(_) => None,
        };
        match self.replace(&encode(state)) {
            Ok(()) => Ok(set_aside),
            Err(source) => Err(StateError::Write {
                path: self.path.clone(),
                source,
                set_aside,
            }),
        }
    }

    fn find(&self) -> Found {
        match fs::read(&self.path) {
            Ok(bytes) => match decode(&bytes) {
                Ok(state) => Found::State(state),
                Err(reason) => Found::Unusable(reason),
            },
            Err(error) if error.kind() == io::ErrorKind::NotFound => Found::Nothing,
            Err(error) => Found::Unusable(error.to_string()),
        }
    }

    /// Renames the file to the first free name among `*.bad`, `*.bad.1`, `*.bad.2`…: an earlier one is kept too.
    fn set_aside(&self, reason: String) -> Result<SetAside, StateError> {
        let mut number = 0_u32;
        let renamed = loop {
            let suffix = match number {
                0 => ".bad".to_owned(),
                n => format!(".bad.{n}"),
            };
            let target = self.beside(&suffix);
            match fs::symlink_metadata(&target) {
                Ok(_) => number += 1,
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    break fs::rename(&self.path, &target).map(|()| target);
                }
                Err(error) => break Err(error),
            }
        };
        match renamed {
            Ok(moved_to) => Ok(SetAside { moved_to, reason }),
            Err(source) => Err(StateError::SetAside {
                path: self.path.clone(),
                reason,
                source,
            }),
        }
    }

    /// The path of the file with `suffix` added to its name.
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
        // On Unix and on Windows, `rename` replaces an existing file.
        let renamed = written.and_then(|()| fs::rename(&temporary, &self.path));
        if renamed.is_err() {
            // The error to report is the first one.
            let _ = fs::remove_file(&temporary);
        }
        renamed
    }
}

fn seconds(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

fn from_seconds(seconds: u64) -> Option<SystemTime> {
    UNIX_EPOCH.checked_add(Duration::from_secs(seconds))
}

/// A path in the JSON: a string, or its raw units when it is not Unicode and a string would lose them.
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum StoredPath {
    Text(String),
    #[cfg(unix)]
    Bytes {
        unix_bytes: Vec<u8>,
    },
    #[cfg(windows)]
    Wide {
        windows_wide: Vec<u16>,
    },
}

impl From<&PathBuf> for StoredPath {
    fn from(path: &PathBuf) -> Self {
        if let Some(text) = path.to_str() {
            return Self::Text(text.to_owned());
        }
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStrExt;
            Self::Bytes {
                unix_bytes: path.as_os_str().as_bytes().to_vec(),
            }
        }
        #[cfg(windows)]
        {
            use std::os::windows::ffi::OsStrExt;
            Self::Wide {
                windows_wide: path.as_os_str().encode_wide().collect(),
            }
        }
    }
}

impl From<StoredPath> for PathBuf {
    fn from(stored: StoredPath) -> Self {
        match stored {
            StoredPath::Text(text) => text.into(),
            #[cfg(unix)]
            StoredPath::Bytes { unix_bytes } => {
                use std::os::unix::ffi::OsStringExt;
                OsString::from_vec(unix_bytes).into()
            }
            #[cfg(windows)]
            StoredPath::Wide { windows_wide } => {
                use std::os::windows::ffi::OsStringExt;
                OsString::from_wide(&windows_wide).into()
            }
        }
    }
}

/// The part of the file read before anything else.
#[derive(Deserialize)]
struct Header {
    schema: String,
}

#[derive(Serialize, Deserialize)]
struct Document {
    schema: String,
    recent: Vec<StoredEntry>,
    repos_folders: Vec<StoredPath>,
    open_workspaces: Vec<StoredPath>,
    active_workspace: Option<StoredPath>,
    /// Absent in a `gvade.recent/1` file, whose value (if any) is not read; read as sessions only for `/2`.
    #[serde(default)]
    sessions: Option<serde_json::Value>,
    /// Absent until the terminal panel is resized.
    #[serde(default)]
    terminal_height: Option<u32>,
}

#[derive(Serialize, Deserialize)]
struct StoredSession {
    id: String,
    name: String,
    agent: String,
    workspace_root: StoredPath,
    worktree: StoredPath,
    branch: String,
    base_commit: String,
    base_branch: Option<String>,
    /// Seconds since the Unix epoch.
    created: u64,
    ended: Option<u64>,
    /// A state this build does not know reads as none: unknown stays unknown, and the file is not set aside.
    #[serde(default, deserialize_with = "known_state")]
    state: Option<SessionState>,
    agent_session_id: Option<String>,
}

fn known_state<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<SessionState>, D::Error> {
    let value = Option::<serde_json::Value>::deserialize(deserializer)?;
    Ok(value.and_then(|value| serde_json::from_value(value).ok()))
}

#[derive(Serialize, Deserialize)]
struct StoredEntry {
    path: StoredPath,
    name: String,
    /// Seconds since the Unix epoch.
    last_opened: u64,
    uses_workflow: bool,
}

fn encode(state: &AppState) -> Vec<u8> {
    let paths = |list: &[PathBuf]| list.iter().map(StoredPath::from).collect();
    let document = Document {
        schema: SCHEMA.to_owned(),
        recent: state
            .recent
            .iter()
            .map(|entry| StoredEntry {
                path: (&entry.path).into(),
                name: entry.name.clone(),
                last_opened: seconds(entry.last_opened),
                uses_workflow: entry.uses_workflow,
            })
            .collect(),
        repos_folders: paths(&state.repos_folders),
        open_workspaces: paths(&state.open_workspaces),
        active_workspace: state.active_workspace.as_ref().map(StoredPath::from),
        sessions: Some(serde_json::Value::Array(
            state
                .sessions
                .iter()
                .map(|session| StoredSession {
                    id: session.id.clone(),
                    name: session.name.clone(),
                    agent: session.agent.clone(),
                    workspace_root: (&session.workspace_root).into(),
                    worktree: (&session.worktree).into(),
                    branch: session.branch.clone(),
                    base_commit: session.base_commit.clone(),
                    base_branch: session.base_branch.clone(),
                    created: seconds(session.created),
                    ended: session.ended.map(seconds),
                    state: session.state,
                    agent_session_id: session.agent_session_id.clone(),
                })
                .map(|stored| serde_json::to_value(stored).expect("strings and numbers serialize"))
                .collect(),
        )),
        terminal_height: state.terminal_height,
    };
    serde_json::to_vec_pretty(&document).expect("strings, numbers and lists always serialize")
}

/// The state in `bytes`, or why there is none.
fn decode(bytes: &[u8]) -> Result<AppState, String> {
    let header: Header =
        serde_json::from_slice(bytes).map_err(|error| format!("no schema: {error}"))?;
    if header.schema != SCHEMA && header.schema != SCHEMA_V1 {
        return Err(format!("its schema is `{}`, not `{SCHEMA}`", header.schema));
    }
    let document: Document = serde_json::from_slice(bytes).map_err(|error| error.to_string())?;
    let recent = document
        .recent
        .into_iter()
        .map(|entry| {
            let last_opened = from_seconds(entry.last_opened)
                .ok_or_else(|| format!("not a time: {}", entry.last_opened))?;
            Ok(RecentEntry {
                path: entry.path.into(),
                name: entry.name,
                last_opened,
                uses_workflow: entry.uses_workflow,
            })
        })
        .collect::<Result<_, String>>()?;
    let paths = |list: Vec<StoredPath>| list.into_iter().map(PathBuf::from).collect::<Vec<_>>();
    let open_workspaces = paths(document.open_workspaces);
    // An active one that is not open gives way to the first.
    let active_workspace = document
        .active_workspace
        .map(PathBuf::from)
        .filter(|active| open_workspaces.contains(active))
        .or_else(|| open_workspaces.first().cloned());
    let time = |value: u64| from_seconds(value).ok_or_else(|| format!("not a time: {value}"));
    // A `/1` file has no sessions, and whatever such a key held is not read as one.
    let stored: Vec<StoredSession> = match document.sessions {
        Some(value) if header.schema != SCHEMA_V1 => {
            serde_json::from_value(value).map_err(|error| error.to_string())?
        }
        _ => Vec::new(),
    };
    let sessions = stored
        .into_iter()
        .map(|session| {
            Ok(SessionRecord {
                id: session.id,
                name: session.name,
                agent: session.agent,
                workspace_root: session.workspace_root.into(),
                worktree: session.worktree.into(),
                branch: session.branch,
                base_commit: session.base_commit,
                base_branch: session.base_branch,
                created: time(session.created)?,
                ended: session.ended.map(time).transpose()?,
                state: session.state,
                agent_session_id: session.agent_session_id,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(AppState {
        sessions,
        recent,
        repos_folders: paths(document.repos_folders),
        open_workspaces,
        active_workspace,
        terminal_height: document.terminal_height,
    })
}
