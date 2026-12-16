//! The `gh` runner against a fake `gh`: this binary run again. Its mode is the variable `GVADE_FAKE_CHILD`, which the
//! runner's extra environment sets; `FAKE_STDOUT`, `FAKE_STDERR` and `FAKE_EXIT` script the `script` mode.

#[allow(dead_code)]
mod harness;

use std::env;
use std::io::Write;
use std::process;
use std::thread;
use std::time::{Duration, Instant};

use gvade_core::github::{Cancel, Gh, GhError, Repo, redact};

fn fake_gh(mode: &str) {
    let var = |name: &str| env::var(name).unwrap_or_default();
    match mode {
        "script" => {
            print!("{}", var("FAKE_STDOUT"));
            eprint!("{}", var("FAKE_STDERR"));
            let _ = std::io::stdout().flush();
            process::exit(var("FAKE_EXIT").parse().unwrap_or(0));
        }
        "env" => {
            for name in [
                "GH_PROMPT_DISABLED",
                "NO_COLOR",
                "CLICOLOR",
                "GH_NO_UPDATE_NOTIFIER",
                "GH_HOST",
            ] {
                println!("{name}={}", var(name));
            }
        }
        "args" => println!("{}", env::args().skip(1).collect::<Vec<_>>().join("|")),
        "stdin" => {
            let mut text = String::new();
            let _ = std::io::stdin().read_line(&mut text);
            println!("stdin={}", text.len());
        }
        "sleep" => thread::sleep(Duration::from_secs(60)),
        _ => process::exit(99),
    }
}

fn gh(mode: &str) -> Gh {
    let program = env::current_exe().unwrap();
    Gh::with_program(program).with_env("GVADE_FAKE_CHILD", mode)
}

fn script(stdout: &str, stderr: &str, exit: i32) -> Gh {
    gh("script")
        .with_env("FAKE_STDOUT", stdout)
        .with_env("FAKE_STDERR", stderr)
        .with_env("FAKE_EXIT", exit.to_string())
}

fn failure(stderr: &str, exit: i32) -> GhError {
    script("", stderr, exit)
        .run(None, &["pr", "list"], &Cancel::new())
        .unwrap_err()
}

fn success_is_its_stdout() {
    let out = script("[1,2]\n", "", 0)
        .run(None, &["x"], &Cancel::new())
        .unwrap();
    assert_eq!(out.stdout, "[1,2]\n");
}

fn each_failure_has_its_type() {
    assert_eq!(
        failure(
            "To get started with GitHub CLI, please run:  gh auth login",
            4
        ),
        GhError::NotSignedIn
    );
    assert_eq!(failure("anything", 4), GhError::NotSignedIn);
    assert_eq!(
        failure("HTTP 401: Bad credentials", 1),
        GhError::NotSignedIn
    );
    assert_eq!(
        failure(
            "GraphQL: Could not resolve to a Repository with the name 'a/b'.",
            1
        ),
        GhError::NoPermissionOrNotFound
    );
    assert_eq!(
        failure("HTTP 404: Not Found", 1),
        GhError::NoPermissionOrNotFound
    );
    assert_eq!(
        failure("HTTP 403: Resource not accessible by integration", 1),
        GhError::NoPermissionOrNotFound
    );
    assert_eq!(
        failure("HTTP 403: API rate limit exceeded for user", 1),
        GhError::RateLimited
    );
    assert_eq!(
        failure("HTTP 429: Too Many Requests", 1),
        GhError::RateLimited
    );
    assert_eq!(
        failure("error connecting to api.github.com", 1),
        GhError::NoNetwork
    );
    assert_eq!(
        failure("dial tcp: lookup api.github.com: no such host", 1),
        GhError::NoNetwork
    );
    assert_eq!(
        failure("unknown flag: --json", 1),
        GhError::TooOld("--json".into())
    );
    assert_eq!(
        failure("Unknown JSON field: \"statusCheckRollup\"", 1),
        GhError::TooOld("statusCheckRollup".into())
    );
    assert_eq!(
        failure("unknown shorthand flag: 'z' in -z", 1),
        GhError::TooOld("z".into())
    );
}

fn another_failure_keeps_the_last_lines() {
    let text: String = (1..=9).map(|n| format!("line {n}\n")).collect();
    let GhError::Other(lines) = failure(&text, 1) else {
        panic!("not Other")
    };
    assert_eq!(lines, ["line 5", "line 6", "line 7", "line 8", "line 9"]);
}

fn a_missing_gh_is_not_installed() {
    let none = Gh::find_in(std::ffi::OsStr::new("/nonexistent-gvade-dir")).unwrap_err();
    assert_eq!(none, GhError::NotInstalled);
    let gone = Gh::with_program("/nonexistent-gvade-dir/gh").run(None, &["x"], &Cancel::new());
    assert_eq!(gone.unwrap_err(), GhError::NotInstalled);
}

fn the_environment_is_fixed() {
    let out = gh("env")
        .with_env("CLICOLOR", "1")
        .run(None, &["x"], &Cancel::new())
        .unwrap();
    // The fixed variables come before the extra ones, so only the others are asserted exactly.
    assert!(
        out.stdout.contains("GH_PROMPT_DISABLED=1\n"),
        "{}",
        out.stdout
    );
    assert!(out.stdout.contains("NO_COLOR=1\n"));
    assert!(out.stdout.contains("GH_NO_UPDATE_NOTIFIER=1\n"));
    let out = gh("env").run(None, &["x"], &Cancel::new()).unwrap();
    assert!(out.stdout.contains("CLICOLOR=0\n"), "{}", out.stdout);
}

fn the_host_is_always_github_com() {
    // An extra variable stands in for a person's own `GH_HOST`: it must not win either.
    let out = gh("env")
        .with_env("GH_HOST", "ghe.example.org")
        .run(None, &["x"], &Cancel::new())
        .unwrap();
    assert!(
        out.stdout.contains("GH_HOST=github.com\n"),
        "{}",
        out.stdout
    );
}

fn the_repo_is_passed_explicitly_and_stdin_is_empty() {
    let repo = Repo {
        owner: "o".into(),
        name: "r".into(),
    };
    let out = gh("args")
        .run(Some(&repo), &["pr", "list"], &Cancel::new())
        .unwrap();
    assert_eq!(out.stdout.trim(), "pr|list|-R|o/r");
    let out = gh("stdin").run(None, &["x"], &Cancel::new()).unwrap();
    assert_eq!(out.stdout.trim(), "stdin=0");
}

fn a_call_over_its_limit_is_killed() {
    let started = Instant::now();
    let result =
        gh("sleep")
            .with_timeout(Duration::from_millis(300))
            .run(None, &["x"], &Cancel::new());
    assert_eq!(result.unwrap_err(), GhError::TimedOut);
    assert!(started.elapsed() < Duration::from_secs(20));
}

fn a_cancelled_call_ends() {
    let cancel = Cancel::new();
    let (tx, rx) = std::sync::mpsc::channel();
    let token = gh("sleep").start(None, vec!["x".into()], move |result| {
        tx.send(result).unwrap()
    });
    thread::sleep(Duration::from_millis(200));
    token.cancel();
    let result = rx
        .recv_timeout(Duration::from_secs(20))
        .expect("the call ends");
    assert_eq!(result.unwrap_err(), GhError::Cancelled);
    drop(cancel);
}

fn a_token_never_comes_out() {
    let token = &format!("{}_abcdefghij0123456789", "ghp");
    let pat = &format!("{}_11ABC_def456", "github_pat");
    for other in ["gho_x1", "ghu_x1", "ghs_x1", "ghr_x1"] {
        assert_eq!(redact(other), "***");
    }
    assert_eq!(redact(&format!("a {token} b {pat}")), "a *** b ***");
    // In a failure, its text and its Display.
    let error = failure(&format!("something broke with {token}\n{pat}"), 1);
    let shown = format!("{error} {error:?}");
    assert!(
        !shown.contains(token) && !shown.contains("11ABC"),
        "{shown}"
    );
    assert!(shown.contains("***"));
    // In an unknown flag.
    let error = failure(&format!("unknown flag: {token}"), 1);
    assert!(!format!("{error:?}").contains(token));
    // In what a successful call wrote.
    let out = script(&format!("{{\"t\":\"{token}\"}}"), "", 0)
        .run(None, &["x"], &Cancel::new())
        .unwrap();
    assert!(!out.stdout.contains(token));
}

fn token_arguments_are_refused_and_nothing_runs() {
    for args in [
        vec!["auth", "token"],
        vec!["auth", "token", "--hostname", "github.com"],
        vec!["auth", "status", "--show-token"],
        vec!["auth", "status", "-t"],
        vec!["auth", "status", "-ht", "github.com"],
        vec!["x", "--show-token"],
    ] {
        // A program that does not exist: refusing happens before it is looked for.
        let result = Gh::with_program("/nonexistent-gvade-dir/gh").run(None, &args, &Cancel::new());
        assert!(
            matches!(result, Err(GhError::Refused(_))),
            "{args:?}: {result:?}"
        );
    }
    // Other `auth` calls and a `t` inside a value go through.
    let ok = gh("args").run(
        None,
        &["auth", "status", "--hostname", "github.com"],
        &Cancel::new(),
    );
    assert!(ok.is_ok(), "{ok:?}");
}

fn main() {
    harness::main(
        fake_gh,
        tests![
            success_is_its_stdout,
            each_failure_has_its_type,
            another_failure_keeps_the_last_lines,
            a_missing_gh_is_not_installed,
            the_environment_is_fixed,
            the_host_is_always_github_com,
            the_repo_is_passed_explicitly_and_stdin_is_empty,
            a_call_over_its_limit_is_killed,
            a_cancelled_call_ends,
            a_token_never_comes_out,
            token_arguments_are_refused_and_nothing_runs,
        ],
    );
}
