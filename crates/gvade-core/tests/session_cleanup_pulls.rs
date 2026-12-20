//! T12 A6 (Q-318): a session branch outside its base counts as merged when a merged pull request into that base has
//! its tip as head. A fake `gh`: this binary run again, mode `GVADE_FAKE_CHILD=pulls`; `FAKE_OUT` is what it prints,
//! `FAKE_ERR` and `FAKE_EXIT` its failure, `FAKE_LOG` a file its arguments are appended to.

mod common;
#[allow(dead_code)]
mod harness;

use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process;
use std::time::SystemTime;

use common::*;
use gvade_core::git::GitCli;
use gvade_core::github::{Cancel, Gh, Repo};
use gvade_core::session::cleanup::{
    Merged, PullMerge, PullRemoval, Refusal, merged_by_pull, remove_with_pulls, status,
    status_with_pulls,
};
use gvade_core::session::{SessionRecord, SessionState, create_session};

const OURS: u32 = 4242;

fn fake_gh(mode: &str) {
    let var = |name: &str| env::var(name).unwrap_or_default();
    if let Ok(log) = env::var("FAKE_LOG") {
        let args: Vec<String> = env::args().skip(1).collect();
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
    print!("{}", var("FAKE_OUT"));
    eprint!("{}", var("FAKE_ERR"));
    process::exit(var("FAKE_EXIT").parse().unwrap_or(0));
}

fn cli() -> GitCli {
    GitCli::default()
}

fn repo_here() -> Repo {
    Repo {
        owner: "me".into(),
        name: "app".into(),
    }
}

fn gh(out: &str) -> Gh {
    Gh::with_program(env::current_exe().unwrap())
        .with_env("GVADE_FAKE_CHILD", "pulls")
        .with_env("FAKE_OUT", out)
}

fn made(root: &Path, name: &str) -> SessionRecord {
    let session = create_session(&cli(), root, name).expect("created");
    SessionRecord {
        id: format!("id-{name}"),
        name: name.to_owned(),
        agent: "claude".to_owned(),
        workspace_root: root.to_path_buf(),
        worktree: session.worktree,
        branch: session.branch,
        base_commit: session.base_commit,
        base_branch: session.base_branch,
        created: SystemTime::UNIX_EPOCH,
        ended: Some(SystemTime::UNIX_EPOCH),
        state: Some(SessionState::Ended),
        agent_session_id: None,
    }
}

/// A session with one commit whose base then moved on without it (as a squash merge leaves it). When `pushed`, the
/// branch is on `origin` with its upstream set. Returns the record and its tip.
fn squashed(parent: &Path, pushed: bool) -> (SessionRecord, String) {
    let root = repo(parent, "p");
    let remote = bare(parent, "remote.git");
    git(
        &root,
        &["remote", "add", "origin", &remote.to_string_lossy()],
    );
    let record = made(&root, "s1");
    write(&record.worktree, "a.txt", "work\n");
    commit(&record.worktree, "a.txt");
    if pushed {
        git(
            &record.worktree,
            &["push", "--quiet", "-u", "origin", &record.branch],
        );
    }
    write(&root, "squash.txt", "the squashed copy\n");
    commit(&root, "squash.txt");
    let tip = git(&root, &["rev-parse", &record.branch]).trim().to_owned();
    (record, tip)
}

fn pull(oid: &str, base: &str, branch: &str, owner: &str) -> String {
    format!(
        r#"[{{"number":9,"headRefName":"{branch}","baseRefName":"{base}","headRefOid":"{oid}","headRepository":{{"name":"app"}},"headRepositoryOwner":{{"login":"{owner}"}}}}]"#
    )
}

fn base_of(record: &SessionRecord) -> String {
    record.base_branch.clone().expect("a base branch")
}

fn log_path(name: &str) -> PathBuf {
    env::temp_dir().join(format!("gvade-fake-cleanup-{}-{name}.log", process::id()))
}

fn branch_exists(root: &Path, branch: &str) -> bool {
    try_git(root, &["rev-parse", "--verify", "--quiet", branch])
        .status
        .success()
}

fn merged_pull_with_the_same_tip_counts_as_merged_and_goes_with_branch_d() {
    let scratch = scratch();
    let (record, tip) = squashed(scratch.path(), true);
    let log = log_path("same");
    let json = pull(&tip, &base_of(&record), &record.branch, "me");
    let fake = gh(&json).with_env("FAKE_LOG", &log);
    assert_eq!(status(&cli(), &record).unwrap().merged, Merged::No);
    let got = status_with_pulls(&cli(), &record, &fake, &repo_here(), &Cancel::new()).unwrap();
    assert_eq!(got.merged, Merged::Yes);
    let ran = fs::read_to_string(&log).unwrap();
    let _ = fs::remove_file(&log);
    assert!(ran.contains("--state merged"), "{ran}");
    assert!(
        ran.contains(&format!("--base {}", base_of(&record))),
        "{ran}"
    );
    assert!(ran.contains(&format!("--head {}", record.branch)), "{ran}");
    assert!(ran.contains("-R me/app"), "{ran}");
    let out = remove_with_pulls(&cli(), &record, OURS, &fake, &repo_here(), &Cancel::new());
    assert_eq!(out.unwrap(), PullRemoval::Removed);
    assert!(!record.worktree.exists());
    assert!(!branch_exists(&record.workspace_root, &record.branch));
}

fn a_branch_git_refuses_to_delete_stays_and_the_result_says_so_never_dash_d() {
    let scratch = scratch();
    // Not pushed: no upstream, and the base's HEAD lacks the commit, so `branch -d` refuses.
    let (record, tip) = squashed(scratch.path(), false);
    let json = pull(&tip, &base_of(&record), &record.branch, "me");
    let out = remove_with_pulls(
        &cli(),
        &record,
        OURS,
        &gh(&json),
        &repo_here(),
        &Cancel::new(),
    );
    match out.unwrap() {
        PullRemoval::BranchKept { reason } => {
            assert!(reason.contains("not fully merged"), "{reason}");
        }
        other => panic!("expected the branch kept, got {other:?}"),
    }
    assert!(!record.worktree.exists());
    // `-D` would have deleted it.
    assert!(branch_exists(&record.workspace_root, &record.branch));
}

fn a_tip_that_moved_after_the_pull_request_is_not_merged() {
    let scratch = scratch();
    let (record, tip) = squashed(scratch.path(), true);
    write(&record.worktree, "later.txt", "after the merge\n");
    commit(&record.worktree, "later.txt");
    let json = pull(&tip, &base_of(&record), &record.branch, "me");
    let fake = gh(&json);
    let cancel = Cancel::new();
    let now = merged_by_pull(&cli(), &record, &fake, &repo_here(), &cancel).unwrap();
    assert_eq!(now, PullMerge::NotMerged);
    let out = remove_with_pulls(&cli(), &record, OURS, &fake, &repo_here(), &cancel).unwrap();
    assert!(
        matches!(&out, PullRemoval::Refused(r) if r.contains(&Refusal::NotMerged)),
        "{out:?}"
    );
    assert!(record.worktree.exists());
}

fn a_pull_request_into_another_base_or_from_a_fork_is_not_merged() {
    let scratch = scratch();
    let (record, tip) = squashed(scratch.path(), true);
    let other_base = pull(&tip, "release", &record.branch, "me");
    let fork = pull(&tip, &base_of(&record), &record.branch, "someone-else");
    let other_branch = pull(&tip, &base_of(&record), "another", "me");
    for json in [other_base, fork, other_branch] {
        let got = merged_by_pull(&cli(), &record, &gh(&json), &repo_here(), &Cancel::new());
        assert_eq!(got.unwrap(), PullMerge::NotMerged, "{json}");
        let got = status_with_pulls(&cli(), &record, &gh(&json), &repo_here(), &Cancel::new());
        assert_eq!(got.unwrap().merged, Merged::No, "{json}");
    }
}

fn when_github_cannot_be_read_the_session_stays_not_merged() {
    let scratch = scratch();
    let (record, tip) = squashed(scratch.path(), true);
    let good = pull(&tip, &base_of(&record), &record.branch, "me");
    let no_oid = good.replace("headRefOid", "other");
    let signed_out = gh("").with_env("FAKE_EXIT", "4").with_env(
        "FAKE_ERR",
        "To get started with GitHub CLI, please run:  gh auth login",
    );
    let broken = [
        gh("not json"),
        gh(&no_oid),
        signed_out,
        Gh::with_program(scratch.path().join("no-such-gh")),
    ];
    for fake in &broken {
        let got = merged_by_pull(&cli(), &record, fake, &repo_here(), &Cancel::new());
        assert_eq!(got.unwrap(), PullMerge::Unknown);
        let got = status_with_pulls(&cli(), &record, fake, &repo_here(), &Cancel::new());
        assert_eq!(got.unwrap().merged, Merged::No);
        let out = remove_with_pulls(&cli(), &record, OURS, fake, &repo_here(), &Cancel::new());
        assert!(
            matches!(&out, Ok(PullRemoval::Refused(r)) if r.contains(&Refusal::NotMerged)),
            "{out:?}"
        );
    }
    assert!(record.worktree.exists());
    assert!(branch_exists(&record.workspace_root, &record.branch));
}

fn uncommitted_changes_still_refuse_a_merged_pull_request() {
    let scratch = scratch();
    let (record, tip) = squashed(scratch.path(), true);
    write(&record.worktree, "dirty.txt", "not committed\n");
    let json = pull(&tip, &base_of(&record), &record.branch, "me");
    let out = remove_with_pulls(
        &cli(),
        &record,
        OURS,
        &gh(&json),
        &repo_here(),
        &Cancel::new(),
    );
    assert!(
        matches!(&out, Ok(PullRemoval::Refused(r)) if r.contains(&Refusal::Uncommitted { files: 1 })),
        "{out:?}"
    );
    assert!(record.worktree.exists());
}

fn main() {
    harness::main(
        fake_gh,
        tests![
            merged_pull_with_the_same_tip_counts_as_merged_and_goes_with_branch_d,
            a_branch_git_refuses_to_delete_stays_and_the_result_says_so_never_dash_d,
            a_tip_that_moved_after_the_pull_request_is_not_merged,
            a_pull_request_into_another_base_or_from_a_fork_is_not_merged,
            when_github_cannot_be_read_the_session_stays_not_merged,
            uncommitted_changes_still_refuse_a_merged_pull_request,
        ],
    );
}
