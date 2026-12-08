//! What a session said and did, kept as the pane shows it (T7 done-when 14, 17): messages and thoughts joined from
//! their chunks, tool calls updated in place, the plan, and the spend the agent last reported.

use std::collections::HashMap;
use std::sync::Arc;

use crate::agent::acp::{
    ContentBlock, PlanEntryStatus, SessionUpdate, ToolCallStatus, ToolCallUpdateFields, ToolKind,
};
use crate::agent::permission::auto_approve_warning;
use crate::agent::{AgentEvent, Spend};

/// One entry of the transcript.
#[derive(Debug, Clone, PartialEq)]
pub enum Entry {
    /// What the person sent.
    User(String),
    /// What the agent said, joined from its chunks.
    Agent(String),
    /// What the agent thought, joined from its chunks.
    Thought(String),
    /// A tool call, kept as the agent last described it.
    Tool(ToolEntry),
    /// The plan as last sent: each item with its state.
    Plan(Vec<(String, PlanEntryStatus)>),
    /// Always the first entry once the history was cut: how many of the oldest entries were dropped.
    Trimmed(usize),
    /// A line of the ADE's own, as the interface wrote it: what resolved a permission request without the person
    /// (T8 done-when 11).
    Note(String),
}

/// The most entries a transcript keeps; past it the oldest are dropped (see [`KEEP_ENTRIES`]).
pub const MAX_ENTRIES: usize = 2000;

/// How many entries are left after a cut: a tenth below [`MAX_ENTRIES`], so a cut is not made on every entry.
pub const KEEP_ENTRIES: usize = MAX_ENTRIES - MAX_ENTRIES / 10;

/// The most bytes one message or thought keeps; the rest of it is cut and the text ends with [`CUT_TEXT`].
pub const MAX_TEXT_BYTES: usize = 256 * 1024;

/// Ends a message that went past [`MAX_TEXT_BYTES`].
pub const CUT_TEXT: &str = "\n[...cut]";

/// A tool call: its kind, its title and its state.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolEntry {
    pub id: String,
    pub kind: ToolKind,
    pub title: String,
    pub status: ToolCallStatus,
}

/// The transcript of one session.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Transcript {
    // Shared, so showing the transcript does not copy it; a change copies only while a copy is held.
    entries: Arc<Vec<Entry>>,
    /// Where each tool call is in `entries`.
    tools: HashMap<String, usize>,
    /// Where the plan is in `entries`.
    plan: Option<usize>,
    spend: Option<Spend>,
    /// The mode the agent last reported, with the warning its update carried ([`auto_approve_warning`]).
    mode: Option<(String, Option<String>)>,
    version: u64,
}

impl Transcript {
    /// Nothing yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// The entries, oldest first.
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// The spend the agent reported at the end of its last turn, if it ever did.
    pub fn spend(&self) -> Option<&Spend> {
        self.spend.as_ref()
    }

    /// The mode the agent last reported (ACP `current_mode_update`), if it ever did.
    pub fn mode(&self) -> Option<&str> {
        self.mode.as_ref().map(|(mode, _)| mode.as_str())
    }

    /// The warning the last mode update carried, when the agent's adapter wrote one (Claude's auto-approve modes).
    pub fn mode_warning(&self) -> Option<&str> {
        self.mode.as_ref()?.1.as_deref()
    }

    /// A number that grows each time the entries or the spend may have changed: a view re-reads only when it did.
    pub fn version(&self) -> u64 {
        self.version
    }

    /// Records what the person sent.
    pub fn push_user(&mut self, text: &str) {
        self.version += 1;
        self.push(Entry::User(capped(text)));
    }

    /// Records a line of the ADE's own ([`Entry::Note`]).
    pub fn push_note(&mut self, text: &str) {
        self.version += 1;
        self.push(Entry::Note(capped(text)));
    }

    /// Adds an entry at the end, dropping the oldest ones when the history is too long.
    fn push(&mut self, entry: Entry) {
        Arc::make_mut(&mut self.entries).push(entry);
        if self.entries.len() > MAX_ENTRIES {
            self.trim();
        }
    }

    /// Keeps the newest [`KEEP_ENTRIES`] entries behind a [`Entry::Trimmed`] marker, and finds the tools and the plan again.
    fn trim(&mut self) {
        let list = Arc::make_mut(&mut self.entries);
        let before = match list.first() {
            Some(Entry::Trimmed(n)) => *n,
            _ => 0,
        };
        let marker = usize::from(before > 0);
        // The marker takes one place: the cut leaves `KEEP_ENTRIES` entries counting it.
        let cut = list.len() - (KEEP_ENTRIES - 1);
        let dropped = cut - marker;
        list.drain(..cut);
        list.insert(0, Entry::Trimmed(before + dropped));
        self.tools.clear();
        self.plan = None;
        for (at, entry) in self.entries.iter().enumerate() {
            match entry {
                Entry::Tool(tool) => {
                    self.tools.insert(tool.id.clone(), at);
                }
                Entry::Plan(_) => self.plan = Some(at),
                _ => {}
            }
        }
    }

    /// Takes in one event of the agent.
    pub fn apply(&mut self, event: &AgentEvent) {
        self.version += 1;
        match event {
            AgentEvent::Update(update) => self.update(update),
            AgentEvent::TurnEnded { spend, .. } => {
                // Each part is kept until the agent sends a newer one: a turn that says only its usage does not
                // make the running cost unknown.
                if spend.cost.is_some() || spend.usage.is_some() {
                    let known = self.spend.get_or_insert_with(Spend::default);
                    if spend.cost.is_some() {
                        known.cost.clone_from(&spend.cost);
                    }
                    if spend.usage.is_some() {
                        known.usage.clone_from(&spend.usage);
                    }
                }
            }
            _ => {}
        }
    }

    fn update(&mut self, update: &SessionUpdate) {
        match update {
            SessionUpdate::UserMessageChunk(chunk) => self.chunk(&chunk.content, Entry::User),
            SessionUpdate::AgentMessageChunk(chunk) => self.chunk(&chunk.content, Entry::Agent),
            SessionUpdate::AgentThoughtChunk(chunk) => self.chunk(&chunk.content, Entry::Thought),
            SessionUpdate::ToolCall(call) => {
                let entry = ToolEntry {
                    id: call.tool_call_id.to_string(),
                    kind: call.kind,
                    title: call.title.clone(),
                    status: call.status,
                };
                match self.tool_mut(&entry.id) {
                    Some(old) => *old = entry,
                    None => {
                        let id = entry.id.clone();
                        self.push(Entry::Tool(entry));
                        // `push` may have cut: the tool is the last entry either way.
                        self.tools.insert(id, self.entries.len() - 1);
                    }
                }
            }
            SessionUpdate::ToolCallUpdate(change) => {
                let ToolCallUpdateFields {
                    kind,
                    status,
                    title,
                    ..
                } = &change.fields;
                if let Some(old) = self.tool_mut(&change.tool_call_id.to_string()) {
                    if let Some(kind) = kind {
                        old.kind = *kind;
                    }
                    if let Some(status) = status {
                        old.status = *status;
                    }
                    if let Some(title) = title {
                        old.title.clone_from(title);
                    }
                }
            }
            SessionUpdate::CurrentModeUpdate(update) => {
                self.mode = Some((
                    update.current_mode_id.0.to_string(),
                    auto_approve_warning(update).map(str::to_owned),
                ));
            }
            SessionUpdate::Plan(plan) => {
                let items = plan
                    .entries
                    .iter()
                    .map(|one| (one.content.clone(), one.status.clone()))
                    .collect();
                match self.plan {
                    Some(at) => Arc::make_mut(&mut self.entries)[at] = Entry::Plan(items),
                    None => {
                        self.push(Entry::Plan(items));
                        self.plan = Some(self.entries.len() - 1);
                    }
                }
            }
            _ => {}
        }
    }

    fn tool_mut(&mut self, id: &str) -> Option<&mut ToolEntry> {
        let at = *self.tools.get(id)?;
        match Arc::make_mut(&mut self.entries).get_mut(at) {
            Some(Entry::Tool(tool)) => Some(tool),
            _ => None,
        }
    }

    /// Joins a text chunk to the last entry when it is of the same sort, else starts one.
    fn chunk(&mut self, block: &ContentBlock, make: fn(String) -> Entry) {
        let ContentBlock::Text(text) = block else {
            return;
        };
        let list = Arc::make_mut(&mut self.entries);
        let joined = match (list.last_mut(), make(String::new())) {
            (Some(Entry::User(old)), Entry::User(_))
            | (Some(Entry::Agent(old)), Entry::Agent(_))
            | (Some(Entry::Thought(old)), Entry::Thought(_)) => {
                append(old, &text.text);
                true
            }
            _ => false,
        };
        if !joined {
            self.push(make(capped(&text.text)));
        }
    }
}

/// The text cut to [`MAX_TEXT_BYTES`], with [`CUT_TEXT`] at its end when it was.
fn capped(text: &str) -> String {
    let mut out = String::new();
    append(&mut out, text);
    out
}

/// Adds `more` to `into` while it stays under [`MAX_TEXT_BYTES`]; what does not fit is cut, once, with a marker.
fn append(into: &mut String, more: &str) {
    if into.ends_with(CUT_TEXT) {
        return;
    }
    let room = MAX_TEXT_BYTES.saturating_sub(into.len());
    if more.len() <= room {
        into.push_str(more);
        return;
    }
    let mut end = room;
    while !more.is_char_boundary(end) {
        end -= 1;
    }
    into.push_str(&more[..end]);
    into.push_str(CUT_TEXT);
}
