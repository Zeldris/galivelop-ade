//! The cleanup view with a pull request as a second source of "merged" (T12 B5, done-when 7 and 13), headless over the
//! model, on temp repos and against a fake `gh`: this binary run again. `FAKE_MERGED` is what `pr list --state
//! merged` prints; `FAKE_EXIT` and `FAKE_ERR` make every call fail; every call is appended to `FAKE_LOG`.

#[path = "../../gvade-core/tests/common/mod.rs"]
mod common;
#[allow(dead_code)]
mod harness;

use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process;
use std::sync::Arc;
use std::time::SystemTime;

use common::*;
use gvade::model::Model;
use gvade::strings;
use gvade_core::git::GitCli;
use gvade_core::github::Gh;
use gvade_core::session::cleanup::Merged;
use gvade_core::session::{SessionRecord, SessionState, create_session};
use gvade_core::state::{AppState, StateFile};
use gvade_core::workspace::Workspace;

fn fake(mode: &str) {
    let var = |name: &str| env::var(name).unwrap_or_default();
    assert_eq!(mode, "gh");
    let joined = env::args().skip(1).collect::<Vec<_>>().join(" ");
    if let Ok(log) = env::var("FAKE_LOG") {
        let mut file = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(log)
            .unwrap();
        writeln!(file, "{joined}").unwrap();
    }
    let code: i32 = var("FAKE_EXIT").parse().unwrap_or(0);
    if code != 0 {
        eprint!("{}", var("FAKE_ERR"));
        process::exit(code);
    }
    print!("{}", var("FAKE_MERGED"));
}

fn record(root: &Path, name: &str) -> SessionRecord {
    let created = create_session(&GitCli::default(), root, name).expect("created");
    SessionRecord {
        id: format!("id-{name}"),
        name: name.to_owned(),
        agent: "fake".to_owned(),
        workspace_root: root.to_path_buf(),
        worktree: created.worktree,
        branch: created.branch,
        base_commit: created.base_commit,
        base_branch: created.base_branch,
        created: SystemTime::UNIX_EPOCH,
        ended: Some(SystemTime::UNIX_EPOCH),
        state: Some(SessionState::Ended),
        agent_session_id: None,
    }
}

fn settle(model: &mut Model) {
    while model.has_jobs() {
        for job in model.take_jobs() {
            let outcome = std::thread::spawn(move || job.run()).join().expect("job");
            model.apply(outcome);
        }
    }
}

/// What the fake `gh` says GitHub merged: `number` from `branch` into `base` at `tip`.
fn merged_list(number: u64, branch: &str, base: &str, tip: &str) -> String {
    format!(
        r#"[{{"number":{number},"headRefName":"{branch}","baseRefName":"{base}","headRefOid":"{tip}","headRepository":{{"name":"app"}},"headRepositoryOwner":{{"login":"me"}}}}]"#
    )
}

fn gh_with(merged: &str) -> Gh {
    Gh::with_program(env::current_exe().unwrap())
        .with_env("GVADE_FAKE_CHILD", "gh")
        .with_env("FAKE_MERGED", merged)
}

struct Scene {
    _dir: tempfile::TempDir,
    root: PathBuf,
    one: SessionRecord,
    tip: String,
    model: Model,
    file: PathBuf,
}

/// A workspace whose origin is on github.com and an ended session `one` with a commit its base does not have (as a
/// squash merge leaves it). With `upstream`, the branch is also on another remote, so `git branch -d` accepts it.
fn scene(upstream: bool) -> Scene {
    let dir = scratch();
    let root = repo(dir.path(), "project");
    let root = Workspace::open(&GitCli::default(), &root)
        .expect("opens")
        .root;
    git(
        &root,
        &["remote", "add", "origin", "https://github.com/me/app.git"],
    );
    let one = record(&root, "one");
    write(&one.worktree, "a.txt", "x\n");
    commit(&one.worktree, "a");
    if upstream {
        let remote = bare(dir.path(), "backup.git");
        git(
            &root,
            &["remote", "add", "backup", &remote.to_string_lossy()],
        );
        git(
            &one.worktree,
            &["push", "--quiet", "-u", "backup", &one.branch],
        );
    }
    let tip = git(&root, &["rev-parse", &one.branch]).trim().to_owned();
    let file = dir.path().join("state.json");
    let mut state = AppState::default();
    state.add_session(one.clone());
    let state_file = StateFile::at(&file);
    state_file.save(&state).expect("saved");
    let mut model = Model::load(Arc::new(GitCli::default()), Some(state_file));
    model.open(&root).expect("opens");
    settle(&mut model);
    Scene {
        _dir: dir,
        root,
        one,
        tip,
        model,
        file,
    }
}

fn base_of(scene: &Scene) -> String {
    scene.one.base_branch.clone().expect("base branch")
}

fn branches(root: &Path) -> String {
    git(root, &["branch", "--list", "agent/*"])
}

fn open(scene: &mut Scene) {
    scene.model.open_cleanup(&scene.root.clone());
    settle(&mut scene.model);
}

fn pr_merged(scene: &Scene) -> Gh {
    gh_with(&merged_list(
        7,
        &scene.one.branch,
        &base_of(scene),
        &scene.tip,
    ))
}

fn a_branch_merged_by_a_pull_request_says_so_and_is_removed_with_branch_d() {
    let mut scene = scene(true);
    let gh = pr_merged(&scene);
    scene.model.set_gh(gh);
    open(&mut scene);
    let view = scene.model.cleanup().expect("open");
    assert!(view.error.is_none());
    let row = &view.rows[0];
    assert_eq!(row.pull, Some(7));
    let status = row.status.as_ref().expect("status");
    assert_eq!(status.merged, Merged::Yes);
    let words = strings::cleanup_state_pulled(status, 7);
    assert!(words.starts_with("merged by PR #7, "), "{words}");
    let id = scene.one.id.clone();
    scene.model.remove_session(&id);
    settle(&mut scene.model);
    let view = scene.model.cleanup().expect("open");
    assert!(view.rows.is_empty(), "{:?}", view.rows);
    assert!(view.refused.is_none() && view.confirm.is_none());
    assert_eq!(branches(&scene.root), "", "git branch -d took the branch");
    assert!(!scene.one.worktree.exists());
    let saved = fs::read_to_string(&scene.file).unwrap();
    assert!(!saved.contains(&scene.one.id), "the record is forgotten");
}

fn when_git_refuses_branch_d_the_branch_stays_and_the_result_says_why() {
    // No upstream and not in the checkout's HEAD: `git branch -d` refuses, as after a squash merge.
    let mut scene = scene(false);
    let gh = pr_merged(&scene);
    scene.model.set_gh(gh);
    open(&mut scene);
    assert_eq!(scene.model.cleanup().unwrap().rows[0].pull, Some(7));
    let id = scene.one.id.clone();
    scene.model.remove_session(&id);
    settle(&mut scene.model);
    let view = scene.model.cleanup().expect("open");
    let said = view.refused.clone().expect("the result says so");
    assert!(
        said.contains("branch was kept") && said.contains("not fully merged"),
        "{said}"
    );
    assert!(!scene.one.worktree.exists(), "the worktree went");
    assert!(
        branches(&scene.root).contains(&scene.one.branch),
        "the branch stays, never -D"
    );
}

fn github_unreadable_leaves_it_not_merged_with_no_error() {
    for failing in [
        // Not signed in, a network failure: `gh` exits with an error.
        gh_with("").with_env("FAKE_EXIT", "1").with_env(
            "FAKE_ERR",
            "To get started with GitHub CLI, please run:  gh auth login",
        ),
        // No `gh` at all.
        Gh::with_program("/nonexistent/gh"),
        // Unreadable output.
        gh_with("not json"),
    ] {
        let mut scene = scene(true);
        scene.model.set_gh(failing);
        open(&mut scene);
        let view = scene.model.cleanup().expect("open");
        assert!(view.error.is_none() && view.refused.is_none());
        let row = &view.rows[0];
        assert_eq!(row.pull, None);
        assert_eq!(row.status.as_ref().unwrap().merged, Merged::No);
        // Removing asks, as without GitHub.
        let id = scene.one.id.clone();
        scene.model.remove_session(&id);
        settle(&mut scene.model);
        let ask = scene
            .model
            .cleanup()
            .unwrap()
            .confirm
            .clone()
            .expect("asks");
        assert!(ask.text.contains("not in its base"), "{}", ask.text);
        assert!(scene.one.worktree.exists());
    }
}

fn a_branch_really_merged_by_git_is_unchanged_and_github_is_not_asked() {
    let mut scene = scene(true);
    git(
        &scene.root,
        &["merge", "--quiet", "--ff-only", &scene.one.branch],
    );
    let log = scene._dir.path().join("gh.log");
    let gh = pr_merged(&scene).with_env("FAKE_LOG", &log);
    scene.model.set_gh(gh);
    open(&mut scene);
    let row = &scene.model.cleanup().unwrap().rows[0];
    assert_eq!(row.pull, None);
    assert_eq!(row.status.as_ref().unwrap().merged, Merged::Yes);
    // The model's own reads of the workspace are there; the merged-pull-request question is not.
    let asked = fs::read_to_string(&log).unwrap_or_default();
    assert!(!asked.contains("--state merged"), "asked GitHub: {asked}");
    let id = scene.one.id.clone();
    scene.model.remove_session(&id);
    settle(&mut scene.model);
    assert_eq!(branches(&scene.root), "");
    assert!(scene.model.cleanup().unwrap().rows.is_empty());
}

fn a_stale_answer_is_dropped() {
    let mut scene = scene(true);
    let root = scene.root.clone();
    // The first read goes with a `gh` that finds nothing, the second with one that finds the pull request.
    scene.model.set_gh(gh_with("[]"));
    scene.model.open_cleanup(&root);
    let old = scene.model.take_jobs();
    let good = pr_merged(&scene);
    scene.model.set_gh(good);
    scene.model.open_cleanup(&root);
    let new = scene.model.take_jobs();
    for job in new.into_iter().chain(old) {
        let outcome = job.run();
        scene.model.apply(outcome);
    }
    settle(&mut scene.model);
    let view = scene.model.cleanup().expect("open");
    assert_eq!(view.rows[0].pull, Some(7), "the older answer did not win");
}

fn main() {
    harness::main(
        fake,
        tests![
            a_branch_merged_by_a_pull_request_says_so_and_is_removed_with_branch_d,
            when_git_refuses_branch_d_the_branch_stays_and_the_result_says_why,
            github_unreadable_leaves_it_not_merged_with_no_error,
            a_branch_really_merged_by_git_is_unchanged_and_github_is_not_asked,
            a_stale_answer_is_dropped,
        ],
    );
}
