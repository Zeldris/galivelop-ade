//! T8 done-when 4 (Q-208): the `PreToolUse` hooks of a workspace's `.claude/settings.json` run on an ACP agent's
//! mapped request as Claude runs them, with scratch hook commands in a temporary workspace.
#![cfg_attr(not(unix), allow(dead_code, unused_imports))]

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use gvade_core::approval::{
    GuardDecision, GuardNotice, GuardOutcome, GuardResult, Guards, Mapped, ToolCall, Verdict,
    tool_input,
};
use gvade_core::trust::{Gate, TrustStore};
use serde_json::{Value, json};

struct Setup {
    _dir: tempfile::TempDir,
    root: PathBuf,
    worktree: PathBuf,
}

fn setup() -> Setup {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("repo");
    let worktree = dir.path().join("worktree");
    fs::create_dir_all(&root).unwrap();
    fs::create_dir_all(&worktree).unwrap();
    Setup {
        _dir: dir,
        root,
        worktree,
    }
}

/// Writes `PreToolUse` entries of `(matcher, command, timeout)` into the root's settings.
fn hooks(setup: &Setup, entries: &[(&str, &str, Option<u64>)]) {
    let entries: Vec<Value> = entries
        .iter()
        .map(|(matcher, command, timeout)| {
            let mut hook = json!({"type": "command", "command": command});
            if let Some(timeout) = timeout {
                hook["timeout"] = json!(timeout);
            }
            json!({"matcher": matcher, "hooks": [hook]})
        })
        .collect();
    write_settings(setup, &json!({"hooks": {"PreToolUse": entries}}));
}

fn write_settings(setup: &Setup, value: &Value) {
    let path = setup.root.join(".claude/settings.json");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, serde_json::to_vec(value).unwrap()).unwrap();
}

fn bash(command: &str) -> Mapped {
    Mapped::Calls(vec![ToolCall::Bash {
        command: command.to_owned(),
    }])
}

fn run(setup: &Setup, mapped: &Mapped) -> GuardOutcome {
    Guards::load_untrusted(&setup.root).run(&setup.worktree, "session-1", mapped)
}

const CLEAR: GuardResult = GuardResult::NoObjection { hook_errors: 0 };

fn decided(outcome: &GuardOutcome) -> GuardDecision {
    match outcome.result() {
        GuardResult::Decided(decision) => decision.clone(),
        other => panic!("no decision: {other:?}"),
    }
}

fn marker(setup: &Setup, name: &str) -> bool {
    setup.worktree.join(name).exists()
}

#[test]
fn matcher_picks_the_hooks_for_the_tool() {
    let setup = setup();
    hooks(
        &setup,
        &[
            ("Bash", "touch exact", None),
            ("Edit|Write", "touch edits", None),
            ("Ba.*", "touch regex", None),
            ("", "touch empty", None),
            ("*", "touch star", None),
            ("Bas", "touch prefix", None),
        ],
    );
    let outcome = run(&setup, &bash("ls"));
    assert_eq!(outcome.result(), CLEAR);
    for name in ["exact", "regex", "empty", "star"] {
        assert!(marker(&setup, name), "{name} should have run");
    }
    for name in ["edits", "prefix"] {
        assert!(!marker(&setup, name), "{name} should not have run");
    }
}

#[test]
fn exit_2_denies_with_stderr_and_the_script_name() {
    let setup = setup();
    let script = setup.root.join(".claude/hooks/careful.sh");
    fs::create_dir_all(script.parent().unwrap()).unwrap();
    fs::write(&script, "echo 'no rm here' >&2\nexit 2\n").unwrap();
    let command = format!("bash '{}'", script.to_string_lossy().replace('\\', "/"));
    hooks(&setup, &[("Bash", &command, None)]);
    let decision = decided(&run(&setup, &bash("rm -rf x")));
    assert_eq!(decision.verdict, Verdict::Deny);
    assert_eq!(decision.guard, "careful.sh");
    assert_eq!(decision.message, "no rm here");
    assert_eq!(decision.command, command);
}

#[test]
fn exit_0_json_gives_allow_deny_or_ask_with_its_reason() {
    for (word, verdict) in [
        ("allow", Verdict::Allow),
        ("deny", Verdict::Deny),
        ("ask", Verdict::Ask),
    ] {
        let setup = setup();
        let output = json!({"hookSpecificOutput": {
            "hookEventName": "PreToolUse",
            "permissionDecision": word,
            "permissionDecisionReason": format!("said {word}"),
        }});
        let command = format!("echo '{output}'");
        hooks(&setup, &[("Bash", &command, None)]);
        let outcome = run(&setup, &bash("ls"));
        let decision = decided(&outcome);
        assert_eq!(decision.verdict, verdict);
        assert_eq!(decision.message, format!("said {word}"));
        assert!(outcome.notices().is_empty());
    }
}

#[test]
fn exit_0_with_garbage_or_empty_stdout_decides_nothing() {
    let setup = setup();
    hooks(
        &setup,
        &[
            ("Bash", "echo 'not json {'", None),
            ("Bash", "true", None),
            ("Bash", r#"echo '{"other": 1}'"#, None),
        ],
    );
    assert_eq!(run(&setup, &bash("ls")).result(), CLEAR);
}

#[test]
fn another_exit_code_is_a_notice_not_a_decision() {
    let setup = setup();
    hooks(&setup, &[("Bash", "echo broke >&2; exit 3", None)]);
    let outcome = run(&setup, &bash("ls"));
    assert_eq!(
        outcome.result(),
        GuardResult::NoObjection { hook_errors: 1 }
    );
    assert_eq!(
        outcome.notices(),
        [GuardNotice::Failed {
            guard: "echo".to_owned(),
            code: Some(3),
            stderr: "broke".to_owned(),
        }]
    );
}

#[test]
fn a_hook_past_its_timeout_is_killed_with_a_notice() {
    let setup = setup();
    hooks(&setup, &[("Bash", "sleep 5", Some(1))]);
    let started = Instant::now();
    let outcome = run(&setup, &bash("ls"));
    assert!(
        started.elapsed() < Duration::from_secs(4),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(
        outcome.result(),
        GuardResult::NoObjection { hook_errors: 1 }
    );
    assert_eq!(
        outcome.notices(),
        [GuardNotice::TimedOut {
            guard: "sleep".to_owned(),
            seconds: 1,
        }]
    );
}

#[test]
fn a_background_child_holding_the_pipes_ends_at_the_timeout() {
    let setup = setup();
    hooks(&setup, &[("Bash", "sleep 5 & exit 0", Some(1))]);
    let started = Instant::now();
    let outcome = run(&setup, &bash("ls"));
    assert!(
        started.elapsed() < Duration::from_secs(4),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(
        outcome.notices(),
        [GuardNotice::TimedOut {
            guard: "sleep".to_owned(),
            seconds: 1,
        }]
    );
}

#[test]
fn a_timeout_kills_the_hooks_whole_process_group() {
    let setup = setup();
    // The subshell outlives a kill of `bash` alone and would touch the marker at 2 s.
    hooks(
        &setup,
        &[("Bash", "(sleep 2; touch survived); sleep 5; true", Some(1))],
    );
    let started = Instant::now();
    let outcome = run(&setup, &bash("ls"));
    assert!(
        started.elapsed() < Duration::from_secs(4),
        "{:?}",
        started.elapsed()
    );
    assert!(matches!(
        outcome.notices(),
        [GuardNotice::TimedOut { seconds: 1, .. }]
    ));
    std::thread::sleep(Duration::from_secs(4).saturating_sub(started.elapsed()));
    assert!(
        !marker(&setup, "survived"),
        "a process of the hook outlived its timeout"
    );
}

#[test]
fn the_hook_reads_claudes_json_in_the_worktree() {
    let setup = setup();
    hooks(
        &setup,
        &[(
            "Edit",
            r#"cat > stdin.json; printf '%s' "$CLAUDE_PROJECT_DIR" > project.txt; pwd -P > cwd.txt"#,
            None,
        )],
    );
    let file = setup.worktree.join("src/main.rs");
    let call = ToolCall::Edit {
        file_path: Some(file.clone()),
    };
    run(&setup, &Mapped::Calls(vec![call.clone()]));
    let stdin: Value =
        serde_json::from_slice(&fs::read(setup.worktree.join("stdin.json")).unwrap()).unwrap();
    assert_eq!(
        stdin,
        json!({
            "session_id": "session-1",
            "cwd": setup.worktree.to_string_lossy(),
            "hook_event_name": "PreToolUse",
            "tool_name": "Edit",
            "tool_input": {"file_path": file.to_string_lossy()},
        })
    );
    assert_eq!(stdin["tool_input"], tool_input(&call));
    assert_eq!(
        fs::read_to_string(setup.worktree.join("project.txt")).unwrap(),
        setup.worktree.to_string_lossy()
    );
    #[cfg(unix)]
    assert_eq!(
        std::path::Path::new(
            fs::read_to_string(setup.worktree.join("cwd.txt"))
                .unwrap()
                .trim()
        ),
        fs::canonicalize(&setup.worktree).unwrap()
    );
}

#[test]
fn deny_beats_ask_beats_allow_across_hooks() {
    let setup = setup();
    let say = |word: &str| {
        format!(
            "echo '{}'",
            json!({"hookSpecificOutput": {"permissionDecision": word, "permissionDecisionReason": word}})
        )
    };
    hooks(
        &setup,
        &[
            ("Bash", &say("allow"), None),
            ("Bash", &say("ask"), None),
            ("Bash", "echo stop >&2; exit 2", None),
            ("Bash", &say("allow"), None),
        ],
    );
    let decision = decided(&run(&setup, &bash("ls")));
    assert_eq!(decision.verdict, Verdict::Deny);
    assert_eq!(decision.message, "stop");

    hooks(
        &setup,
        &[("Bash", &say("allow"), None), ("Bash", &say("ask"), None)],
    );
    assert_eq!(decided(&run(&setup, &bash("ls"))).verdict, Verdict::Ask);
}

#[test]
fn no_settings_or_no_hooks_runs_nothing() {
    let setup = setup();
    assert!(Guards::load_untrusted(&setup.root).is_empty());
    assert_eq!(run(&setup, &bash("ls")).result(), CLEAR);
    write_settings(&setup, &json!({"permissions": {"allow": ["Bash(ls)"]}}));
    assert!(Guards::load_untrusted(&setup.root).is_empty());
    assert_eq!(run(&setup, &bash("ls")).result(), CLEAR);
}

#[test]
fn an_unmapped_request_runs_no_guard() {
    let setup = setup();
    hooks(&setup, &[("", "touch ran", None)]);
    for mapped in [Mapped::Unmapped, Mapped::ShellWithoutCommand] {
        assert_eq!(run(&setup, &mapped).result(), CLEAR);
    }
    assert!(!marker(&setup, "ran"));
}

#[test]
fn a_settings_file_changed_since_trusted_runs_no_guard() {
    let setup = setup();
    let store = TrustStore::at(setup.root.parent().unwrap().join("trust.json"));
    hooks(&setup, &[("Bash", "touch first", None)]);
    match store.gate(&setup.root).unwrap() {
        Gate::Ask(shown) => store.record(&shown).unwrap(),
        Gate::Trusted => {}
    }
    let trusted = Guards::load_trusted(&setup.root, &store);
    assert!(trusted.notices().is_empty());
    trusted.run(&setup.worktree, "s", &bash("ls"));
    assert!(marker(&setup, "first"));

    hooks(&setup, &[("Bash", "touch second", None)]);
    let outcome = Guards::load_trusted(&setup.root, &store).run(&setup.worktree, "s", &bash("ls"));
    assert!(!marker(&setup, "second"));
    assert_eq!(outcome.result(), GuardResult::NotChecked);
    assert_eq!(
        outcome.notices(),
        [GuardNotice::NotChecked {
            path: setup.root.join(".claude/settings.json"),
        }]
    );
}

#[test]
fn a_file_not_checked_is_never_no_objection() {
    let setup = setup();
    let store = TrustStore::at(setup.root.parent().unwrap().join("trust.json"));
    hooks(&setup, &[("Bash", "true", None)]);
    // Never trusted: no guard runs, and the caller must ask.
    let outcome = Guards::load_trusted(&setup.root, &store).run(&setup.worktree, "s", &bash("ls"));
    assert_eq!(outcome.result(), GuardResult::NotChecked);
    assert!(matches!(
        outcome.notices(),
        [GuardNotice::NotChecked { .. }]
    ));
    // A settings file that cannot be read gives no guards either.
    let path = setup.root.join(".claude/settings.json");
    fs::write(&path, "{ not json").unwrap();
    let outcome = run(&setup, &bash("ls"));
    assert_eq!(outcome.result(), GuardResult::NotChecked);
    assert!(matches!(outcome.notices(), [GuardNotice::FileSkipped { path: p, .. }] if *p == path));
}

/// Writes `PreToolUse` command hooks for `Bash` into the root's `.claude/settings.local.json` (Q-237).
fn local_hooks(setup: &Setup, commands: &[&str]) {
    let entries: Vec<Value> = commands
        .iter()
        .map(|command| json!({"matcher": "Bash", "hooks": [{"type": "command", "command": command}]}))
        .collect();
    let path = setup.root.join(".claude/settings.local.json");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(
        path,
        serde_json::to_vec(&json!({"hooks": {"PreToolUse": entries}})).unwrap(),
    )
    .unwrap();
}

fn trust(setup: &Setup) -> TrustStore {
    let store = TrustStore::at(setup.root.parent().unwrap().join("trust.json"));
    match store.gate(&setup.root).unwrap() {
        Gate::Ask(shown) => store.record(&shown).unwrap(),
        Gate::Trusted => {}
    }
    store
}

#[test]
fn a_hook_only_in_settings_local_runs() {
    let setup = setup();
    local_hooks(&setup, &["touch local"]);
    let store = trust(&setup);
    let guards = Guards::load_trusted(&setup.root, &store);
    assert!(guards.notices().is_empty(), "{:?}", guards.notices());
    guards.run(&setup.worktree, "s", &bash("ls"));
    assert!(marker(&setup, "local"));
}

#[test]
fn hooks_of_both_files_run_settings_first() {
    let setup = setup();
    hooks(&setup, &[("Bash", "echo repo >> order", None)]);
    local_hooks(&setup, &["echo local >> order"]);
    let store = trust(&setup);
    let outcome = Guards::load_trusted(&setup.root, &store).run(&setup.worktree, "s", &bash("ls"));
    assert_eq!(outcome.result(), CLEAR);
    let order = fs::read_to_string(setup.worktree.join("order")).unwrap();
    assert_eq!(order, "repo\nlocal\n");
}

#[test]
fn a_changed_settings_local_is_not_checked_and_runs_none_of_its_hooks() {
    let setup = setup();
    hooks(&setup, &[("Bash", "touch repo", None)]);
    local_hooks(&setup, &["touch first"]);
    let store = trust(&setup);
    local_hooks(&setup, &["touch second"]);
    let outcome = Guards::load_trusted(&setup.root, &store).run(&setup.worktree, "s", &bash("ls"));
    assert!(marker(&setup, "repo"));
    assert!(!marker(&setup, "second"));
    assert_eq!(outcome.result(), GuardResult::NotChecked);
    assert_eq!(
        outcome.notices(),
        [GuardNotice::NotChecked {
            path: setup.root.join(".claude/settings.local.json"),
        }]
    );
}
