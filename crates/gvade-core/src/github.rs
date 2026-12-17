//! GitHub through the person's `gh` as a child process (ADR 0008): the runner and its typed errors, the repo of the
//! `origin` remote, and the redaction that keeps a token out of anything stored or shown.

/// CI status of the last pushed commit (Q-316).
pub mod ci;
/// Creating a pull request: prefill, refusals, guards (Q-312 to Q-315).
pub mod create;
/// Who is signed in, and signing in through the browser.
pub mod login;
/// Reading pull requests: list, one, and the branch's (Q-310, Q-322).
pub mod pulls;
/// The repo of the `origin` remote, on github.com only (Q-308).
pub mod repo;
/// Running `gh` off the UI thread, with a limit and a cancel, and reading its failures.
pub mod run;

use std::sync::OnceLock;

use regex::Regex;

pub use ci::{CiCheck, CiScript, CiStatus, CiVerdict, ci_status};
pub use login::{Account, AuthStatus, LoginError, TokenSource, auth_status, login_web};
pub use repo::{OriginError, Repo, parse_remote_url, repo_from_origin};
pub use run::{Cancel, Gh, GhError, GhOutput};

/// `text` with every GitHub token replaced by `***`: `gh[pousr]_…` and `github_pat_…`.
pub fn redact(text: &str) -> String {
    static TOKEN: OnceLock<Regex> = OnceLock::new();
    let token = TOKEN.get_or_init(|| {
        Regex::new(r"gh[pousr]_[A-Za-z0-9]+|github_pat_[A-Za-z0-9_]+").expect("a valid pattern")
    });
    token.replace_all(text, "***").into_owned()
}
