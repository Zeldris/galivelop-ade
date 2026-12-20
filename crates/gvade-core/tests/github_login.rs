//! Login against a fake `gh`: this binary run again, mode `GVADE_FAKE_CHILD=auth`. `FAKE_STATUS` is what `auth
//! status` prints (exit 0), `FAKE_LOGIN` is `ok`, `fail` or `hang`, `FAKE_SETUP` is `ok` or `fail`. Every call
//! appends its arguments to the file `FAKE_LOG`, so the tests see what was run.

#[allow(dead_code)]
mod harness;

use std::env;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use gvade_core::github::login::find_code;
use gvade_core::github::{
    Account, AuthStatus, Cancel, Gh, GhError, LoginError, TokenSource, auth_status, login_web,
};

const TOKEN_PREFIX: &str = "ghp";

fn token() -> String {
    format!("{TOKEN_PREFIX}_abcdefghij0123456789")
}

fn fake_gh(mode: &str) {
    let var = |name: &str| env::var(name).unwrap_or_default();
    let args: Vec<String> = env::args().skip(1).collect();
    if let Ok(log) = env::var("FAKE_LOG") {
        let mut file = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(log)
            .unwrap();
        writeln!(file, "{}", args.join(" ")).unwrap();
    }
    if mode != "auth" {
        process::exit(99);
    }
    let sub = args.get(1).map(String::as_str).unwrap_or("");
    match sub {
        "status" => {
            print!("{}", var("FAKE_STATUS"));
            eprint!("{}", var("FAKE_STATUS_ERR"));
            process::exit(var("FAKE_STATUS_EXIT").parse().unwrap_or(0));
        }
        "login" => {
            eprintln!("! First copy your one-time code: AB12-CD34");
            eprintln!(
                "Open this URL to continue in your web browser: https://github.com/login/device"
            );
            let _ = std::io::stderr().flush();
            match var("FAKE_LOGIN").as_str() {
                "hang" => thread::sleep(Duration::from_secs(60)),
                "fail" => {
                    thread::sleep(Duration::from_millis(100));
                    eprintln!(
                        "failed to authenticate via web browser: {}",
                        var("FAKE_LEAK")
                    );
                    process::exit(1);
                }
                _ => {
                    thread::sleep(Duration::from_millis(600));
                    println!("Logged in as someone");
                }
            }
        }
        "setup-git" => {
            if var("FAKE_SETUP") == "fail" {
                eprintln!("error: could not write git config: {}", var("FAKE_LEAK"));
                process::exit(1);
            }
        }
        _ => process::exit(98),
    }
}

fn gh() -> Gh {
    Gh::with_program(env::current_exe().unwrap()).with_env("GVADE_FAKE_CHILD", "auth")
}

fn status_of(json: &str) -> Result<AuthStatus, GhError> {
    auth_status(&gh().with_env("FAKE_STATUS", json), &Cancel::new())
}

fn entry(login: &str, source: &str, active: bool) -> String {
    format!(
        r#"{{"state":"success","active":{active},"host":"github.com","login":"{login}","tokenSource":"{source}","gitProtocol":"https"}}"#
    )
}

fn signed_in(login: &str, source: TokenSource) -> Result<AuthStatus, GhError> {
    Ok(AuthStatus::SignedIn(Account {
        login: login.into(),
        host: "github.com".into(),
        source,
    }))
}

fn status_reads_who_and_each_token_source() {
    for (name, source) in [
        ("keyring", TokenSource::Keyring),
        ("oauth_token", TokenSource::PlainFile),
        ("GH_TOKEN", TokenSource::Environment("GH_TOKEN".into())),
        (
            "GITHUB_TOKEN",
            TokenSource::Environment("GITHUB_TOKEN".into()),
        ),
        ("something", TokenSource::Other("something".into())),
    ] {
        let json = format!(
            r#"{{"hosts":{{"github.com":[{}]}}}}"#,
            entry("ana", name, true)
        );
        assert_eq!(status_of(&json), signed_in("ana", source), "{name}");
    }
}

fn status_prefers_the_active_account() {
    let json = format!(
        r#"{{"hosts":{{"github.com":[{},{}]}}}}"#,
        entry("old", "keyring", false),
        entry("new", "oauth_token", true)
    );
    assert_eq!(status_of(&json), signed_in("new", TokenSource::PlainFile));
}

fn status_signed_out_is_an_answer() {
    assert_eq!(status_of(r#"{"hosts":{}}"#), Ok(AuthStatus::SignedOut));
    // Another host only, or a failed entry.
    let other = format!(
        r#"{{"hosts":{{"example.com":[{}]}}}}"#,
        entry("x", "keyring", true)
    );
    assert_eq!(status_of(&other), Ok(AuthStatus::SignedOut));
    let failed = r#"{"hosts":{"github.com":[{"state":"error","active":true,"host":"github.com","login":"","tokenSource":"keyring"}]}}"#;
    assert_eq!(status_of(failed), Ok(AuthStatus::SignedOut));
    // `gh` that exits 1 saying to log in.
    let out = auth_status(
        &gh()
            .with_env(
                "FAKE_STATUS_ERR",
                "You are not logged into any GitHub hosts. Run gh auth login",
            )
            .with_env("FAKE_STATUS_EXIT", "1"),
        &Cancel::new(),
    );
    assert_eq!(out, Ok(AuthStatus::SignedOut));
}

fn status_failures_and_garbage_are_errors_not_signed_out() {
    assert!(matches!(status_of("not json"), Err(GhError::Other(_))));
    let out = auth_status(
        &gh()
            .with_env("FAKE_STATUS_ERR", "error connecting to api.github.com")
            .with_env("FAKE_STATUS_EXIT", "1"),
        &Cancel::new(),
    );
    assert_eq!(out, Err(GhError::NoNetwork));
}

fn status_asks_for_json_hosts_and_never_a_token() {
    let log = log_path("status");
    let json = format!(
        r#"{{"hosts":{{"github.com":[{}]}}}}"#,
        entry("ana", "keyring", true)
    );
    auth_status(
        &gh()
            .with_env("FAKE_STATUS", json)
            .with_env("FAKE_LOG", &log),
        &Cancel::new(),
    )
    .unwrap();
    let ran = fs::read_to_string(&log).unwrap();
    let _ = fs::remove_file(&log);
    assert!(ran.contains("auth status"), "{ran}");
    assert!(ran.contains("--json hosts"), "{ran}");
    assert!(!ran.contains("token"), "{ran}");
}

fn status_never_shows_a_token_in_the_account() {
    // `gh` that wrongly puts a token in an unread field and in the login.
    let leak = token();
    let json = format!(
        r#"{{"hosts":{{"github.com":[{{"state":"success","active":true,"login":"{leak}","token":"{leak}","tokenSource":"{leak}"}}]}}}}"#
    );
    let shown = format!("{:?}", status_of(&json));
    assert!(!shown.contains(&leak), "{shown}");
}

fn log_path(name: &str) -> PathBuf {
    env::temp_dir().join(format!("gvade-fake-gh-{}-{name}.log", process::id()))
}

type Outcome = Result<(), LoginError>;

/// Starts a login on a thread: its code arrives on the first channel, its end on the second.
fn start(gh: Gh, git_option: bool) -> (Cancel, mpsc::Receiver<String>, mpsc::Receiver<Outcome>) {
    let cancel = Cancel::new();
    let token = cancel.clone();
    let (code_tx, code_rx) = mpsc::channel();
    let (end_tx, end_rx) = mpsc::channel();
    thread::spawn(move || {
        let result = login_web(&gh, git_option, &token, &mut |code| {
            code_tx.send(code.to_string()).unwrap();
        });
        end_tx.send(result).unwrap();
    });
    (cancel, code_rx, end_rx)
}

fn the_code_comes_before_the_login_ends() {
    let log = log_path("order");
    let (_cancel, code, end) = start(
        gh().with_env("FAKE_LOGIN", "ok").with_env("FAKE_LOG", &log),
        false,
    );
    let got = code.recv_timeout(Duration::from_secs(20)).expect("a code");
    assert_eq!(got, "AB12-CD34");
    assert!(end.try_recv().is_err(), "the login was already over");
    assert_eq!(end.recv_timeout(Duration::from_secs(20)).unwrap(), Ok(()));
    let ran = fs::read_to_string(&log).unwrap();
    let _ = fs::remove_file(&log);
    assert_eq!(
        ran.trim(),
        "auth login --web --hostname github.com --git-protocol https --skip-ssh-key"
    );
}

fn git_option_off_runs_no_setup_git_and_on_runs_it_after() {
    let log = log_path("setup");
    let (_c, _code, end) = start(gh().with_env("FAKE_LOG", &log), true);
    assert_eq!(end.recv_timeout(Duration::from_secs(20)).unwrap(), Ok(()));
    let ran = fs::read_to_string(&log).unwrap();
    let _ = fs::remove_file(&log);
    let lines: Vec<&str> = ran.lines().collect();
    assert_eq!(lines.len(), 2, "{ran}");
    assert!(lines[0].starts_with("auth login"), "{ran}");
    assert_eq!(lines[1], "auth setup-git --hostname github.com");
}

fn a_cancel_ends_the_child() {
    let (cancel, code, end) = start(gh().with_env("FAKE_LOGIN", "hang"), true);
    code.recv_timeout(Duration::from_secs(20)).expect("a code");
    let started = Instant::now();
    cancel.cancel();
    let result = end.recv_timeout(Duration::from_secs(20)).expect("it ends");
    assert_eq!(result, Err(LoginError::Login(GhError::Cancelled)));
    assert!(started.elapsed() < Duration::from_secs(10));
}

fn a_failed_login_is_a_login_error_and_leaks_no_token() {
    let leak = token();
    let log = log_path("fail");
    let (_c, code, end) = start(
        gh().with_env("FAKE_LOGIN", "fail")
            .with_env("FAKE_LEAK", &leak)
            .with_env("FAKE_LOG", &log),
        true,
    );
    // The code still came before the failure.
    assert_eq!(
        code.recv_timeout(Duration::from_secs(20)).unwrap(),
        "AB12-CD34"
    );
    let result = end.recv_timeout(Duration::from_secs(20)).unwrap();
    let ran = fs::read_to_string(&log).unwrap();
    let _ = fs::remove_file(&log);
    let shown = format!("{result:?} {}", result.clone().unwrap_err());
    assert!(
        matches!(result, Err(LoginError::Login(GhError::Other(_)))),
        "{shown}"
    );
    assert!(shown.contains("failed to authenticate"), "{shown}");
    assert!(!shown.contains(&leak) && shown.contains("***"), "{shown}");
    // No setup-git after a failed login.
    assert!(!ran.contains("setup-git"), "{ran}");
}

fn a_setup_git_failure_is_told_apart() {
    let leak = token();
    let (_c, _code, end) = start(
        gh().with_env("FAKE_SETUP", "fail")
            .with_env("FAKE_LEAK", &leak),
        true,
    );
    let result = end.recv_timeout(Duration::from_secs(20)).unwrap();
    let shown = format!("{result:?} {}", result.clone().unwrap_err());
    assert!(
        matches!(result, Err(LoginError::SetupGit(GhError::Other(_)))),
        "{shown}"
    );
    assert!(shown.contains("signed in"), "{shown}");
    assert!(!shown.contains(&leak), "{shown}");
    // Without the option the same fake succeeds: setup-git is not run.
    let (_c, _code, end) = start(gh().with_env("FAKE_SETUP", "fail"), false);
    assert_eq!(end.recv_timeout(Duration::from_secs(20)).unwrap(), Ok(()));
}

fn a_missing_gh_fails_the_login_not_installed() {
    let result = login_web(
        &Gh::with_program("/nonexistent-gvade-dir/gh"),
        false,
        &Cancel::new(),
        &mut |_| {},
    );
    assert_eq!(result, Err(LoginError::Login(GhError::NotInstalled)));
}

fn the_code_is_found_in_what_gh_prints() {
    assert_eq!(
        find_code("x\n! First copy your one-time code: 0A1B-2C3D\ny"),
        Some("0A1B-2C3D".into())
    );
    assert_eq!(find_code("First copy your one-time code: AB12-"), None);
    assert_eq!(find_code("nothing"), None);
}

fn main() {
    harness::main(
        fake_gh,
        tests![
            status_reads_who_and_each_token_source,
            status_prefers_the_active_account,
            status_signed_out_is_an_answer,
            status_failures_and_garbage_are_errors_not_signed_out,
            status_asks_for_json_hosts_and_never_a_token,
            status_never_shows_a_token_in_the_account,
            the_code_comes_before_the_login_ends,
            git_option_off_runs_no_setup_git_and_on_runs_it_after,
            a_cancel_ends_the_child,
            a_failed_login_is_a_login_error_and_leaks_no_token,
            a_setup_git_failure_is_told_apart,
            a_missing_gh_fails_the_login_not_installed,
            the_code_is_found_in_what_gh_prints,
        ],
    );
}
