//! Fetch and bringing in, against a bare `origin` (T11, done-when 6).

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc;

use common::{bare, commit, git, repo, scratch, write};
use gvade_core::git::GitCli;
use gvade_core::git::network::auth_failure;
use gvade_core::git::sync::{
    BringIn, Confirmation, SyncError, bring_in_protected, bring_in_upstream, fetch,
};
use gvade_core::interpreters::{Interpreter, Lookup, MissingInterpreter};
use gvade_core::job::{JobError, JobResult, Jobs};

fn add_remote(root: &Path, name: &str, url: &Path) {
    git(root, &["remote", "add", name, url.to_str().unwrap()]);
}

/// A repository whose `main` tracks `origin/main`, and a second clone-like repository that pushes to it.
fn pair(parent: &Path) -> (PathBuf, PathBuf) {
    let origin = bare(parent, "origin.git");
    let root = repo(parent, "work");
    add_remote(&root, "origin", &origin);
    git(&root, &["push", "--quiet", "-u", "origin", "main"]);
    let other = repo(parent, "other");
    add_remote(&other, "origin", &origin);
    git(&other, &["fetch", "--quiet", "origin"]);
    git(&other, &["reset", "--quiet", "--hard", "origin/main"]);
    (root, other)
}

fn publish(other: &Path, file: &str, content: &str) {
    write(other, file, content);
    commit(other, "theirs");
    git(other, &["push", "--quiet", "origin", "main"]);
}

fn head(root: &Path) -> String {
    git(root, &["rev-parse", "HEAD"])
}

fn fetched(root: &Path) -> JobResult {
    fetch(&GitCli::default(), &Jobs::new(), root, |_| {})
        .expect("a job")
        .wait()
}

fn fetch_error(root: &Path) -> SyncError {
    fetch(&GitCli::default(), &Jobs::new(), root, |_| {})
        .err()
        .expect("refused")
}

fn bring(root: &Path, confirmed: Confirmation) -> Result<BringIn, SyncError> {
    bring_in_upstream(&GitCli::default(), &Jobs::new(), root, confirmed, |_| {})
}

fn brought(root: &Path, confirmed: Confirmation) -> JobResult {
    match bring(root, confirmed).expect("a bring in") {
        BringIn::Started(job) => job.wait(),
        BringIn::Diverged { .. } => panic!("diverged"),
    }
}

fn bring_error(root: &Path) -> SyncError {
    bring(root, Confirmation::None).err().expect("refused")
}

fn protected(root: &Path, lookup: &Lookup) -> Result<JobResult, SyncError> {
    let git = GitCli::default();
    bring_in_protected(&git, &Jobs::new(), root, lookup, |_| {}).map(|job| job.wait())
}

/// Makes `root` a workflow repo whose `merge-main.py` says its arguments and refuses.
fn workflow_repo(root: &Path) {
    write(root, ".claude/gw.json", "{}\n");
    write(
        root,
        ".claude/gw/scripts/merge-main.py",
        "import sys\nprint('args', *sys.argv[1:])\nprint('merge-main: not today', file=sys.stderr)\nsys.exit(1)\n",
    );
    commit(root, "workflow");
}

#[test]
fn fetch_updates_the_remote_branches_and_does_not_prune() {
    let dir = scratch();
    let (root, other) = pair(dir.path());
    git(&other, &["push", "--quiet", "origin", "main:gone"]);
    assert!(fetched(&root).success());
    git(&other, &["push", "--quiet", "origin", "--delete", "gone"]);
    git(&root, &["config", "fetch.prune", "true"]);
    publish(&other, "new.txt", "new\n");
    let before = head(&root);
    assert!(fetched(&root).success());
    assert_eq!(git(&root, &["rev-parse", "origin/main"]), head(&other));
    git(&root, &["rev-parse", "--verify", "origin/gone"]);
    assert_eq!(head(&root), before);
}

#[test]
fn fetch_asks_the_upstream_remote_before_origin() {
    let dir = scratch();
    let (root, _) = pair(dir.path());
    let second = bare(dir.path(), "second.git");
    let theirs = repo(dir.path(), "theirs");
    add_remote(&theirs, "origin", &second);
    git(&theirs, &["push", "--quiet", "origin", "main"]);
    add_remote(&root, "up", &second);
    git(&root, &["config", "branch.main.remote", "up"]);
    git(&root, &["remote", "set-url", "origin", "/nowhere/at/all"]);
    assert!(fetched(&root).success());
    assert_eq!(git(&root, &["rev-parse", "up/main"]), head(&theirs));
}

#[test]
fn a_detached_head_or_a_local_upstream_fetches_origin() {
    let dir = scratch();
    let (root, other) = pair(dir.path());
    git(&root, &["switch", "--quiet", "--detach"]);
    publish(&other, "new.txt", "new\n");
    assert!(fetched(&root).success());
    assert_eq!(git(&root, &["rev-parse", "origin/main"]), head(&other));
    git(&root, &["switch", "--quiet", "-c", "topic"]);
    git(&root, &["branch", "--set-upstream-to", "main"]);
    publish(&other, "more.txt", "more\n");
    assert!(fetched(&root).success());
    assert_eq!(git(&root, &["rev-parse", "origin/main"]), head(&other));
}

#[test]
fn nothing_to_fetch_without_a_remote() {
    let dir = scratch();
    let root = repo(dir.path(), "work");
    let error = fetch_error(&root);
    assert!(matches!(error, SyncError::NoRemote), "{error}");
}

#[test]
fn a_refused_key_is_an_authentication_failure() {
    let dir = scratch();
    let root = repo(dir.path(), "work");
    git(
        &root,
        &["remote", "add", "origin", "git@example.invalid:a/b"],
    );
    let ssh = "echo 'git@host: Permission denied (publickey).' >&2; false";
    git(&root, &["config", "core.sshCommand", ssh]);
    git(&root, &["config", "ssh.variant", "ssh"]);
    let result = fetched(&root);
    assert!(!result.success());
    let failure = auth_failure(&result).expect("an authentication failure");
    assert!(failure.to_string().contains("gh auth login"), "{failure}");
}

#[test]
fn bring_in_fast_forwards() {
    let dir = scratch();
    let (root, other) = pair(dir.path());
    publish(&other, "new.txt", "new\n");
    assert!(fetched(&root).success());
    // No merge commit, whatever the person's `merge.ff` says.
    git(&root, &["config", "merge.ff", "false"]);
    assert!(brought(&root, Confirmation::None).success());
    assert_eq!(head(&root), head(&other));
    // Nothing more to bring in is no failure.
    assert!(brought(&root, Confirmation::None).success());
}

#[test]
fn diverged_branches_merge_only_once_confirmed() {
    let dir = scratch();
    let (root, other) = pair(dir.path());
    publish(&other, "theirs.txt", "theirs\n");
    write(&root, "ours.txt", "ours\n");
    commit(&root, "ours");
    assert!(fetched(&root).success());
    // A person who only fast-forwards by hand still gets the merge they confirm.
    git(&root, &["config", "merge.ff", "only"]);
    let before = head(&root);
    let answer = bring(&root, Confirmation::None).expect("an answer");
    assert!(matches!(
        answer,
        BringIn::Diverged {
            ahead: 1,
            behind: 1
        }
    ));
    assert_eq!(head(&root), before);
    assert!(brought(&root, Confirmation::Merge).success());
    assert_eq!(git(&root, &["rev-parse", "HEAD^1"]), before);
    assert_eq!(git(&root, &["rev-parse", "HEAD^2"]), head(&other));
}

#[test]
fn a_conflict_stays_in_progress_and_then_everything_is_refused() {
    let dir = scratch();
    let (root, other) = pair(dir.path());
    workflow_repo(&root);
    publish(&other, "readme.txt", "theirs\n");
    write(&root, "readme.txt", "ours\n");
    commit(&root, "ours");
    assert!(fetched(&root).success());
    let result = brought(&root, Confirmation::Merge);
    assert!(!result.success());
    let said = result.last_lines.join("\n");
    assert!(said.contains("CONFLICT"), "{said}");
    git(&root, &["rev-parse", "--verify", "MERGE_HEAD"]);
    for error in [
        fetch_error(&root),
        bring_error(&root),
        protected(&root, &Lookup::from_env()).expect_err("refused"),
    ] {
        assert!(matches!(error, SyncError::MergeInProgress), "{error}");
    }
}

#[test]
fn git_refusing_a_dirty_tree_is_in_the_result() {
    let dir = scratch();
    let (root, other) = pair(dir.path());
    publish(&other, "readme.txt", "theirs\n");
    assert!(fetched(&root).success());
    write(&root, "readme.txt", "uncommitted\n");
    let result = brought(&root, Confirmation::None);
    assert!(!result.success());
    let said = result.last_lines.join("\n");
    assert!(said.contains("would be overwritten by merge"), "{said}");
    assert_eq!(
        fs::read_to_string(root.join("readme.txt")).unwrap(),
        "uncommitted\n"
    );
}

#[test]
fn bringing_in_needs_a_branch_with_an_upstream_that_exists() {
    let dir = scratch();
    let (root, _) = pair(dir.path());
    git(&root, &["switch", "--quiet", "-c", "alone"]);
    let error = bring_error(&root);
    assert!(
        matches!(&error, SyncError::NoUpstream { branch } if branch == "alone"),
        "{error}"
    );
    git(&root, &["switch", "--quiet", "main"]);
    git(&root, &["update-ref", "-d", "refs/remotes/origin/main"]);
    let error = bring_error(&root);
    assert!(
        matches!(&error, SyncError::UpstreamGone { upstream } if upstream == "origin/main"),
        "{error}"
    );
    git(&root, &["switch", "--quiet", "--detach"]);
    let error = bring_error(&root);
    assert!(matches!(error, SyncError::Detached), "{error}");
}

#[test]
fn a_second_job_is_refused_naming_the_first() {
    let dir = scratch();
    let (root, _) = pair(dir.path());
    workflow_repo(&root);
    let client = GitCli::default();
    let jobs = Jobs::new();
    // Holds the workspace: its handler waits on the first line.
    let (release, held) = mpsc::channel::<()>();
    let command = client.network_command(&root, &["--version"]).unwrap();
    let first = jobs
        .start(&root, "push", command, move |_| {
            let _ = held.recv();
        })
        .unwrap();
    let busy = [
        fetch(&client, &jobs, &root, |_| {}).err(),
        bring_in_upstream(&client, &jobs, &root, Confirmation::None, |_| {}).err(),
        bring_in_protected(&client, &jobs, &root, &Lookup::from_env(), |_| {}).err(),
    ];
    drop(release);
    first.wait();
    for error in busy {
        let error = error.expect("refused");
        assert!(
            matches!(&error, SyncError::Job(JobError::Busy { running }) if running == "push"),
            "{error}"
        );
    }
}

#[test]
fn the_protected_branch_comes_in_through_merge_main_and_its_refusal_is_returned() {
    let dir = scratch();
    let root = repo(dir.path(), "work");
    workflow_repo(&root);
    let result = protected(&root, &Lookup::from_env()).expect("a job");
    assert_eq!(result.status.and_then(|status| status.code()), Some(1));
    assert_eq!(
        result.last_lines,
        ["args --root .", "merge-main: not today"]
    );
}

#[test]
fn only_a_workflow_repo_has_a_protected_branch_to_bring_in() {
    let dir = scratch();
    let root = repo(dir.path(), "work");
    let error = protected(&root, &Lookup::from_env()).expect_err("refused");
    assert!(matches!(error, SyncError::NotAWorkflowRepo), "{error}");
}

#[test]
fn without_python_the_protected_branch_is_not_brought_in_with_git() {
    let dir = scratch();
    let (root, other) = pair(dir.path());
    workflow_repo(&root);
    publish(&other, "new.txt", "new\n");
    assert!(fetched(&root).success());
    let before = head(&root);
    let error = protected(&root, &Lookup::default()).expect_err("refused");
    assert!(
        matches!(
            error,
            SyncError::Interpreter(MissingInterpreter(Interpreter::Python))
        ),
        "{error}"
    );
    assert_eq!(head(&root), before);
}

#[test]
fn the_protected_branch_is_not_merged_into_a_detached_head() {
    let dir = scratch();
    let root = repo(dir.path(), "work");
    workflow_repo(&root);
    git(&root, &["switch", "--quiet", "--detach"]);
    let error = protected(&root, &Lookup::from_env()).expect_err("refused");
    assert!(matches!(error, SyncError::Detached), "{error}");
}
