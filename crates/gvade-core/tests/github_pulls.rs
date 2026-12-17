//! Pull requests against a fake `gh`: this binary run again, mode `GVADE_FAKE_CHILD=pulls`. `FAKE_OUT` is what it
//! prints (`FAKE_OUT_CLOSED` / `FAKE_OUT_MERGED` for a call with that `--state`), `FAKE_ERR` and `FAKE_EXIT` its
//! failure. Every call appends its arguments to the file `FAKE_LOG`.

#[allow(dead_code)]
mod harness;

use std::env;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process;

use gvade_core::github::pulls::{
    CheckState, Mergeable, PullFilter, PullState, ReviewDecision, for_branch, list, view,
};
use gvade_core::github::{Cancel, Gh, GhError, Repo};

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
    if mode != "pulls" {
        process::exit(99);
    }
    let has = |a: &str, b: &str| args.windows(2).any(|w| w[0] == a && w[1] == b);
    let out = if has("--state", "closed") {
        var("FAKE_OUT_CLOSED")
    } else if has("--state", "merged") {
        var("FAKE_OUT_MERGED")
    } else {
        var("FAKE_OUT")
    };
    print!("{out}");
    eprint!("{}", var("FAKE_ERR"));
    process::exit(var("FAKE_EXIT").parse().unwrap_or(0));
}

fn repo() -> Repo {
    Repo {
        owner: "me".into(),
        name: "app".into(),
    }
}

fn gh() -> Gh {
    Gh::with_program(env::current_exe().unwrap()).with_env("GVADE_FAKE_CHILD", "pulls")
}

fn log_path(name: &str) -> PathBuf {
    env::temp_dir().join(format!("gvade-fake-pulls-{}-{name}.log", process::id()))
}

fn pull(number: u64, state: &str, updated: &str, head_owner: &str, branch: &str) -> String {
    format!(
        r#"{{"number":{number},"title":"t{number}","author":{{"login":"ana"}},"headRefName":"{branch}","baseRefName":"main","isDraft":false,"state":"{state}","reviewDecision":"APPROVED","updatedAt":"{updated}","headRepository":{{"name":"app"}},"headRepositoryOwner":{{"login":"{head_owner}"}},"statusCheckRollup":[{{"__typename":"CheckRun","name":"a","status":"COMPLETED","conclusion":"SUCCESS"}},{{"__typename":"CheckRun","name":"b","status":"IN_PROGRESS","conclusion":""}}]}}"#
    )
}

fn list_open_reads_every_field_and_asks_for_50_by_update() {
    let log = log_path("open");
    let json = format!(
        "[{}]",
        pull(7, "OPEN", "2026-12-01T10:00:00Z", "me", "feat")
    );
    let got = list(
        &gh().with_env("FAKE_OUT", json).with_env("FAKE_LOG", &log),
        &repo(),
        PullFilter::Open,
        &Cancel::new(),
    )
    .unwrap();
    let ran = fs::read_to_string(&log).unwrap();
    let _ = fs::remove_file(&log);
    assert!(ran.contains("pr list"), "{ran}");
    assert!(ran.contains("--limit 50"), "{ran}");
    assert!(ran.contains("--state open"), "{ran}");
    assert!(ran.contains("sort:updated-desc"), "{ran}");
    assert!(ran.contains("-R me/app"), "{ran}");
    assert!(ran.contains("--json"), "{ran}");
    let p = &got[0];
    assert_eq!(
        (p.number, p.title.as_str(), p.author.as_str()),
        (7, "t7", "ana")
    );
    assert_eq!((p.head.as_str(), p.base.as_str()), ("feat", "main"));
    assert!(!p.draft);
    assert_eq!(p.state, PullState::Open);
    assert_eq!(p.review, ReviewDecision::Approved);
    assert_eq!(p.checks.passed, 1);
    assert_eq!(p.checks.pending, 1);
    assert_eq!(p.checks.total(), 2);
}

fn closed_and_merged_are_two_calls_merged_by_date_and_cut_at_50() {
    let log = log_path("closed");
    let closed: Vec<String> = (1..=40)
        .map(|n| {
            pull(
                n,
                "CLOSED",
                &format!("2026-11-{:02}T10:00:00Z", n % 28 + 1),
                "me",
                "x",
            )
        })
        .collect();
    let merged: Vec<String> = (100..=140)
        .map(|n| {
            pull(
                n,
                "MERGED",
                &format!("2026-10-{:02}T10:00:00Z", n % 28 + 1),
                "me",
                "y",
            )
        })
        .collect();
    let got = list(
        &gh()
            // Like the real `gh`, `--state closed` includes the merged ones.
            .with_env(
                "FAKE_OUT_CLOSED",
                format!("[{},{}]", closed.join(","), merged.join(",")),
            )
            .with_env("FAKE_OUT_MERGED", format!("[{}]", merged.join(",")))
            .with_env("FAKE_LOG", &log),
        &repo(),
        PullFilter::ClosedAndMerged,
        &Cancel::new(),
    )
    .unwrap();
    let ran = fs::read_to_string(&log).unwrap();
    let _ = fs::remove_file(&log);
    assert!(
        ran.contains("--state closed") && ran.contains("--state merged"),
        "{ran}"
    );
    assert_eq!(got.len(), 50);
    let mut numbers: Vec<u64> = got.iter().map(|p| p.number).collect();
    numbers.sort_unstable();
    numbers.dedup();
    assert_eq!(numbers.len(), 50, "a pull request is listed twice");
    assert!(got.windows(2).all(|w| w[0].updated_at >= w[1].updated_at));
    assert!(got.iter().any(|p| p.state == PullState::Merged));
    assert!(got.iter().any(|p| p.state == PullState::Closed));
}

fn an_empty_list_is_empty_but_garbage_and_failures_are_errors() {
    let run = |gh: Gh| list(&gh, &repo(), PullFilter::Open, &Cancel::new());
    assert_eq!(run(gh().with_env("FAKE_OUT", "[]")), Ok(vec![]));
    for bad in [
        "",
        "not json",
        "{}",
        r#"[{"title":"no number"}]"#,
        r#"{"a":1}"#,
    ] {
        let out = run(gh().with_env("FAKE_OUT", bad));
        assert!(matches!(out, Err(GhError::Other(_))), "{bad:?}: {out:?}");
    }
    let out = run(gh()
        .with_env("FAKE_ERR", "error connecting to api.github.com")
        .with_env("FAKE_EXIT", "1"));
    assert_eq!(out, Err(GhError::NoNetwork));
    let out = run(gh()
        .with_env(
            "FAKE_ERR",
            "To get started with GitHub CLI, please run: gh auth login",
        )
        .with_env("FAKE_EXIT", "4"));
    assert_eq!(out, Err(GhError::NotSignedIn));
}

fn null_fields_are_tolerated() {
    let json = r#"[{"number":3,"title":null,"author":null,"statusCheckRollup":null,"reviewDecision":"","headRepository":null,"isDraft":null}]"#;
    let got = list(
        &gh().with_env("FAKE_OUT", json),
        &repo(),
        PullFilter::Open,
        &Cancel::new(),
    )
    .unwrap();
    assert_eq!(got[0].number, 3);
    assert_eq!(got[0].review, ReviewDecision::None);
    assert_eq!(got[0].checks.total(), 0);
}

fn one_pull_request_has_checks_durations_commits_files_and_a_conflict() {
    let log = log_path("view");
    let mut base = pull(9, "OPEN", "2026-12-02T10:00:00Z", "me", "feat");
    base.pop();
    let json = format!(
        r#"{base},"body":"What\nit does","url":"https://github.com/me/app/pull/9","mergeable":"CONFLICTING","commits":[{{"oid":"abc123","messageHeadline":"first"}}],"files":[{{"path":"src/a.rs","additions":3,"deletions":1}}]}}"#
    );
    let json = json.replace(
        r#""statusCheckRollup":[{"__typename":"CheckRun","name":"a","status":"COMPLETED","conclusion":"SUCCESS"}"#,
        r#""statusCheckRollup":[{"__typename":"CheckRun","name":"a","status":"COMPLETED","conclusion":"FAILURE","startedAt":"2026-12-02T10:00:00Z","completedAt":"2026-12-02T10:01:05Z","detailsUrl":"https://github.com/me/app/runs/1"},{"__typename":"StatusContext","context":"ci/x","state":"SUCCESS","targetUrl":"https://ci/x"}"#,
    );
    let got = view(
        &gh().with_env("FAKE_OUT", json).with_env("FAKE_LOG", &log),
        &repo(),
        9,
        &Cancel::new(),
    )
    .unwrap();
    let ran = fs::read_to_string(&log).unwrap();
    let _ = fs::remove_file(&log);
    assert!(ran.starts_with("pr view 9 --json"), "{ran}");
    assert!(ran.contains("-R me/app"), "{ran}");
    assert_eq!(got.mergeable, Mergeable::Conflicting);
    assert_eq!(got.body, "What\nit does");
    assert_eq!(got.commits[0].sha, "abc123");
    assert_eq!(got.files[0].path, "src/a.rs");
    assert_eq!((got.files[0].additions, got.files[0].deletions), (3, 1));
    assert_eq!(got.checks.len(), 3);
    assert_eq!(got.checks[0].state, CheckState::Failed);
    assert_eq!(got.checks[0].seconds, Some(65));
    assert_eq!(
        got.checks[0].url.as_deref(),
        Some("https://github.com/me/app/runs/1")
    );
    assert_eq!(got.checks[1].name, "ci/x");
    assert_eq!(got.checks[1].state, CheckState::Passed);
    assert_eq!(got.checks[2].state, CheckState::Pending);
    assert_eq!(got.summary.checks.failed, 1);
    let bad = view(&gh().with_env("FAKE_OUT", "[]"), &repo(), 9, &Cancel::new());
    assert!(matches!(bad, Err(GhError::Other(_))), "{bad:?}");
    let missing = view(
        &gh()
            .with_env("FAKE_ERR", "GraphQL: Could not resolve to a PullRequest")
            .with_env("FAKE_EXIT", "1"),
        &repo(),
        9,
        &Cancel::new(),
    );
    assert_eq!(missing, Err(GhError::NoPermissionOrNotFound));
}

fn the_branch_lookup_ignores_a_forks_branch_of_the_same_name() {
    let log = log_path("branch");
    let fork = pull(5, "OPEN", "2026-12-03T10:00:00Z", "stranger", "feat");
    let own = pull(6, "OPEN", "2026-12-01T10:00:00Z", "me", "feat");
    let find = |out: String| {
        for_branch(
            &gh().with_env("FAKE_OUT", out).with_env("FAKE_LOG", &log),
            &repo(),
            "feat",
            &Cancel::new(),
        )
    };
    let got = find(format!("[{fork},{own}]")).unwrap();
    assert_eq!(got.map(|p| p.number), Some(6));
    let ran = fs::read_to_string(&log).unwrap();
    let _ = fs::remove_file(&log);
    assert!(
        ran.contains("--head feat") && ran.contains("--state open"),
        "{ran}"
    );
    assert_eq!(find(format!("[{fork}]")).unwrap(), None);
    // A head repo GitHub does not say (deleted fork) is not a match.
    let unknown =
        r#"[{"number":8,"headRefName":"feat","headRepository":null,"headRepositoryOwner":null}]"#;
    assert_eq!(find(unknown.into()).unwrap(), None);
    assert_eq!(find("[]".into()).unwrap(), None);
    assert!(matches!(find("oops".into()), Err(GhError::Other(_))));
}

fn main() {
    harness::main(
        fake_gh,
        tests![
            list_open_reads_every_field_and_asks_for_50_by_update,
            closed_and_merged_are_two_calls_merged_by_date_and_cut_at_50,
            an_empty_list_is_empty_but_garbage_and_failures_are_errors,
            null_fields_are_tolerated,
            one_pull_request_has_checks_durations_commits_files_and_a_conflict,
            the_branch_lookup_ignores_a_forks_branch_of_the_same_name,
        ],
    );
}
