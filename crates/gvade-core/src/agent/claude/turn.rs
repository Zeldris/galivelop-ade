//! The end of a turn (done-when 12 of T6): what a `result` line says, in ACP.

use serde_json::Value;

use super::super::acp::{self, Cost, StopReason, Usage};

/// The JSON-RPC code of an internal error, which a failed turn is given.
const INTERNAL_ERROR: i32 = -32603;

/// How a `result` ends a turn: why it stopped, or the error it failed with. `None` for one that is neither, of a
/// subtype added later. `cancelled` says whether the turn was cancelled, by the caller or by a permission answered
/// `cancelled`. A `success` that says `is_error` is a failure (an error of the API).
pub(super) fn outcome(result: &Value, cancelled: bool) -> Option<Result<StopReason, acp::Error>> {
    let subtype = result["subtype"].as_str().unwrap_or_default();
    match subtype {
        "success" if result["is_error"] != true => Some(Ok(StopReason::EndTurn)),
        "error_max_turns" => Some(Ok(StopReason::MaxTurnRequests)),
        "error_during_execution" if cancelled => Some(Ok(StopReason::Cancelled)),
        _ if subtype.starts_with("error") || result["is_error"] == true => Some(Err(
            acp::Error::new(INTERNAL_ERROR, failure(subtype, result)),
        )),
        _ => None,
    }
}

/// The subtype of a failed `result` with its text: its `result` field when there is one, else its `errors`.
fn failure(subtype: &str, result: &Value) -> String {
    let text = result["result"].as_str().map_or_else(
        || {
            let errors = result["errors"].as_array().into_iter().flatten();
            errors
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join("; ")
        },
        str::to_owned,
    );
    let said = format!("`claude` ended the turn with `{subtype}`");
    if text.is_empty() {
        said
    } else {
        format!("{said}: {text}")
    }
}

/// The session's running cost, passed on as `claude` gives it.
pub(super) fn cost(result: &Value) -> Option<Cost> {
    let amount = result["total_cost_usd"].as_f64()?;
    Some(Cost::new(amount, "USD"))
}

/// The tokens of the turn. `claude` counts the cached input apart, and the thinking within the output.
pub(super) fn usage(result: &Value) -> Option<Usage> {
    let usage = &result["usage"];
    let input = usage["input_tokens"].as_u64()?;
    let output = usage["output_tokens"].as_u64()?;
    let read = usage["cache_read_input_tokens"].as_u64();
    let written = usage["cache_creation_input_tokens"].as_u64();
    let total = [read, written]
        .into_iter()
        .flatten()
        .fold(input.saturating_add(output), u64::saturating_add);
    Some(
        Usage::new(total, input, output)
            .cached_read_tokens(read)
            .cached_write_tokens(written)
            .thought_tokens(usage["output_tokens_details"]["thinking_tokens"].as_u64()),
    )
}
