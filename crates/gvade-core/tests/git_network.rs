//! Environment of fetch and push, and their authentication failures.
#![cfg_attr(not(unix), allow(dead_code, unused_imports))]

use std::ffi::OsStr;
use std::path::Path;
use std::process::Command;

use gvade_core::git::GitCli;
use gvade_core::git::network::{auth_failure, network_env};
use gvade_core::job::JobResult;

fn git(dir: &Path, args: &[&str]) {
    let status = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .status()
        .unwrap();
    assert!(status.success(), "git {args:?}");
}

fn variable<'a>(command: &'a Command, name: &str) -> Option<&'a OsStr> {
    command
        .get_envs()
        .find(|(key, _)| *key == name)
        .and_then(|(_, value)| value)
}

#[test]
fn batch_ssh_only_when_the_person_chose_no_ssh() {
    let ssh = ("GIT_SSH_COMMAND", "ssh -o BatchMode=yes");
    assert!(network_env(None, None, false).contains(&ssh));
    for env in [
        network_env(Some(OsStr::new("mine")), None, false),
        network_env(None, Some(OsStr::new("plink")), false),
        network_env(None, None, true),
    ] {
        assert!(env.iter().all(|(name, _)| *name != "GIT_SSH_COMMAND"));
        assert!(env.contains(&("GIT_TERMINAL_PROMPT", "0")));
    }
}

#[test]
fn an_empty_git_ssh_is_no_choice() {
    let env = network_env(None, Some(OsStr::new("")), false);
    assert!(env.iter().any(|(name, _)| *name == "GIT_SSH_COMMAND"));
}

#[test]
fn the_command_never_prompts_and_keeps_a_configured_ssh() {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q"]);
    git(dir.path(), &["config", "core.sshCommand", "mine"]);
    let command = GitCli::default()
        .network_command(dir.path(), &["fetch", "origin"])
        .unwrap();
    assert_eq!(
        variable(&command, "GIT_TERMINAL_PROMPT"),
        Some(OsStr::new("0"))
    );
    assert_eq!(variable(&command, "GIT_SSH_COMMAND"), None);
    // The query-only settings would stop every transport.
    assert_eq!(variable(&command, "GIT_ALLOW_PROTOCOL"), None);
    let args: Vec<_> = command.get_args().collect();
    // `core.fsmonitor` is forced off: a config file the tree holds can name a program there.
    assert_eq!(args[..2], ["-c", "core.fsmonitor=false"]);
    assert_eq!(args[4..], ["fetch", "origin"]);
    // Redirecting variables are cleared.
    assert!(
        command
            .get_envs()
            .any(|(name, value)| name == "GIT_DIR" && value.is_none())
    );
}

fn result(line: &str) -> JobResult {
    JobResult {
        status: None,
        cancelled: false,
        last_lines: vec!["noise".to_owned(), line.to_owned()],
    }
}

#[test]
fn authentication_failures_say_to_log_in() {
    for line in [
        "fatal: Authentication failed for 'https://github.com/a/b.git/'",
        "fatal: could not read Username for 'https://github.com': terminal prompts disabled",
        "fatal: could not read Password for 'https://a@example.com': terminal prompts disabled",
        "git@github.com: Permission denied (publickey).",
        "git@host: Permission denied (publickey,password).",
    ] {
        let error = auth_failure(&result(line)).expect(line);
        assert_eq!(error.line, line);
        assert!(error.to_string().contains("run `gh auth login`"));
    }
}

#[test]
fn other_failures_and_cancelled_jobs_are_not_authentication_failures() {
    for line in [
        "fatal: unable to access 'x': Could not resolve host: github.com",
        "error: cannot open '.git/FETCH_HEAD': Permission denied",
    ] {
        assert_eq!(auth_failure(&result(line)), None, "{line}");
    }
    let mut cancelled = result("fatal: Authentication failed");
    cancelled.cancelled = true;
    assert_eq!(auth_failure(&cancelled), None);
}

/// Against the real git, with a stand-in for ssh that refuses the key.
#[cfg(unix)]
#[test]
fn a_real_fetch_refused_by_ssh_is_an_authentication_failure() {
    use gvade_core::job::Jobs;

    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q"]);
    git(
        dir.path(),
        &[
            "config",
            "core.sshCommand",
            "echo 'git@host: Permission denied (publickey).' >&2; exit 255; :",
        ],
    );
    git(dir.path(), &["remote", "add", "origin", "git@host:a/b.git"]);
    let mut command = GitCli::default()
        .network_command(dir.path(), &["fetch", "origin"])
        .unwrap();
    // The test's own environment must not replace the stand-in.
    command.env_remove("GIT_SSH_COMMAND");
    let result = Jobs::new()
        .start(dir.path(), "fetch", command, |_| {})
        .unwrap()
        .wait();
    assert!(auth_failure(&result).is_some(), "{result:?}");
}
