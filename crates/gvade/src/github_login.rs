//! The login dialog's state (T12 B2, Q-307, Q-319): one `gh auth login --web` at a time, run off the UI thread by
//! `gvade_core::github::login::login_web`. The one-time code is handed over by a slot the job fills as `gh` prints
//! it and the app's tick reads; Cancel ends the child. No token is ever read or shown: only the code, which is not
//! one, and the words `gh` failed with.

use std::sync::{Arc, Mutex};

use gvade_core::github::login::{LoginError, login_web};
use gvade_core::github::{Cancel, Gh, GhError};

/// Where the person types the code.
pub const DEVICE_URL: &str = "https://github.com/login/device";
/// Where `gh` is installed from.
pub const INSTALL_URL: &str = "https://cli.github.com/";

/// How far a login got.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Phase {
    /// `gh` was started; it has not printed its code yet.
    Waiting,
    /// The code to type at [`DEVICE_URL`]; the login waits for the browser.
    Code(String),
    /// Signed in, and git set up with it when it was asked for.
    Signed,
    /// Signed in, but `gh auth setup-git` failed, with this reason.
    SignedNoGit(String),
    /// The login failed, with this reason.
    Failed(String),
}

/// A login that runs or ended.
#[derive(Debug)]
pub struct Login {
    pub ticket: u64,
    pub phase: Phase,
    /// `gh auth setup-git` follows a success.
    pub git_option: bool,
    cancel: Cancel,
    code: Arc<Mutex<Option<String>>>,
}

impl Login {
    /// Starts a login: the state and the job that runs it.
    pub fn start(ticket: u64, git_option: bool, gh: Option<Gh>) -> (Self, LoginJob) {
        let cancel = Cancel::new();
        let code = Arc::new(Mutex::new(None));
        let login = Self {
            ticket,
            phase: Phase::Waiting,
            git_option,
            cancel: cancel.clone(),
            code: code.clone(),
        };
        let job = LoginJob {
            ticket,
            git_option,
            gh,
            cancel,
            code,
        };
        (login, job)
    }

    /// The child is still running.
    pub fn running(&self) -> bool {
        matches!(self.phase, Phase::Waiting | Phase::Code(_))
    }

    /// Ends the child, if it runs. Its answer is dropped by the model.
    pub fn cancel(&self) {
        self.cancel.cancel();
    }

    /// The job printed its code and the state does not hold it yet.
    pub fn code_ready(&self) -> bool {
        self.phase == Phase::Waiting && self.code.lock().is_ok_and(|code| code.is_some())
    }

    /// Takes in the code the job printed. Returns whether the phase changed.
    pub fn poll(&mut self) -> bool {
        if self.phase != Phase::Waiting {
            return false;
        }
        let Some(code) = self.code.lock().ok().and_then(|code| code.clone()) else {
            return false;
        };
        self.phase = Phase::Code(code);
        true
    }

    /// Takes in how the job ended. Returns whether the person is signed in now.
    pub fn finish(&mut self, result: Result<(), LoginError>) -> bool {
        let (phase, signed) = match result {
            Ok(()) => (Phase::Signed, true),
            Err(LoginError::SetupGit(error)) => (Phase::SignedNoGit(error.to_string()), true),
            Err(LoginError::Login(GhError::TimedOut)) => {
                (Phase::Failed("the 10 minutes ran out".to_owned()), false)
            }
            Err(error) => (Phase::Failed(error.to_string()), false),
        };
        self.phase = phase;
        signed
    }
}

/// The login to run off the UI thread.
#[derive(Debug)]
pub struct LoginJob {
    ticket: u64,
    git_option: bool,
    gh: Option<Gh>,
    cancel: Cancel,
    code: Arc<Mutex<Option<String>>>,
}

impl LoginJob {
    /// Blocks until the login ends, is cancelled or runs out of time.
    pub fn run(self) -> (u64, Result<(), LoginError>) {
        let gh = match self.gh {
            Some(gh) => gh,
            None => match Gh::find() {
                Ok(gh) => gh,
                Err(error) => return (self.ticket, Err(LoginError::Login(error))),
            },
        };
        let slot = self.code;
        let result = login_web(&gh, self.git_option, &self.cancel, &mut |code| {
            if let Ok(mut held) = slot.lock() {
                *held = Some(code.to_owned());
            }
        });
        (self.ticket, result)
    }
}

/// The GitHub dialog: what the workspace's GitHub state says and, where it applies, the login.
#[derive(Debug)]
pub struct Dialog {
    /// "Use this login for git push and fetch too", ticked or not; ticked when the dialog opens (Q-319).
    pub git_option: bool,
    pub login: Option<Login>,
}

impl Default for Dialog {
    fn default() -> Self {
        Self {
            git_option: true,
            login: None,
        }
    }
}

impl Dialog {
    /// Whether the dialog offers "Sign in" (and the git option): no login runs, and nobody is signed in, neither as
    /// GitHub was last read (`signed_in`) nor by the login that just ended.
    pub fn offers_sign_in(&self, signed_in: bool) -> bool {
        let login = self.login.as_ref();
        !signed_in
            && !login.is_some_and(Login::running)
            && !login
                .is_some_and(|login| matches!(login.phase, Phase::Signed | Phase::SignedNoGit(_)))
    }
}
