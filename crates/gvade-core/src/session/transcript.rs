//! What a session said and did, kept as the pane shows it (T7 done-when 14, 17): messages and thoughts joined from
//! their chunks, tool calls updated in place, the plan, and the spend the agent last reported.

use crate::agent::acp::{
    ContentBlock, PlanEntryStatus, SessionUpdate, ToolCallStatus, ToolCallUpdateFields, ToolKind,
};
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
}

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
    entries: Vec<Entry>,
    spend: Option<Spend>,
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

    /// Records what the person sent.
    pub fn push_user(&mut self, text: &str) {
        self.entries.push(Entry::User(text.to_owned()));
    }

    /// Takes in one event of the agent.
    pub fn apply(&mut self, event: &AgentEvent) {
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
                    None => self.entries.push(Entry::Tool(entry)),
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
            SessionUpdate::Plan(plan) => {
                let items = plan
                    .entries
                    .iter()
                    .map(|one| (one.content.clone(), one.status.clone()))
                    .collect();
                match self
                    .entries
                    .iter_mut()
                    .find(|e| matches!(e, Entry::Plan(_)))
                {
                    Some(old) => *old = Entry::Plan(items),
                    None => self.entries.push(Entry::Plan(items)),
                }
            }
            _ => {}
        }
    }

    fn tool_mut(&mut self, id: &str) -> Option<&mut ToolEntry> {
        self.entries.iter_mut().find_map(|entry| match entry {
            Entry::Tool(tool) if tool.id == id => Some(tool),
            _ => None,
        })
    }

    /// Joins a text chunk to the last entry when it is of the same sort, else starts one.
    fn chunk(&mut self, block: &ContentBlock, make: fn(String) -> Entry) {
        let ContentBlock::Text(text) = block else {
            return;
        };
        let fresh = make(text.text.clone());
        match (self.entries.last_mut(), &fresh) {
            (Some(Entry::User(old)), Entry::User(add))
            | (Some(Entry::Agent(old)), Entry::Agent(add))
            | (Some(Entry::Thought(old)), Entry::Thought(add)) => old.push_str(add),
            _ => self.entries.push(fresh),
        }
    }
}
