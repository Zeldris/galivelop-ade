//! CI status against a fake `gh` (mode `gh`) and a fake `ci-status.py` (mode `script`): this binary run again.
//! `FAKE_RUNS` / `FAKE_STATUS` are what `gh api` prints for the check runs and the commit statuses, `FAKE_ERR` and
//! `FAKE_EXIT` its failure; `FAKE_SCRIPT_OUT` / `FAKE_SCRIPT_EXIT` are the script's. Calls append to `FAKE_LOG`.

#[allow(dead_code)]
mod harness;

use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process;

use gvade_core::github::pulls::CheckState;
use gvade_core::github::{Cancel, CiScript, CiStatus, CiVerdict, Gh, Repo, ci_status};

fn fake(mode: &str) {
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
    match mode {
        "gh" => {
            let joined = args.join(" ");
            let out = if joined.contains("/check-runs") {
                var("FAKE_RUNS")
            } else {
                var("FAKE_STATUS")
            };
            print!("{out}");
            eprint!("{}", var("FAKE_ERR"));
            process::exit(var("FAKE_EXIT").parse().unwrap_or(0));
        }
        "script" => {
            print!("{}", var("FAKE_SCRIPT_OUT"));
            eprint!("{}", var("FAKE_SCRIPT_ERR"));
            process::exit(var("FAKE_SCRIPT_EXIT").parse().unwrap_or(0));
        }
        // A script that leaves a child holding its pipes, then hangs.
        "spawner" => {
            let mut late = process::Command::new(env::current_exe().unwrap())
                .env("GVADE_FAKE_CHILD", "late")
                .spawn()
                .unwrap();
            std::thread::sleep(std::time::Duration::from_secs(60));
            let _ = late.wait();
        }
        // The child left behind: it marks that it is still alive after a while.
        "late" => {
            std::thread::sleep(std::time::Duration::from_millis(1500));
            fs::write(var("FAKE_MARKER"), "alive").unwrap();
            std::thread::sleep(std::time::Duration::from_secs(60));
        }
        _ => process::exit(99),
    }
}

fn repo() -> Repo {
    Repo {
        owner: "me".into(),
        name: "app".into(),
    }
}

fn gh() -> Gh {
    Gh::with_program(env::current_exe().unwrap()).with_env("GVADE_FAKE_CHILD", "gh")
}

fn script() -> CiScript {
    CiScript::new(env::current_exe().unwrap(), Vec::new()).with_env("GVADE_FAKE_CHILD", "script")
}

fn log_path(name: &str) -> PathBuf {
    env::temp_dir().join(format!("gvade-fake-ci-{}-{name}.log", process::id()))
}

fn run(name: &str, status: &str, conclusion: &str) -> String {
    format!(
        r#"{{"name":"{name}","status":"{status}","conclusion":{conclusion},"html_url":"https://github.com/me/app/runs/{name}"}}"#
    )
}

fn runs(items: &[String]) -> String {
    format!(
        r#"{{"total_count":{},"check_runs":[{}]}}"#,
        items.len(),
        items.join(",")
    )
}

fn statuses(items: &[&str]) -> String {
    format!(r#"{{"statuses":[{}]}}"#, items.join(","))
}

fn github(runs_json: String, status_json: String) -> CiStatus {
    ci_status(
        &gh()
            .with_env("FAKE_RUNS", runs_json)
            .with_env("FAKE_STATUS", status_json),
        None,
        &repo(),
        Path::new("."),
        Some("abc123"),
        &Cancel::new(),
    )
}

fn workflow(out: &str, exit: &str, gh_runs: String) -> CiStatus {
    ci_status(
        &gh()
            .with_env("FAKE_RUNS", gh_runs)
            .with_env("FAKE_STATUS", statuses(&[])),
        Some(
            &script()
                .with_env("FAKE_SCRIPT_OUT", out)
                .with_env("FAKE_SCRIPT_EXIT", exit),
        ),
        &repo(),
        Path::new("."),
        Some("abc123"),
        &Cancel::new(),
    )
}

fn unknown_reason(status: &CiStatus) -> &str {
    match &status.verdict {
        CiVerdict::Unknown(reason) => reason,
        other => panic!("expected unknown, got {other:?}"),
    }
}

fn github_green_has_the_links_of_runs_and_statuses() {
    let ok = run("build", "completed", r#""success""#);
    let skipped = run("lint", "completed", r#""skipped""#);
    let status = github(
        runs(&[ok, skipped]),
        statuses(&[
            r#"{"context":"deploy","state":"success","target_url":"https://ci.example/1"}"#,
        ]),
    );
    assert_eq!(status.verdict, CiVerdict::Green);
    assert_eq!(status.checks.len(), 3);
    assert_eq!(
        status.checks[0].url.as_deref(),
        Some("https://github.com/me/app/runs/build")
    );
    assert_eq!(status.checks[1].state, CheckState::Skipped);
    assert_eq!(
        status.checks[2].url.as_deref(),
        Some("https://ci.example/1")
    );
}

fn github_red_wins_over_pending_and_pending_over_green() {
    let ok = run("a", "completed", r#""success""#);
    let bad = run("b", "completed", r#""failure""#);
    let busy = run("c", "in_progress", "null");
    assert_eq!(
        github(runs(&[ok.clone(), bad, busy.clone()]), statuses(&[])).verdict,
        CiVerdict::Red
    );
    assert_eq!(
        github(runs(&[ok, busy]), statuses(&[])).verdict,
        CiVerdict::Pending
    );
    let failing = statuses(&[r#"{"context":"x","state":"error","target_url":null}"#]);
    assert_eq!(github(runs(&[]), failing).verdict, CiVerdict::Red);
}

fn github_without_any_check_is_none() {
    assert_eq!(github(runs(&[]), statuses(&[])).verdict, CiVerdict::None);
}

fn a_commit_not_pushed_is_unknown_and_calls_nothing() {
    let log = log_path("unpushed");
    let status = ci_status(
        &gh().with_env("FAKE_LOG", &log),
        None,
        &repo(),
        Path::new("."),
        None,
        &Cancel::new(),
    );
    assert!(unknown_reason(&status).contains("not pushed"));
    assert!(!log.exists());
}

fn github_calls_name_the_repo_and_commit() {
    let log = log_path("calls");
    let _ = fs::remove_file(&log);
    let status = ci_status(
        &gh()
            .with_env("FAKE_LOG", &log)
            .with_env("FAKE_RUNS", runs(&[]))
            .with_env("FAKE_STATUS", statuses(&[])),
        None,
        &repo(),
        Path::new("."),
        Some("abc123"),
        &Cancel::new(),
    );
    assert_eq!(status.verdict, CiVerdict::None);
    let ran = fs::read_to_string(&log).unwrap();
    assert!(
        ran.contains("api repos/me/app/commits/abc123/check-runs"),
        "{ran}"
    );
    assert!(
        ran.contains("api repos/me/app/commits/abc123/status"),
        "{ran}"
    );
    let _ = fs::remove_file(&log);
}

fn a_read_failure_is_unknown_with_its_reason_never_green_nor_none() {
    let failing = ci_status(
        &gh()
            .with_env("FAKE_ERR", "HTTP 404: Not Found")
            .with_env("FAKE_EXIT", "1"),
        None,
        &repo(),
        Path::new("."),
        Some("abc123"),
        &Cancel::new(),
    );
    assert!(
        unknown_reason(&failing).contains("not there"),
        "{failing:?}"
    );
    let garbage = github("not json".into(), statuses(&[]));
    assert!(unknown_reason(&garbage).contains("unreadable check runs"));
    let half = github(runs(&[]), "{oops".into());
    assert!(unknown_reason(&half).contains("unreadable statuses"));
    // A token in the failure never reaches the reason.
    let leak = ci_status(
        &gh()
            .with_env("FAKE_ERR", "boom ghp_abcdefghijkl1234")
            .with_env("FAKE_EXIT", "1"),
        None,
        &repo(),
        Path::new("."),
        Some("abc123"),
        &Cancel::new(),
    );
    assert!(!unknown_reason(&leak).contains("ghp_"));
}

fn the_script_decides_in_a_workflow_repo_and_ignored_checks_are_marked() {
    let report = r#"{"state":"green","problems":[],"ignored":["deploy"],"error":null}"#;
    // GitHub has a failing `deploy` run: the script ignores it, so the verdict stays green.
    let deploy = run("deploy", "completed", r#""failure""#);
    let build = run("build", "completed", r#""success""#);
    let status = workflow(report, "0", runs(&[deploy, build]));
    assert_eq!(status.verdict, CiVerdict::Green);
    assert!(status.checks[0].ignored && status.checks[0].name == "deploy");
    assert!(!status.checks[1].ignored);
    assert!(status.checks[0].url.is_some());
}

fn the_scripts_exit_one_still_carries_its_verdict() {
    let red = r#"{"state":"red","problems":["build: failure"],"ignored":[],"error":null}"#;
    let status = workflow(red, "1", "garbage".into());
    assert_eq!(status.verdict, CiVerdict::Red);
    // GitHub unreadable: the checks come from the script's problems, without links.
    assert_eq!(status.checks.len(), 1);
    assert_eq!(status.checks[0].name, "build");
    assert_eq!(status.checks[0].url, None);
    let pending = r#"{"state":"pending","problems":[],"ignored":[]}"#;
    assert_eq!(
        workflow(pending, "1", runs(&[])).verdict,
        CiVerdict::Pending
    );
    let none = r#"{"state":"none","problems":["no CI"],"ignored":[]}"#;
    assert_eq!(workflow(none, "1", runs(&[])).verdict, CiVerdict::None);
}

fn the_script_failing_to_read_is_unknown_with_its_message() {
    let error = r#"{"state":"error","problems":[],"ignored":[],"error":"no token for GitHub"}"#;
    let status = workflow(error, "2", runs(&[]));
    assert_eq!(unknown_reason(&status), "no token for GitHub");
    let crash = workflow("", "3", runs(&[]));
    assert!(unknown_reason(&crash).contains("exit 3"), "{crash:?}");
    let silent_ok = workflow("", "0", runs(&[]));
    assert!(matches!(silent_ok.verdict, CiVerdict::Unknown(_)));
    let junk = workflow("not json", "0", runs(&[]));
    assert!(unknown_reason(&junk).contains("unreadable JSON"));
    let odd = workflow(r#"{"state":"purple"}"#, "0", runs(&[]));
    assert!(unknown_reason(&odd).contains("purple"));
    let missing = ci_status(
        &gh(),
        Some(&CiScript::new("/nonexistent/gvade-no-python", Vec::new())),
        &repo(),
        Path::new("."),
        Some("abc123"),
        &Cancel::new(),
    );
    assert!(unknown_reason(&missing).contains("could not start"));
}

fn a_stopped_script_leaves_no_process_behind() {
    use std::time::{Duration, Instant};
    for cancelled in [false, true] {
        let marker = log_path(if cancelled {
            "late-cancel"
        } else {
            "late-limit"
        });
        let _ = fs::remove_file(&marker);
        let script = CiScript::new(env::current_exe().unwrap(), Vec::new())
            .with_env("GVADE_FAKE_CHILD", "spawner")
            .with_env("FAKE_MARKER", &marker)
            .with_limit(Duration::from_millis(if cancelled { 30_000 } else { 300 }));
        let cancel = Cancel::new();
        if cancelled {
            let cancel = cancel.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(300));
                cancel.cancel();
            });
        }
        let started = Instant::now();
        let status = ci_status(
            &gh(),
            Some(&script),
            &repo(),
            Path::new("."),
            Some("abc123"),
            &cancel,
        );
        let reason = unknown_reason(&status);
        assert!(
            reason.contains(if cancelled { "cancelled" } else { "too long" }),
            "{reason}"
        );
        assert!(started.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(2500));
        assert!(!marker.exists(), "the script's child outlived it");
    }
}

fn main() {
    harness::main(
        fake,
        tests![
            github_green_has_the_links_of_runs_and_statuses,
            github_red_wins_over_pending_and_pending_over_green,
            github_without_any_check_is_none,
            a_commit_not_pushed_is_unknown_and_calls_nothing,
            github_calls_name_the_repo_and_commit,
            a_read_failure_is_unknown_with_its_reason_never_green_nor_none,
            the_script_decides_in_a_workflow_repo_and_ignored_checks_are_marked,
            the_scripts_exit_one_still_carries_its_verdict,
            the_script_failing_to_read_is_unknown_with_its_message,
            a_stopped_script_leaves_no_process_behind,
        ],
    );
}
