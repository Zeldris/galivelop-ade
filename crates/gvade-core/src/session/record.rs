//! What the app state file keeps of a session (Q-178, Q-193).

use std::path::PathBuf;
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

/// The state of a session as the ADE last knew it (Q-187). Where it comes from is the next chunk's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionState {
    /// The agent is working on a turn.
    Working,
    /// A permission request waits for the person.
    NeedsInput,
    /// The turn is over.
    Idle,
    /// The session ended.
    Ended,
    /// The agent process or a turn failed.
    Failed,
}

/// One session in the app state file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionRecord {
    /// The ADE's own id for the session; the agent's id is [`Self::agent_session_id`].
    pub id: String,
    /// The name, which is also the worktree's folder.
    pub name: String,
    /// Which agent runs it.
    pub agent: String,
    /// The workspace the session was started from.
    pub workspace_root: PathBuf,
    /// The session's worktree.
    pub worktree: PathBuf,
    /// The session's branch.
    pub branch: String,
    /// The commit the worktree was cut from.
    pub base_commit: String,
    /// The branch `HEAD` was on then; `None` when it was detached.
    pub base_branch: Option<String>,
    /// When it was created, to the second.
    pub created: SystemTime,
    /// When it ended, to the second; `None` while it has not.
    pub ended: Option<SystemTime>,
    /// The last state known; `None` when none was.
    pub state: Option<SessionState>,
    /// The id the agent gave the session, once it told.
    pub agent_session_id: Option<String>,
}
