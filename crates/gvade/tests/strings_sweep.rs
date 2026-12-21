//! The wording of the 0.2 text sweep (T48).
use gvade::lang::{self, Lang};
use gvade::sessions::StartError;
use gvade::strings;
use gvade_core::agent::AgentError;
use std::sync::Mutex;

/// The language is the process's: one test at a time changes it.
static LANGUAGE: Mutex<()> = Mutex::new(());

fn in_each(en: impl Fn(), es: impl Fn()) {
    let _held = LANGUAGE.lock().unwrap_or_else(|error| error.into_inner());
    lang::set(Lang::En);
    en();
    lang::set(Lang::Es);
    es();
    lang::set(Lang::En);
}

#[test]
fn one_entry_or_line_is_singular() {
    in_each(
        || {
            assert_eq!(strings::history_trimmed(1), "1 older entry dropped");
            assert_eq!(
                strings::history_lines_skipped(1),
                "1 line could not be read"
            );
        },
        || {
            assert_eq!(strings::history_trimmed(1), "1 entrada anterior descartada");
            assert_eq!(strings::history_lines_skipped(1), "No se pudo leer 1 línea");
        },
    );
}

#[test]
fn a_small_cost_is_not_zero_and_the_unit_is_tidied() {
    assert_eq!(strings::session_cost(Some((0.0042, "usd"))), "0.0042 USD");
    assert_eq!(
        strings::session_cost(Some((0.000_001, "USD"))),
        "<0.0001 USD"
    );
    assert_eq!(strings::session_cost(Some((0.0, "USD"))), "0.00 USD");
    assert_eq!(
        strings::session_cost(Some((1.5, " credits "))),
        "1.50 credits"
    );
}

#[test]
fn the_cleanup_texts_say_only_what_is_known() {
    let _held = LANGUAGE.lock().unwrap_or_else(|error| error.into_inner());
    lang::set(Lang::En);
    let stale = strings::cleanup_stale(std::path::Path::new("/w"), 7);
    assert!(
        stale.ends_with("no gvade with that pid is seen running here"),
        "{stale}"
    );
    let confirm = strings::cleanup_confirm("s1", &[]);
    assert!(
        confirm.contains("when it is not the branch tip"),
        "{confirm}"
    );
    assert!(confirm.contains("s1-2-wip and s1-2-head"), "{confirm}");
}

#[test]
fn an_agent_error_is_read_as_a_sentence() {
    let error = StartError::Agent(AgentError::TurnInProgress);
    in_each(
        || {
            assert_eq!(
                error.to_string(),
                "the agent did not start: a turn is still in progress"
            )
        },
        || {
            assert_eq!(
                error.to_string(),
                "el agente no arrancó: a turn is still in progress"
            )
        },
    );
    let prompt = strings::prompt_not_sent(&AgentError::NotStarted);
    assert!(
        prompt.ends_with("the agent has no session yet: start one first"),
        "{prompt}"
    );
}
