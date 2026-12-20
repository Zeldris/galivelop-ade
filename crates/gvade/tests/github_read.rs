//! The GitHub read of the model (T12 B1) against a fake `gh`: this binary run again. `FAKE_AUTH`, `FAKE_LIST`,
//! `FAKE_RUNS` and `FAKE_STATUS` are what `gh` prints for who is signed in, the pull request list and the check
//! runs and commit statuses; `FAKE_ERR` and `FAKE_EXIT` make every call fail. Calls append to `FAKE_LOG`.

#[allow(dead_code)]
mod harness;

use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{self, Command};
use std::sync::OnceLock;
use std::time::{Duration, Instant, SystemTime};

use gvade::github::{
    AFTER_PUSH, CiShown, GithubModel, Inputs, Key, PENDING_EVERY, ReadRequest, ci_script, ci_shown,
    own_upstream, read,
};
use gvade::model::Model;
use gvade_core::git::GitCli;
use gvade_core::github::{AuthStatus, Cancel, CiStatus, CiVerdict, Gh};

const AUTH: &str = r#"{"hosts":{"github.com":[{"state":"success","active":true,"login":"ana","tokenSource":"keyring"}]}}"#;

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
    assert_eq!(mode, "gh");
    let joined = args.join(" ");
    let code: i32 = var("FAKE_EXIT").parse().unwrap_or(0);
    if code != 0 {
        eprint!("{}", var("FAKE_ERR"));
        process::exit(code);
    }
    let out = if joined.starts_with("auth status") {
        var("FAKE_AUTH")
    } else if joined.starts_with("pr list") {
        var("FAKE_LIST")
    } else if joined.contains("/check-runs") {
        var("FAKE_RUNS")
    } else {
        var("FAKE_STATUS")
    };
    print!("{out}");
}

fn git(root: &Path, args: &[&str]) {
    let out = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// A repo on `main` whose `origin` is on github.com and whose upstream ref sits at the first commit.
/// The folder every repo and log of this run lives in, removed when the run ends.
fn scratch() -> &'static Path {
    static DIR: OnceLock<tempfile::TempDir> = OnceLock::new();
    DIR.get_or_init(|| tempfile::tempdir().unwrap()).path()
}

fn repo(name: &str) -> PathBuf {
    let root = scratch().join(name);
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    git(&root, &["init", "-q", "-b", "main"]);
    git(&root, &["commit", "-q", "--allow-empty", "-m", "first"]);
    git(
        &root,
        &["remote", "add", "origin", "https://github.com/me/app.git"],
    );
    git(&root, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    git(&root, &["branch", "-q", "--set-upstream-to=origin/main"]);
    root.canonicalize().unwrap()
}

fn tip(root: &Path) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["rev-parse", "HEAD"])
        .output()
        .unwrap();
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

fn gh() -> Gh {
    Gh::with_program(env::current_exe().unwrap())
        .with_env("GVADE_FAKE_CHILD", "gh")
        .with_env("FAKE_AUTH", AUTH)
        .with_env(
            "FAKE_RUNS",
            r#"{"total_count":1,"check_runs":[{"name":"build","status":"completed","conclusion":"success","html_url":"https://github.com/me/app/runs/1"}]}"#,
        )
        .with_env("FAKE_STATUS", r#"{"statuses":[]}"#)
        .with_env("FAKE_LIST", format!("[{}]", pull(7, "main")))
}

fn pull(number: u64, branch: &str) -> String {
    format!(
        r#"{{"number":{number},"title":"t{number}","author":{{"login":"ana"}},"headRefName":"{branch}","baseRefName":"main","isDraft":false,"state":"OPEN","reviewDecision":"","updatedAt":"2026-12-01T10:00:00Z","headRepository":{{"name":"app"}},"headRepositoryOwner":{{"login":"me"}},"statusCheckRollup":[]}}"#
    )
}

fn key(branch: &str, upstream: Option<&str>) -> Key {
    Key {
        branch: Some(branch.into()),
        upstream: upstream.map(str::to_owned),
    }
}

fn request(root: &Path, trusted: bool, workflow: bool, gh: Gh) -> ReadRequest {
    ReadRequest {
        root: root.to_path_buf(),
        key: key("main", Some("origin/main")),
        trusted,
        workflow,
        gh: Some(gh),
    }
}

/// Runs every job the model has until none is left.
fn settle(model: &mut Model) {
    while model.has_jobs() {
        for job in model.take_jobs() {
            model.apply(job.run());
        }
    }
}

fn opened(name: &str, gh: Gh) -> (Model, PathBuf) {
    let root = repo(name);
    let mut model = Model::load(std::sync::Arc::new(GitCli::default()), None);
    model.set_gh(gh);
    model.open(&root).expect("opens");
    (model, root)
}

fn log_of(name: &str) -> PathBuf {
    scratch().join(format!("{name}.log"))
}

fn the_read_asks_for_the_upstream_tip_and_never_for_a_token() {
    let root = repo("tip");
    let log = log_of("tip");
    let _ = fs::remove_file(&log);
    let done = read(
        &request(&root, false, false, gh().with_env("FAKE_LOG", &log)),
        &Cancel::new(),
    );
    let ran = fs::read_to_string(&log).unwrap();
    assert_eq!(done.sha.as_deref(), Some(tip(&root).as_str()));
    assert!(ran.contains(&tip(&root)), "{ran}");
    assert!(!ran.contains("token"), "{ran}");
    assert!(matches!(done.auth, Ok(AuthStatus::SignedIn(_))), "{done:?}");
    assert_eq!(done.pulls.unwrap()[0].number, 7);
    assert_eq!(done.branch_pull.unwrap().unwrap().number, 7);
    assert_eq!(done.ci.verdict, CiVerdict::Green);
    let _ = fs::remove_file(&log);
}

fn an_unpushed_branch_calls_no_ci_api_and_is_unknown() {
    let root = repo("unpushed");
    let log = log_of("unpushed");
    let _ = fs::remove_file(&log);
    let mut ask = request(&root, false, false, gh().with_env("FAKE_LOG", &log));
    ask.key = key("main", None);
    let done = read(&ask, &Cancel::new());
    let ran = fs::read_to_string(&log).unwrap();
    assert_eq!(done.sha, None);
    assert!(!ran.contains("check-runs"), "{ran}");
    assert!(matches!(done.ci.verdict, CiVerdict::Unknown(_)));
    let _ = fs::remove_file(&log);
}

fn the_scripts_verdict_counts_only_in_a_trusted_workflow_repo() {
    let root = repo("script");
    let scripts = root.join(".claude/gw/scripts");
    fs::create_dir_all(&scripts).unwrap();
    fs::write(
        scripts.join("ci-status.py"),
        "import json\nprint(json.dumps({'state': 'red', 'problems': []}))\n",
    )
    .unwrap();
    assert!(ci_script(&root, true, true).is_some());
    assert!(ci_script(&root, false, true).is_none(), "untrusted");
    assert!(
        ci_script(&root, true, false).is_none(),
        "not a workflow repo"
    );
    assert!(
        ci_script(&root.join("nowhere"), true, true).is_none(),
        "no script"
    );
    let verdict = |trusted, workflow| {
        read(&request(&root, trusted, workflow, gh()), &Cancel::new())
            .ci
            .verdict
    };
    assert_eq!(verdict(true, true), CiVerdict::Red);
    assert_eq!(verdict(false, true), CiVerdict::Green);
    assert_eq!(verdict(true, false), CiVerdict::Green);
}

fn a_signed_out_gh_reads_nothing_more() {
    let root = repo("out");
    let log = log_of("out");
    let _ = fs::remove_file(&log);
    let gh = gh()
        .with_env("FAKE_AUTH", r#"{"hosts":{}}"#)
        .with_env("FAKE_LOG", &log);
    let done = read(&request(&root, false, false, gh), &Cancel::new());
    let ran = fs::read_to_string(&log).unwrap();
    assert_eq!(done.auth, Ok(AuthStatus::SignedOut));
    assert!(done.pulls.is_err());
    assert!(!ran.contains("pr list"), "{ran}");
    assert!(matches!(done.ci.verdict, CiVerdict::Unknown(_)));
    let _ = fs::remove_file(&log);
}

fn the_model_reads_after_the_scan_and_shows_the_ci() {
    let (mut model, _root) = opened("model", gh());
    settle(&mut model);
    let github = model.github().expect("read");
    assert!(!github.reading());
    assert_eq!(github.shown(Instant::now()), CiShown::Passing);
    assert_eq!(github.pulls.data.as_ref().unwrap().len(), 1);
    assert_eq!(
        github
            .branch_pull
            .data
            .as_ref()
            .unwrap()
            .as_ref()
            .unwrap()
            .number,
        7
    );
    assert!(github.repo.data.is_some());
}

fn a_failed_read_keeps_the_last_data_with_the_reason() {
    let (mut model, _root) = opened("failed", gh());
    settle(&mut model);
    model.set_gh(gh().with_env("FAKE_EXIT", "1").with_env("FAKE_ERR", "boom"));
    model.github_refresh();
    settle(&mut model);
    let github = model.github().unwrap();
    assert_eq!(github.pulls.data.as_ref().unwrap().len(), 1, "kept");
    assert!(github.pulls.at.is_some());
    assert!(github.pulls.error.as_deref().unwrap().contains("boom"));
    // The CI of the same commit keeps its checks, with the reason; the repo stays found.
    assert_eq!(github.ci.data.as_ref().unwrap().checks.len(), 1, "kept");
    assert!(github.ci.error.as_deref().unwrap().contains("boom"));
    assert_eq!(github.shown(Instant::now()), CiShown::Passing);
    assert!(github.repo.data.is_some());
    assert_eq!(
        github.availability(),
        Some(gvade::github::Availability::Ready)
    );
}

fn a_failed_read_of_a_pending_ci_keeps_polling() {
    let root = Path::new("/w");
    let mut github = GithubModel::default();
    let inputs = Inputs {
        key: key("main", Some("origin/main")),
        trusted: false,
        workflow: false,
    };
    let start = Instant::now();
    let job = github.begin(root, inputs.clone()).unwrap();
    github.finish(
        root,
        job.ticket,
        result(CiVerdict::Pending, Ok(app())),
        Some(&inputs.key),
        start,
        SystemTime::now(),
    );
    let job = github.begin(root, inputs.clone()).unwrap();
    github.finish(
        root,
        job.ticket,
        result(CiVerdict::Unknown("blip".into()), Err("no remote".into())),
        Some(&inputs.key),
        start,
        SystemTime::now(),
    );
    let one = github.of(root).unwrap();
    assert_eq!(
        one.shown(start),
        CiShown::Pending,
        "a blip keeps it pending"
    );
    assert_eq!(one.ci.error.as_deref(), Some("blip"));
    assert_eq!(
        one.availability(),
        Some(gvade::github::Availability::SignedOut)
    );
    assert!(
        github.due(root, start + PENDING_EVERY, true),
        "still polled"
    );
}

fn app() -> gvade_core::github::Repo {
    gvade_core::github::Repo {
        owner: "me".into(),
        name: "app".into(),
    }
}

fn result(
    verdict: CiVerdict,
    repo: Result<gvade_core::github::Repo, String>,
) -> gvade::github::ReadResult {
    gvade::github::ReadResult {
        repo,
        auth: Ok(AuthStatus::SignedOut),
        pulls: Err("x".into()),
        branch_pull: Err("x".into()),
        ci: CiStatus {
            verdict,
            checks: Vec::new(),
        },
        sha: Some("abc".into()),
        gh_missing: false,
    }
}

fn only_origin_of_the_branch_counts_as_pushed() {
    assert!(own_upstream(Some("main"), Some("origin/main")));
    assert!(!own_upstream(Some("main"), Some("origin/other")));
    assert!(!own_upstream(Some("main"), Some("fork/main")));
    assert!(!own_upstream(None, Some("origin/main")));
    let root = repo("foreign");
    git(&root, &["update-ref", "refs/remotes/origin/other", "HEAD"]);
    git(&root, &["branch", "-q", "--set-upstream-to=origin/other"]);
    let mut ask = request(&root, false, false, gh());
    ask.key = key("main", Some("origin/other"));
    assert_eq!(read(&ask, &Cancel::new()).sha, None, "the read");
    let mut model = Model::load(std::sync::Arc::new(GitCli::default()), None);
    model.set_gh(gh());
    model.open(&root).expect("opens");
    settle(&mut model);
    assert_eq!(model.github().unwrap().sha, None, "the model");
}

fn a_git_job_does_not_read_github_but_f5_and_a_push_do() {
    let log = log_of("jobs");
    let (mut model, root) = opened("jobs", gh().with_env("FAKE_LOG", &log));
    settle(&mut model);
    let reads = || {
        fs::read_to_string(&log)
            .unwrap_or_default()
            .matches("auth status")
            .count()
    };
    let first = reads();
    assert_eq!(first, 1);
    model.refresh_workspace(&root);
    settle(&mut model);
    assert_eq!(reads(), first, "a checkout change alone reads no GitHub");
    model.refresh();
    settle(&mut model);
    assert_eq!(reads(), first + 1, "F5 reads it");
}

fn closing_the_active_workspace_reads_the_one_shown_next() {
    let log = log_of("close");
    let (mut model, _first) = opened("close-a", gh());
    settle(&mut model);
    model.open(&repo("close-b")).expect("opens");
    settle(&mut model);
    // The model keeps the root git reports, which on Windows is not the `\\?\` form `repo` canonicalizes to.
    let second = model.active().expect("the second is shown").root.clone();
    model.set_gh(gh().with_env("FAKE_LOG", &log));
    model.close(&second);
    settle(&mut model);
    let ran = fs::read_to_string(&log).unwrap_or_default();
    assert!(ran.contains("auth status"), "{ran}");
}

fn exit_ends_every_github_read() {
    let (mut model, _root) = opened("exit", gh());
    settle(&mut model);
    model.github_refresh();
    assert!(model.github().unwrap().reading());
    let _ = model.request_exit();
    assert!(!model.github().unwrap().reading(), "the read was ended");
}

fn the_header_is_told_when_two_minutes_after_a_push_run_out() {
    let root = Path::new("/w");
    let mut github = GithubModel::default();
    let start = Instant::now();
    github.pushed(root, start);
    assert!(!github.push_window_closed(root, start + AFTER_PUSH - Duration::from_secs(1)));
    assert!(github.push_window_closed(root, start + AFTER_PUSH));
    github.close_push_window(root, start + AFTER_PUSH);
    assert!(
        !github.push_window_closed(root, start + AFTER_PUSH * 2),
        "told once"
    );
}

fn the_ci_list_says_why_it_lists_nothing() {
    use gvade::strings::{CI_NO_CHECKS, ci_list_empty};
    assert_ne!(ci_list_empty(&CiShown::NotRead), CI_NO_CHECKS());
    assert!(ci_list_empty(&CiShown::Unknown("not pushed".into())).contains("not pushed"));
    assert_eq!(ci_list_empty(&CiShown::NoCi), CI_NO_CHECKS());
}

fn a_cancelled_read_changes_nothing() {
    let (mut model, _root) = opened("cancel", gh());
    settle(&mut model);
    model.set_gh(gh().with_env("FAKE_LIST", "[]"));
    model.github_refresh();
    assert!(model.github().unwrap().reading());
    let cancelled = model.take_jobs();
    model.github_cancel();
    assert!(!model.github().unwrap().reading());
    // Another read is on its way when the answer of the cancelled one comes: it is not that one's.
    model.github_refresh();
    for job in cancelled {
        model.apply(job.run());
    }
    assert!(model.github().unwrap().reading(), "the new read goes on");
    assert_eq!(
        model.github().unwrap().pulls.data.as_ref().unwrap().len(),
        1
    );
    settle(&mut model);
    assert_eq!(
        model.github().unwrap().pulls.data.as_ref().unwrap().len(),
        0
    );
}

fn a_second_ask_waits_for_the_read_on_its_way() {
    let (mut model, _root) = opened("again", gh());
    settle(&mut model);
    model.github_refresh();
    model.github_refresh();
    let jobs = model.take_jobs();
    assert_eq!(jobs.len(), 1, "one read at a time");
    for job in jobs {
        model.apply(job.run());
    }
    assert!(model.has_jobs(), "the second ask follows the first");
    settle(&mut model);
    assert!(!model.github().unwrap().reading());
}

fn an_answer_for_another_branch_is_dropped() {
    let (mut model, root) = opened("branch", gh());
    // The scan, then the read it asks for, held back.
    for job in model.take_jobs() {
        model.apply(job.run());
    }
    let held = model.take_jobs();
    assert_eq!(held.len(), 1);
    git(&root, &["checkout", "-q", "-b", "other"]);
    model.refresh();
    // The scan of the new branch answers: its read replaces the held one.
    for job in model.take_jobs() {
        model.apply(job.run());
    }
    for job in held {
        model.apply(job.run());
    }
    let github = model.github().unwrap();
    assert!(github.reading(), "the read of the new branch goes on");
    assert!(
        github.ci.data.is_none(),
        "the old branch's answer was not taken"
    );
    settle(&mut model);
    let github = model.github().unwrap();
    assert_eq!(github.sha, None, "the new branch is not pushed");
    assert!(matches!(github.shown(Instant::now()), CiShown::Unknown(_)));
}

fn no_ci_yet_counts_as_pending_for_two_minutes_after_a_push() {
    let none = CiStatus {
        verdict: CiVerdict::None,
        checks: Vec::new(),
    };
    assert_eq!(ci_shown(Some(&none), None), CiShown::NoCi);
    assert_eq!(
        ci_shown(Some(&none), Some(AFTER_PUSH - Duration::from_secs(1))),
        CiShown::Pending
    );
    assert_eq!(ci_shown(Some(&none), Some(AFTER_PUSH)), CiShown::NoCi);
    assert_eq!(ci_shown(None, None), CiShown::NotRead);
}

fn a_pending_ci_is_read_again_every_thirty_seconds_with_the_focus() {
    let root = Path::new("/w");
    let mut github = GithubModel::default();
    let inputs = Inputs {
        key: key("main", Some("origin/main")),
        trusted: true,
        workflow: false,
    };
    let job = github.begin(root, inputs.clone()).unwrap();
    let pending = gvade::github::ReadResult {
        repo: Ok(gvade_core::github::Repo {
            owner: "me".into(),
            name: "app".into(),
        }),
        auth: Ok(AuthStatus::SignedOut),
        pulls: Err("x".into()),
        branch_pull: Err("x".into()),
        ci: CiStatus {
            verdict: CiVerdict::Pending,
            checks: Vec::new(),
        },
        sha: Some("abc".into()),
        gh_missing: false,
    };
    let start = Instant::now();
    assert!(!github.due(root, start, true), "a read is on its way");
    let again = github.finish(
        root,
        job.ticket,
        pending,
        Some(&inputs.key),
        start,
        SystemTime::now(),
    );
    assert!(!again);
    assert!(!github.due(root, start + PENDING_EVERY - Duration::from_secs(1), true));
    assert!(github.due(root, start + PENDING_EVERY, true));
    assert!(!github.due(root, start + PENDING_EVERY, false), "no focus");
}

fn an_answer_whose_branch_is_no_longer_the_current_one_is_not_taken() {
    let root = Path::new("/w");
    let mut github = GithubModel::default();
    let inputs = Inputs {
        key: key("main", Some("origin/main")),
        trusted: false,
        workflow: false,
    };
    let job = github.begin(root, inputs).unwrap();
    let result = read(&request(&repo("stale"), false, false, gh()), &Cancel::new());
    let now = key("other", None);
    let again = github.finish(
        root,
        job.ticket,
        result,
        Some(&now),
        Instant::now(),
        SystemTime::now(),
    );
    assert!(again, "a read of the current branch follows");
    assert!(github.of(root).unwrap().ci.data.is_none());
}

fn main() {
    harness::main(
        fake,
        tests![
            the_read_asks_for_the_upstream_tip_and_never_for_a_token,
            an_unpushed_branch_calls_no_ci_api_and_is_unknown,
            the_scripts_verdict_counts_only_in_a_trusted_workflow_repo,
            a_signed_out_gh_reads_nothing_more,
            the_model_reads_after_the_scan_and_shows_the_ci,
            a_failed_read_keeps_the_last_data_with_the_reason,
            a_cancelled_read_changes_nothing,
            a_second_ask_waits_for_the_read_on_its_way,
            an_answer_for_another_branch_is_dropped,
            no_ci_yet_counts_as_pending_for_two_minutes_after_a_push,
            a_pending_ci_is_read_again_every_thirty_seconds_with_the_focus,
            an_answer_whose_branch_is_no_longer_the_current_one_is_not_taken,
            a_failed_read_of_a_pending_ci_keeps_polling,
            only_origin_of_the_branch_counts_as_pushed,
            a_git_job_does_not_read_github_but_f5_and_a_push_do,
            closing_the_active_workspace_reads_the_one_shown_next,
            exit_ends_every_github_read,
            the_header_is_told_when_two_minutes_after_a_push_run_out,
            the_ci_list_says_why_it_lists_nothing,
        ],
    );
}
