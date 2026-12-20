//! The login dialog and the states without GitHub (T12 B2) against a fake `gh`: this binary run again.
//! `FAKE_AUTH` is what `auth status` prints; `auth login` prints the one-time code and then, with `FAKE_HOLD`, waits
//! (it is killed by Cancel) or exits with `FAKE_LOGIN_EXIT`; `auth setup-git` exits with `FAKE_SETUP_EXIT`.
//! Calls append to `FAKE_LOG`.

#[allow(dead_code)]
mod harness;

use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{self, Command};
use std::sync::Arc;
use std::sync::OnceLock;
use std::thread;
use std::time::{Duration, Instant};

use gvade::github::Availability;
use gvade::github_login::Phase;
use gvade::model::Model;
use gvade_core::git::GitCli;
use gvade_core::github::Gh;

const OUT: &str = r#"{"hosts":{}}"#;
const IN_FILE: &str = r#"{"hosts":{"github.com":[{"state":"success","active":true,"login":"ana","tokenSource":"oauth_token"}]}}"#;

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
    if joined.starts_with("auth status") {
        print!("{}", var("FAKE_AUTH"));
    } else if joined.starts_with("auth login") {
        println!("! First copy your one-time code: ABCD-1234");
        std::io::stdout().flush().unwrap();
        if !var("FAKE_HOLD").is_empty() {
            thread::sleep(Duration::from_secs(60));
        }
        let code: i32 = var("FAKE_LOGIN_EXIT").parse().unwrap_or(0);
        if code != 0 {
            eprint!("login refused");
            process::exit(code);
        }
    } else if joined.starts_with("auth setup-git") {
        let code: i32 = var("FAKE_SETUP_EXIT").parse().unwrap_or(0);
        if code != 0 {
            eprint!("no git");
            process::exit(code);
        }
    } else {
        print!("[]");
    }
}

fn git(root: &Path, args: &[&str]) {
    let out = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}");
}

/// The folder every repo and log of this run lives in, removed when the run ends.
fn scratch() -> &'static Path {
    static DIR: OnceLock<tempfile::TempDir> = OnceLock::new();
    DIR.get_or_init(|| tempfile::tempdir().unwrap()).path()
}

fn repo(name: &str, origin: Option<&str>) -> PathBuf {
    let root = scratch().join(name);
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    git(&root, &["init", "-q", "-b", "main"]);
    git(&root, &["commit", "-q", "--allow-empty", "-m", "first"]);
    if let Some(url) = origin {
        git(&root, &["remote", "add", "origin", url]);
    }
    root.canonicalize().unwrap()
}

fn gh(auth: &str) -> Gh {
    Gh::with_program(env::current_exe().unwrap())
        .with_env("GVADE_FAKE_CHILD", "gh")
        .with_env("FAKE_AUTH", auth)
}

fn settle(model: &mut Model) {
    while model.has_jobs() {
        for job in model.take_jobs() {
            model.apply(job.run());
        }
    }
}

fn opened(name: &str, origin: Option<&str>, gh: Gh) -> Model {
    let root = repo(name, origin);
    let mut model = Model::load(Arc::new(GitCli::default()), None);
    model.set_gh(gh);
    model.open(&root).expect("opens");
    settle(&mut model);
    model
}

const APP: Option<&str> = Some("https://github.com/me/app.git");

fn availability(model: &Model) -> Option<Availability> {
    model.github().and_then(|github| github.availability())
}

fn the_states_without_github_each_have_their_own_answer() {
    let signed_out = opened("out", APP, gh(OUT));
    assert_eq!(availability(&signed_out), Some(Availability::SignedOut));
    let missing = opened(
        "missing",
        APP,
        Gh::with_program("/nonexistent/gvade-no-gh").with_env("FAKE_AUTH", OUT),
    );
    assert_eq!(availability(&missing), Some(Availability::GhMissing));
    let no_origin = opened("none", None, gh(OUT));
    assert!(matches!(
        availability(&no_origin),
        Some(Availability::NoRepo(_))
    ));
    let other = opened("host", Some("https://gitlab.com/me/app.git"), gh(OUT));
    assert!(matches!(
        availability(&other),
        Some(Availability::NoRepo(_))
    ));
    let ready = opened("ready", APP, gh(IN_FILE));
    assert_eq!(availability(&ready), Some(Availability::Ready));
}

fn without_gh_the_login_does_not_start() {
    let mut model = opened(
        "nologin",
        APP,
        Gh::with_program("/nonexistent/gvade-no-gh").with_env("FAKE_AUTH", OUT),
    );
    model.open_github_dialog();
    model.start_login();
    assert!(!model.has_jobs());
    assert!(model.github_dialog().unwrap().login.is_none());
}

fn log_of(name: &str) -> PathBuf {
    scratch().join(format!("{name}.log"))
}

fn a_login_shows_the_code_then_signs_in_and_reads_again() {
    let log = log_of("ok");
    let _ = fs::remove_file(&log);
    let mut model = opened("ok", APP, gh(OUT).with_env("FAKE_LOG", &log));
    model.open_github_dialog();
    model.toggle_login_git();
    model.start_login();
    let jobs = model.take_jobs();
    assert_eq!(jobs.len(), 1);
    assert!(!model.login_code_ready());
    // The job runs on its own thread, as in the app; the tick takes the code.
    let runner = thread::spawn(move || jobs.into_iter().map(|job| job.run()).collect::<Vec<_>>());
    let until = Instant::now() + Duration::from_secs(20);
    // The fake exits at once, so the code may already have been taken by the end: poll first.
    while !model.login_code_ready() && !runner.is_finished() && Instant::now() < until {
        thread::sleep(Duration::from_millis(10));
    }
    model.login_poll();
    let phase = model
        .github_dialog()
        .unwrap()
        .login
        .as_ref()
        .unwrap()
        .phase
        .clone();
    assert_eq!(phase, Phase::Code("ABCD-1234".into()));
    // Signed in now: the read that follows sees it, with the token in a plain file.
    let outcomes = runner.join().unwrap();
    let model_gh = gh(IN_FILE).with_env("FAKE_LOG", &log);
    model.set_gh(model_gh);
    for outcome in outcomes {
        model.apply(outcome);
    }
    settle(&mut model);
    let login = model.github_dialog().unwrap().login.as_ref().unwrap();
    assert_eq!(login.phase, Phase::Signed);
    assert_eq!(availability(&model), Some(Availability::Ready));
    let ran = fs::read_to_string(&log).unwrap();
    assert!(!ran.contains("setup-git"), "the git option was off: {ran}");
    assert!(!ran.contains("token"), "{ran}");
}

fn the_git_option_sets_git_up_and_its_failure_is_told_apart() {
    let log = log_of("git");
    let _ = fs::remove_file(&log);
    let mut model = opened("git", APP, gh(OUT).with_env("FAKE_LOG", &log));
    model.open_github_dialog();
    assert!(
        model.github_dialog().unwrap().git_option,
        "ticked when it opens"
    );
    model.start_login();
    settle(&mut model);
    let ran = fs::read_to_string(&log).unwrap();
    assert!(
        ran.contains("auth setup-git --hostname github.com"),
        "{ran}"
    );
    assert_eq!(
        model.github_dialog().unwrap().login.as_ref().unwrap().phase,
        Phase::Signed
    );
    let mut model = opened("git2", APP, gh(OUT).with_env("FAKE_SETUP_EXIT", "1"));
    model.open_github_dialog();
    model.start_login();
    settle(&mut model);
    let phase = &model.github_dialog().unwrap().login.as_ref().unwrap().phase;
    assert!(
        matches!(phase, Phase::SignedNoGit(why) if why.contains("no git")),
        "{phase:?}"
    );
}

fn a_failed_login_says_why_and_can_be_tried_again() {
    let mut model = opened("fail", APP, gh(OUT).with_env("FAKE_LOGIN_EXIT", "1"));
    model.open_github_dialog();
    model.start_login();
    settle(&mut model);
    let phase = &model.github_dialog().unwrap().login.as_ref().unwrap().phase;
    assert!(
        matches!(phase, Phase::Failed(why) if why.contains("login refused")),
        "{phase:?}"
    );
    model.start_login();
    assert!(model.has_jobs(), "another try starts");
}

fn cancel_ends_the_child_and_its_answer_is_dropped() {
    let mut model = opened("cancel", APP, gh(OUT).with_env("FAKE_HOLD", "1"));
    model.open_github_dialog();
    model.start_login();
    let jobs = model.take_jobs();
    let runner = thread::spawn(move || jobs.into_iter().map(|job| job.run()).collect::<Vec<_>>());
    let until = Instant::now() + Duration::from_secs(20);
    while !model.login_code_ready() && Instant::now() < until {
        thread::sleep(Duration::from_millis(10));
    }
    model.login_poll();
    assert!(
        model
            .github_dialog()
            .unwrap()
            .login
            .as_ref()
            .unwrap()
            .running()
    );
    let started = Instant::now();
    model.cancel_login();
    let outcomes = runner.join().unwrap();
    assert!(
        started.elapsed() < Duration::from_secs(30),
        "the 60 s child was ended"
    );
    // A new login is on its way when the cancelled one's answer comes: it is not that one's.
    model.start_login();
    for outcome in outcomes {
        model.apply(outcome);
    }
    let login = model.github_dialog().unwrap().login.as_ref().unwrap();
    assert!(login.running(), "the new login goes on");
    model.close_github_dialog();
    assert!(model.github_dialog().is_none());
}

fn exit_ends_the_login_child() {
    let mut model = opened("exit", APP, gh(OUT).with_env("FAKE_HOLD", "1"));
    model.open_github_dialog();
    model.start_login();
    let jobs = model.take_jobs();
    let runner = thread::spawn(move || jobs.into_iter().map(|job| job.run()).collect::<Vec<_>>());
    let until = Instant::now() + Duration::from_secs(20);
    while !model.login_code_ready() && Instant::now() < until {
        thread::sleep(Duration::from_millis(10));
    }
    let started = Instant::now();
    let _ = model.request_exit();
    assert!(model.github_dialog().is_none(), "the dialog closed");
    runner.join().unwrap();
    assert!(
        started.elapsed() < Duration::from_secs(30),
        "the 60 s child was ended"
    );
}

fn sign_in_is_not_offered_once_signed_in() {
    let mut model = opened("offer", APP, gh(OUT));
    model.open_github_dialog();
    assert!(model.github_dialog().unwrap().offers_sign_in(false));
    model.start_login();
    settle(&mut model);
    let dialog = model.github_dialog().unwrap();
    assert_eq!(dialog.login.as_ref().unwrap().phase, Phase::Signed);
    assert!(
        !dialog.offers_sign_in(false),
        "the login just ended signed in"
    );
}

fn one_escape_closes_the_ci_list_before_the_dialog() {
    let mut model = opened("escape", APP, gh(OUT));
    model.open_github_dialog();
    model.toggle_ci_list();
    model.escape_github_dialog();
    assert!(model.github_dialog().is_some(), "the CI list took it");
    model.toggle_ci_list();
    model.escape_github_dialog();
    assert!(model.github_dialog().is_none());
}

fn main() {
    harness::main(
        fake,
        tests![
            the_states_without_github_each_have_their_own_answer,
            without_gh_the_login_does_not_start,
            a_login_shows_the_code_then_signs_in_and_reads_again,
            the_git_option_sets_git_up_and_its_failure_is_told_apart,
            a_failed_login_says_why_and_can_be_tried_again,
            cancel_ends_the_child_and_its_answer_is_dropped,
            exit_ends_the_login_child,
            sign_in_is_not_offered_once_signed_in,
            one_escape_closes_the_ci_list_before_the_dialog,
        ],
    );
}
