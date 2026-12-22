//! Domain core of Galivelop ADE. It has no UI dependency and is tested without a display.

/// Driving an agent session through one model, ACP v1 (ADR 0001).
pub mod agent;

/// The approval rules of a workspace, in Claude Code's syntax, and how an agent's request is read against them.
pub mod approval;

/// What an agent session changed in its worktree: uncommitted hunks and session commits (T9).
pub mod changes;

/// Committing what is accepted in a session's worktree, with its prefilled message (T9).
pub mod commit;

/// Reading a file of a workspace for the read-only view.
pub mod content;

/// WCAG contrast ratios between brand colours.
pub mod contrast;

/// Git through the `git` binary.
pub mod git;

/// GitHub through the person's `gh`, never through an HTTP client of our own (ADR 0008, T12).
pub mod github;

/// Who holds the GPU, as `gvrun status --json` reports it (T18).
pub mod gpu;

/// The health of the local model servers, Ollama and `llama-server` (T20).
pub mod providers;

/// Answering a question of a repo's workflow questions file.
pub mod questions;

/// Finding the bash and python the workflow's scripts run under.
pub mod interpreters;

/// Running one Git job per workspace as a child process whose group can be cancelled.
pub mod job;

/// API keys in the system keyring, or a warned `0600` file where there is none (T13).
pub mod secrets;

/// Listing the repositories of a repos folder.
pub mod repos;

/// Creating an agent session: its name, branch, worktree and preparation.
pub mod session;

/// The app state file: recent list, repos folders and open workspaces.
pub mod state;

/// Writing the state file from its own thread (T44).
pub mod state_writer;

/// Brand tokens generated from `design/tokens.json` by `tools/tokens.py`; rustfmt leaves the file alone.
#[rustfmt::skip]
pub mod tokens;

/// The shell of the terminal panel and the command that starts it in a place (T10).
pub mod terminal;

/// How long ago a commit was, as a unit and a count.
pub mod time;

/// The file tree of a workspace and its keyboard moves.
pub mod tree;

/// Reading the `gdev.event/1` trace of a local model task (T19).
pub mod traces;

/// The trust gate: the repo files each agent loads, their hashes, and what the person trusted.
pub mod trust;

/// The sections of the welcome screen and its filter.
pub mod welcome;

/// The workflow card: the task, next step, questions and pending count read from a repo's workflow files.
pub mod workflow;

/// Opening a working tree as a workspace.
pub mod workspace;

/// The product name shown in the window title and the headline.
pub fn app_name() -> &'static str {
    "Galivelop ADE"
}

/// The version of this build, as set in the workspace manifest.
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// The one-line banner the UI shows: name and version.
pub fn banner() -> String {
    format!("{} {}", app_name(), version())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tokens::{CLARO, OSCURO, Rgba};

    #[test]
    fn tokens_keep_known_values_from_the_sheet() {
        // brand: allowed, the test pins a value of the generated sheet
        assert_eq!(OSCURO.fondo, Rgba::new(0x0d, 0x17, 0x1e, 0xff));
        // brand: allowed, the test pins a value of the generated sheet
        assert_eq!(CLARO.fondo, Rgba::new(0xfb, 0xfc, 0xfd, 0xff));
        // brand: allowed, the test pins a value of the generated sheet
        assert_eq!(CLARO.terminal.cursor, Rgba::new(0x6c, 0x5c, 0xe7, 0xff));
        // brand: allowed, the test pins a value of the generated sheet
        assert_eq!(OSCURO.sombra.color, Rgba::new(0, 0, 0, 0xb3));
        assert_eq!(OSCURO.sombra.blur, 32.0);
        // brand: allowed, the test pins a value of the generated sheet
        assert_eq!(OSCURO.terminal.ansi[8], Rgba::new(0x8f, 0xb0, 0x9e, 0xff));
        assert_eq!(crate::tokens::CHAFLAN, 14.0);
        assert_eq!(crate::tokens::LETRA_106, 17.0);
        assert_eq!(crate::tokens::FUENTE_DATOS[1], "JetBrains Mono");
    }

    #[test]
    fn app_name_is_the_product_name() {
        assert_eq!(app_name(), "Galivelop ADE");
    }

    #[test]
    fn banner_joins_name_and_version() {
        let banner = banner();
        assert!(banner.starts_with("Galivelop ADE "));
        assert!(banner.ends_with(version()));
        assert!(!version().is_empty());
    }
}
