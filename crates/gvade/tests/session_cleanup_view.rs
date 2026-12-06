//! The cleanup view's listing (T7 done-when 19, read only): headless over the model, on temp repos.

#[path = "../../gvade-core/tests/common/mod.rs"]
mod common;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::time::SystemTime;

use common::*;
use gvade::model::Model;
use gvade_core::agent::acp::{
    PermissionOption, PermissionOptionKind, RequestPermissionRequest, SessionId, ToolCallUpdate,
    ToolCallUpdateFields,
};
use gvade_core::agent::permission::{PermissionDesk, PermissionPolicy};
use gvade_core::agent::{Agent, AgentError, AgentEvent};
use gvade_core::git::GitCli;
use gvade_core::session::cleanup::{Merged, Uncommitted, Unpushed, UnrecordedKind};
use gvade_core::session::{LiveSession, SessionRecord, SessionState, create_session};
use gvade_core::state::{AppState, StateFile};
use gvade_core::workspace::Workspace;

fn record(root: &Path, name: &str, ended: bool) -> SessionRecord {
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
        ended: ended.then_some(SystemTime::UNIX_EPOCH),
        state: ended.then_some(SessionState::Ended),
        agent_session_id: None,
    }
}

struct Idle;

impl Agent for Idle {
    fn start_session(
        &mut self,
        _: &Path,
        _: Arc<dyn PermissionPolicy>,
    ) -> Result<Receiver<AgentEvent>, AgentError> {
        Err(AgentError::AlreadyStarted)
    }
    fn session_id(&self) -> Option<SessionId> {
        None
    }
    fn prompt(&mut self, _: &str) -> Result<(), AgentError> {
        Ok(())
    }
    fn cancel(&mut self) -> Result<(), AgentError> {
        Ok(())
    }
    fn close(&mut self) -> Result<(), AgentError> {
        Ok(())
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

/// A model with the workspace open and these records saved in its state file.
fn model_with(root: &Path, records: Vec<SessionRecord>, file: &Path) -> Model {
    let mut state = AppState::default();
    for one in records {
        state.add_session(one);
    }
    let file = StateFile::at(file);
    file.save(&state).expect("saved");
    let mut model = Model::load(Arc::new(GitCli::default()), Some(file));
    model.open(root).expect("opens");
    settle(&mut model);
    model
}

fn setup(parent: &Path) -> PathBuf {
    let root = repo(parent, "project");
    Workspace::open(&GitCli::default(), &root)
        .expect("opens")
        .root
}

#[test]
fn ended_sessions_are_listed_with_branch_base_and_state() {
    let dir = scratch();
    let root = setup(dir.path());
    let remote = bare(dir.path(), "remote.git");
    git(
        &root,
        &["remote", "add", "origin", &remote.to_string_lossy()],
    );
    let merged = record(&root, "merged", true);
    let dirty = record(&root, "dirty", true);
    write(&dirty.worktree, "a.txt", "x\n");
    let unpushed = record(&root, "unpushed", true);
    write(&unpushed.worktree, "u.txt", "x\n");
    commit(&unpushed.worktree, "u");
    git(
        &unpushed.worktree,
        &["push", "--quiet", "-u", "origin", &unpushed.branch],
    );
    write(&unpushed.worktree, "v.txt", "x\n");
    commit(&unpushed.worktree, "v");
    let running = record(&root, "running", false);
    let base = merged.base_branch.clone().expect("base branch");
    let file = dir.path().join("state.json");
    let mut model = model_with(&root, vec![merged, dirty, unpushed], &file);
    let (_sender, receiver) = mpsc::channel();
    let live = LiveSession::new(
        &running.id,
        &root,
        &running.worktree,
        Box::new(Idle),
        receiver,
    );
    model.add_live_session(running, live);
    model.open_cleanup(&root);
    assert!(model.cleanup().expect("open").loading);
    settle(&mut model);
    let view = model.cleanup().expect("open");
    assert!(!view.loading);
    let names: Vec<&str> = view.rows.iter().map(|row| row.name.as_str()).collect();
    assert_eq!(names, ["merged", "dirty", "unpushed"]);
    let by = |name: &str| {
        view.rows
            .iter()
            .find(|row| row.name == name)
            .expect("row")
            .clone()
    };
    let one = by("merged");
    assert_eq!(one.base, base);
    assert_eq!(one.branch, "agent/merged");
    let status = one.status.expect("status");
    assert_eq!(status.merged, Merged::Yes);
    assert_eq!(status.uncommitted, Uncommitted::Clean);
    let status = by("dirty").status.expect("status");
    assert_eq!(status.uncommitted, Uncommitted::Dirty(1));
    let status = by("unpushed").status.expect("status");
    assert_eq!(status.merged, Merged::No);
    assert_eq!(status.unpushed, Unpushed::Commits(1));
}

#[test]
fn foreign_and_orphan_worktrees_are_listed_marked_and_recorded_ones_are_not() {
    let dir = scratch();
    let root = setup(dir.path());
    let mine = record(&root, "mine", true);
    let worktrees = root.join(".claude").join("worktrees");
    git(
        &root,
        &[
            "worktree",
            "add",
            "--quiet",
            "-b",
            "tool/x",
            &worktrees.join("other").to_string_lossy(),
        ],
    );
    std::fs::create_dir_all(worktrees.join("stray")).expect("dir");
    let file = dir.path().join("state.json");
    let mut model = model_with(&root, vec![mine], &file);
    model.open_cleanup(&root);
    settle(&mut model);
    let view = model.cleanup().expect("open");
    let mut found: Vec<(String, UnrecordedKind)> = view
        .unrecorded
        .iter()
        .map(|item| (item.name.clone(), item.kind))
        .collect();
    found.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(
        found,
        [
            ("other".to_owned(), UnrecordedKind::Foreign),
            ("stray".to_owned(), UnrecordedKind::Orphan)
        ]
    );
}

#[test]
fn a_session_of_another_workspace_is_not_listed_and_close_drops_the_view() {
    let dir = scratch();
    let root = setup(dir.path());
    let other = repo(dir.path(), "other");
    let other = Workspace::open(&GitCli::default(), &other)
        .expect("opens")
        .root;
    let here = record(&root, "here", true);
    let there = record(&other, "there", true);
    let file = dir.path().join("state.json");
    let mut model = model_with(&root, vec![here, there], &file);
    model.open_cleanup(&root);
    settle(&mut model);
    let names: Vec<String> = model
        .cleanup()
        .expect("open")
        .rows
        .iter()
        .map(|row| row.name.clone())
        .collect();
    assert_eq!(names, ["here"]);
    model.close_cleanup();
    assert!(model.cleanup().is_none());
}

fn two_workspaces(dir: &Path) -> (Model, PathBuf, PathBuf) {
    let root = setup(dir);
    let other = repo(dir, "other");
    let other = Workspace::open(&GitCli::default(), &other)
        .expect("opens")
        .root;
    let model = model_with(&root, Vec::new(), &dir.join("state.json"));
    (model, root, other)
}

#[test]
fn welcome_and_opening_a_repository_drop_the_view() {
    let dir = scratch();
    let (mut model, root, other) = two_workspaces(dir.path());
    model.open_cleanup(&root);
    assert!(model.cleanup().is_some());
    model.show_welcome();
    assert!(model.cleanup().is_none(), "welcome keeps the view");
    model.open_cleanup(&root);
    model.open(&other).expect("opens");
    assert!(model.cleanup().is_none(), "open keeps the view");
}

#[test]
fn opening_the_view_of_another_workspace_shows_that_workspace() {
    let dir = scratch();
    let (mut model, root, other) = two_workspaces(dir.path());
    model.open(&other).expect("opens");
    settle(&mut model);
    model.open_cleanup(&root);
    assert_eq!(model.state().active_workspace(), Some(root.as_path()));
    assert_eq!(model.cleanup().expect("open").root, root);
}

#[test]
fn a_digit_key_answers_nothing_while_the_view_or_a_dialog_is_open() {
    let dir = scratch();
    let root = setup(dir.path());
    let running = record(&root, "running", false);
    let mut model = model_with(&root, Vec::new(), &dir.path().join("state.json"));
    let (_sender, receiver) = mpsc::channel();
    let live = LiveSession::new(
        &running.id,
        &root,
        &running.worktree,
        Box::new(Idle),
        receiver,
    );
    let id = running.id.clone();
    model.add_live_session(running, live);
    let desk = PermissionDesk::new(model.requests(&id).policy());
    let request = RequestPermissionRequest::new(
        "s",
        ToolCallUpdate::new("t", ToolCallUpdateFields::new()),
        vec![PermissionOption::new(
            "allow",
            "Allow",
            PermissionOptionKind::AllowOnce,
        )],
    );
    desk.ask(&request, |_| {});
    let version = model
        .session_view(&id)
        .and_then(|view| view.permission)
        .expect("pending")
        .version;
    model.open_cleanup(&root);
    assert!(
        !model.answer_permission_key(&id, version, 0),
        "cleanup view"
    );
    model.close_cleanup();
    model.open_new_session(&root);
    assert!(!model.answer_permission_key(&id, version, 0), "new session");
    model.close_new_session();
    model.request_close(&root);
    assert!(
        !model.answer_permission_key(&id, version, 0),
        "close dialog"
    );
    model.cancel_close();
    assert!(model.answer_permission_key(&id, version, 0), "uncovered");
}
