//! Permissions (done-when 11 of T6): a `can_use_tool` control request becomes a permission request, put to the
//! session's policy through its [`PermissionDesk`], and the outcome goes back as a `control_response`. Only the
//! option that allows, as offered here, allows a tool. A request of the turn in progress answered `cancelled` makes
//! that turn a cancelled one.

use std::collections::HashMap;
use std::sync::Arc;

use serde_json::{Value, json};

use super::super::AgentEvent;
use super::super::acp::{
    PermissionOption, PermissionOptionKind, RequestPermissionOutcome, RequestPermissionRequest,
    SessionId, ToolCallUpdate, ToolCallUpdateFields,
};
use super::super::permission::{PermissionDesk, PermissionTicket};
use super::super::process::ProcessInput;
use super::{Shared, updates};

const ALLOW: &str = "allow";
const REJECT: &str = "reject";

/// The tools the adapter allows without asking the policy (Q-212): they only keep the agent's own list of tasks, and
/// Claude Code's documentation says they need no permission, yet a `can_use_tool` for `TodoWrite` was observed (version
/// unknown; `docs/research/approvals.md`, Q1 "TodoWrite", read 2026-12-07).
const ALLOWED_UNASKED: [&str; 5] = [
    "TodoWrite",
    "TaskCreate",
    "TaskGet",
    "TaskList",
    "TaskUpdate",
];

/// The permission requests `claude` sends, on the thread that reads it.
pub(super) struct Permissions {
    desk: PermissionDesk,
    /// The tickets of the requests by their `request_id`, to withdraw them.
    asked: HashMap<String, PermissionTicket>,
}

impl Permissions {
    pub(super) fn new(desk: PermissionDesk) -> Self {
        Self {
            desk,
            asked: HashMap::new(),
        }
    }

    /// Takes a `can_use_tool`; the error is why the session cannot go on.
    pub(super) fn ask(
        &mut self,
        message: &Value,
        shared: &Arc<Shared>,
        input: &ProcessInput,
    ) -> Result<(), String> {
        let Some(id) = message["request_id"].as_str() else {
            return Err("a `can_use_tool` request has no `request_id` to answer".to_owned());
        };
        // A request that takes the id of one still waiting replaces it: one id, one answer.
        self.withdraw(id);
        if let Some(tool_input) = allowed_unasked(&message["request"]) {
            let allow = json!({"behavior": "allow", "updatedInput": tool_input});
            // A reply that cannot be written means the process is ending, which is reported by itself.
            let _ = input.write_line(&response(id, allow));
            return Ok(());
        }
        let (session_id, turn) = {
            let state = shared.lock();
            (state.session_id.clone(), state.turn)
        };
        let Some((request, tool_input)) =
            session_id.and_then(|session| request(session, &message["request"]))
        else {
            let reason = "The adapter could not tell what this request would allow.";
            // A reply that cannot be written means the process is ending, which is reported by itself.
            let _ = input.write_line(&response(id, deny(reason)));
            return Ok(());
        };
        // Sent before the policy is asked, so it comes before anything its answer brings.
        shared
            .lock()
            .send(AgentEvent::Permission(Box::new(request.clone())));
        let (input, id_of_answer) = (input.clone(), id.to_owned());
        let shared = shared.clone();
        let ticket = self.desk.ask(&request, move |outcome| {
            let behavior = behavior(&outcome, tool_input);
            if behavior["interrupt"] == true {
                // Before the answer is written: the `result` it brings may be read at once.
                shared.lock().cancel_turn(turn);
            }
            let _ = input.write_line(&response(&id_of_answer, behavior));
        });
        self.asked.insert(id.to_owned(), ticket);
        Ok(())
    }

    /// Forgets the request `id`, without answering it.
    pub(super) fn withdraw(&mut self, id: &str) {
        if let Some(ticket) = self.asked.remove(id) {
            self.desk.withdraw(ticket);
        }
    }
}

/// The input of a request for one of [`ALLOWED_UNASKED`], which is allowed as it is.
fn allowed_unasked(asked: &Value) -> Option<&Value> {
    let name = asked["tool_name"].as_str()?;
    ALLOWED_UNASKED
        .contains(&name)
        .then(|| asked.get("input").filter(|input| input.is_object()))
        .flatten()
}

/// The permission request of a `can_use_tool`, with the input it asks to run; `None` when something is missing. It
/// describes the call itself, so the policy sees the very input an `allow` sends back, announced or not.
fn request(session: SessionId, asked: &Value) -> Option<(RequestPermissionRequest, Value)> {
    let id = asked["tool_use_id"].as_str()?;
    let name = asked["tool_name"].as_str()?;
    let input = asked.get("input").filter(|input| input.is_object())?;
    let fields = ToolCallUpdateFields::new()
        .title(updates::title(name, input))
        .kind(updates::kind(name))
        .raw_input(input.clone());
    // An edit's path, so the rules match it (T8 chunk A2); a tool without one keeps no `locations`.
    let locations = updates::locations(name, input);
    let fields = if locations.is_empty() {
        fields
    } else {
        fields.locations(locations)
    };
    let options = vec![
        PermissionOption::new(ALLOW, "Allow", PermissionOptionKind::AllowOnce),
        PermissionOption::new(REJECT, "Reject", PermissionOptionKind::RejectOnce),
    ];
    let call = ToolCallUpdate::new(id.to_owned(), fields);
    Some((
        RequestPermissionRequest::new(session, call, options),
        input.clone(),
    ))
}

/// What `claude` is told of an outcome.
fn behavior(outcome: &RequestPermissionOutcome, input: Value) -> Value {
    match outcome {
        RequestPermissionOutcome::Selected(selected) if &*selected.option_id.0 == ALLOW => {
            json!({"behavior": "allow", "updatedInput": input})
        }
        RequestPermissionOutcome::Selected(_) => deny("Denied by the permission policy."),
        // `cancelled`, and whatever the protocol adds later.
        _ => {
            let mut response = deny("The turn was cancelled.");
            response["interrupt"] = Value::Bool(true);
            response
        }
    }
}

fn deny(message: &str) -> Value {
    json!({"behavior": "deny", "message": message})
}

/// The line that answers the control request `id`.
fn response(id: &str, response: Value) -> String {
    json!({
        "type": "control_response",
        "response": {"subtype": "success", "request_id": id, "response": response}
    })
    .to_string()
}
