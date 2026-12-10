//! The cleanup view (T7 done-when 9 and 19: listing, remove, forced remove, forget and unlock): headless over the
//! model, on temp repos.

#[path = "../../gvade-core/tests/common/mod.rs"]
mod common;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::time::SystemTime;

use common::*;
use gvade::model::{ChangeKind, Model};
use gvade::sessions::started_after;
use gvade_core::agent::acp::{
    PermissionOption, PermissionOptionKind, RequestPermissionRequest, SessionId, ToolCallUpdate,
    ToolCallUpdateFields,
};
use gvade_core::agent::permission::{PermissionDesk, PermissionPolicy};
use gvade_core::agent::{Agent, AgentError, AgentEvent};
use gvade_core::git::GitCli;
use gvade_core::session::cleanup::{Merged, Uncommitted, Unpushed, UnrecordedKind};
use gvade_core::session::lock::{lock_reason, locked_worktrees, process_start};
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

/// What is on the disk and in the records after a removal, or after none.
fn left(model: &Model, one: &SessionRecord, file: &Path) -> (bool, bool, bool, bool) {
    let branch = git(&one.workspace_root, &["branch", "--list", &one.branch]);
    let saved = StateFile::at(file).load().expect("loads").state;
    (
        one.worktree.exists(),
        !branch.trim().is_empty(),
        model.state().session(&one.id).is_some(),
        saved.session(&one.id).is_some(),
    )
}

const ALL_THERE: (bool, bool, bool, bool) = (true, true, true, true);
const ALL_GONE: (bool, bool, bool, bool) = (false, false, false, false);

fn kept_refs(root: &Path) -> String {
    git(
        root,
        &[
            "for-each-ref",
            "--format=%(refname) %(objectname)",
            "refs/gvade",
        ],
    )
    .trim()
    .to_owned()
}

/// The view open on one ended session, with a commit its base does not have when `ahead`.
fn viewing(dir: &Path, ahead: bool) -> (Model, SessionRecord, PathBuf) {
    let root = setup(dir);
    let one = record(&root, "one", true);
    if ahead {
        write(&one.worktree, "u.txt", "x\n");
        commit(&one.worktree, "u");
    }
    let file = dir.join("state.json");
    let mut model = model_with(&root, vec![one.clone()], &file);
    model.open_cleanup(&root);
    settle(&mut model);
    (model, one, file)
}

#[test]
fn a_clean_merged_session_is_removed_with_its_record() {
    let dir = scratch();
    let (mut model, one, file) = viewing(dir.path(), false);
    model.remove_session(&one.id);
    let jobs = model.take_jobs();
    model.remove_session(&one.id);
    assert!(!model.has_jobs(), "a second click does nothing");
    for job in jobs {
        let outcome = job.run();
        model.apply(outcome);
    }
    settle(&mut model);
    assert_eq!(left(&model, &one, &file), ALL_GONE);
    assert!(model.cleanup().expect("open").rows.is_empty());
    assert_eq!(kept_refs(&one.workspace_root), "");
}

#[test]
fn a_refused_removal_asks_and_cancel_keeps_everything() {
    let dir = scratch();
    let (mut model, one, file) = viewing(dir.path(), true);
    model.remove_session(&one.id);
    settle(&mut model);
    let ask = model
        .cleanup()
        .expect("open")
        .confirm
        .clone()
        .expect("asks");
    assert_eq!(ask.id, one.id);
    assert!(ask.text.contains("not in its base"), "{}", ask.text);
    assert!(ask.text.contains("refs/gvade/removed/one"), "{}", ask.text);
    model.escape_cleanup();
    assert!(model.cleanup().expect("open").confirm.is_none());
    model.confirm_removal(&one.id);
    settle(&mut model);
    assert_eq!(left(&model, &one, &file), ALL_THERE);
}

#[test]
fn a_confirmed_forced_removal_removes_and_keeps_the_ref() {
    let dir = scratch();
    let (mut model, one, file) = viewing(dir.path(), true);
    let tip = git(&one.worktree, &["rev-parse", "HEAD"]).trim().to_owned();
    model.remove_session(&one.id);
    settle(&mut model);
    model.confirm_removal("id-someone-else");
    settle(&mut model);
    assert_eq!(left(&model, &one, &file), ALL_THERE);
    model.confirm_removal(&one.id);
    // The person leaves before git answers: the removal still reaches the records, and no view comes back.
    model.close_cleanup();
    settle(&mut model);
    assert!(model.cleanup().is_none());
    assert_eq!(left(&model, &one, &file), ALL_GONE);
    assert_eq!(
        kept_refs(&one.workspace_root),
        format!("refs/gvade/removed/one {tip}")
    );
}

#[test]
fn another_lock_is_shown_and_never_forced() {
    for ahead in [false, true] {
        let dir = scratch();
        let (mut model, one, file) = viewing(dir.path(), ahead);
        let path = one.worktree.to_string_lossy().into_owned();
        git(
            &one.workspace_root,
            &["worktree", "lock", "--reason", "theirs", &path],
        );
        model.remove_session(&one.id);
        settle(&mut model);
        let view = model.cleanup().expect("open");
        assert!(view.confirm.is_none(), "no forced option (ahead {ahead})");
        let told = view.refused.clone().expect("told");
        assert!(told.contains("locked: theirs"), "{told}");
        model.confirm_removal(&one.id);
        settle(&mut model);
        assert_eq!(left(&model, &one, &file), ALL_THERE);
        assert_eq!(kept_refs(&one.workspace_root), "");
    }
}

#[test]
fn a_gone_worktree_is_forgotten_with_its_record() {
    let dir = scratch();
    let (mut model, one, file) = viewing(dir.path(), false);
    assert!(!model.cleanup().expect("open").rows[0].gone);
    model.forget_session(&one.id);
    assert!(model.state().session(&one.id).is_some(), "not gone: kept");
    std::fs::remove_dir_all(&one.worktree).expect("deleted");
    model.open_cleanup(&one.workspace_root);
    settle(&mut model);
    assert!(model.cleanup().expect("open").rows[0].gone);
    assert!(entry_listed(&one), "git still lists the gone worktree");
    model.forget_session(&one.id);
    let jobs = model.take_jobs();
    model.forget_session(&one.id);
    assert!(!model.has_jobs(), "a second click does nothing");
    assert!(
        model.state().session(&one.id).is_some(),
        "kept until git answers"
    );
    for job in jobs {
        let outcome = std::thread::spawn(move || job.run()).join().expect("job");
        model.apply(outcome);
    }
    assert!(model.state().session(&one.id).is_none());
    let saved = StateFile::at(&file).load().expect("loads").state;
    assert!(saved.session(&one.id).is_none());
    settle(&mut model);
    assert!(model.cleanup().expect("open").rows.is_empty());
    assert!(!entry_listed(&one), "git's entry is gone with the record");
    let branch = git(&one.workspace_root, &["branch", "--list", &one.branch]);
    assert!(!branch.trim().is_empty(), "the branch is kept");
}

/// Whether git lists the session's worktree (its folder may be gone).
fn entry_listed(one: &SessionRecord) -> bool {
    let name = one.worktree.file_name().expect("named").to_owned();
    git(&one.workspace_root, &["worktree", "list", "--porcelain"])
        .lines()
        .filter_map(|line| line.strip_prefix("worktree "))
        .any(|path| std::path::Path::new(path).file_name() == Some(name.as_os_str()))
}

/// The pid of a process that ran and is gone.
fn dead_pid() -> u32 {
    let mut child = std::process::Command::new("git")
        .arg("--version")
        .stdout(std::process::Stdio::null())
        .spawn()
        .expect("spawned");
    let pid = child.id();
    child.wait().expect("waited");
    pid
}

fn lock(one: &SessionRecord, reason: &str) {
    let path = one.worktree.to_string_lossy().into_owned();
    git(
        &one.workspace_root,
        &["worktree", "lock", "--reason", reason, &path],
    );
}

fn locks(one: &SessionRecord) -> usize {
    locked_worktrees(&GitCli::default(), &one.workspace_root)
        .expect("listed")
        .len()
}

#[test]
fn a_locked_gone_worktree_is_not_forgotten_until_unlocked() {
    let dir = scratch();
    let (mut model, one, _file) = viewing(dir.path(), false);
    lock(&one, &lock_reason(dead_pid(), &one.id));
    std::fs::remove_dir_all(&one.worktree).expect("deleted");
    model.open_cleanup(&one.workspace_root);
    settle(&mut model);
    model.forget_session(&one.id);
    settle(&mut model);
    let view = model.cleanup().expect("open");
    let told = view.refused.clone().expect("refused");
    assert!(told.contains("locked") && told.contains("unlock"), "{told}");
    assert!(model.state().session(&one.id).is_some(), "record kept");
    assert!(
        entry_listed(&one) && locks(&one) == 1,
        "entry and lock kept"
    );
    let stale = view.stale[0].worktree.clone();
    model.unlock_stale_lock(&stale);
    settle(&mut model);
    model.forget_session(&one.id);
    settle(&mut model);
    assert!(model.state().session(&one.id).is_none());
    assert!(!entry_listed(&one));
}

#[test]
fn a_stale_lock_is_offered_and_unlocked_once() {
    let dir = scratch();
    let (mut model, one, _file) = viewing(dir.path(), false);
    lock(&one, &lock_reason(dead_pid(), &one.id));
    model.open_cleanup(&one.workspace_root);
    settle(&mut model);
    let stale = model.cleanup().expect("open").stale.clone();
    assert_eq!(stale.len(), 1, "offered");
    assert_eq!(locks(&one), 1, "not unlocked on its own");
    model.unlock_stale_lock(&stale[0].worktree);
    assert!(model.unlocking());
    let jobs = model.take_jobs();
    model.unlock_stale_lock(&stale[0].worktree);
    assert!(!model.has_jobs(), "a second click does nothing");
    for job in jobs {
        let outcome = job.run();
        model.apply(outcome);
    }
    settle(&mut model);
    assert!(!model.unlocking());
    assert_eq!(locks(&one), 0);
    let view = model.cleanup().expect("open");
    assert!(view.stale.is_empty());
    assert!(view.refused.is_none());
}

#[test]
fn a_live_lock_is_not_offered() {
    let dir = scratch();
    let (mut model, one, _file) = viewing(dir.path(), false);
    lock(&one, &lock_reason(std::process::id(), &one.id));
    model.open_cleanup(&one.workspace_root);
    settle(&mut model);
    assert!(model.cleanup().expect("open").stale.is_empty());
    let worktree = one.worktree.clone();
    model.unlock_stale_lock(&worktree);
    assert!(!model.has_jobs());
    assert_eq!(locks(&one), 1);
}

#[test]
fn an_unlock_answer_is_dropped_after_reopening_the_view() {
    for reopen in [false, true] {
        let dir = scratch();
        let (mut model, one, _file) = viewing(dir.path(), false);
        lock(&one, &lock_reason(dead_pid(), &one.id));
        model.open_cleanup(&one.workspace_root);
        settle(&mut model);
        let stale = model.cleanup().expect("open").stale.clone();
        model.unlock_stale_lock(&stale[0].worktree);
        let jobs = model.take_jobs();
        // Another takes the lock before git answers: it is never undone.
        let path = one.worktree.to_string_lossy().into_owned();
        git(&one.workspace_root, &["worktree", "unlock", &path]);
        lock(&one, "theirs");
        if reopen {
            model.open_cleanup(&one.workspace_root);
        }
        for job in jobs {
            let outcome = job.run();
            model.apply(outcome);
        }
        settle(&mut model);
        assert_eq!(locks(&one), 1, "reopen {reopen}");
        let refused = model.cleanup().expect("open").refused.clone();
        assert_eq!(refused.is_some(), !reopen, "reopen {reopen}: {refused:?}");
    }
}

#[test]
fn a_start_after_the_session_is_a_reused_pid() {
    let made = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000);
    let at = |seconds| Some(SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(seconds));
    assert!(started_after(at(2_000), made));
    assert!(!started_after(at(1_003), made), "within the slack");
    assert!(!started_after(at(500), made));
    assert!(!started_after(None, made), "never on a guess");
}

#[test]
fn a_live_pid_that_started_after_the_session_is_offered_as_stale() {
    for before in [false, true] {
        let dir = scratch();
        let root = setup(dir.path());
        let mut one = record(&root, "one", true);
        // A live process that is not this one: a git waiting on its input.
        let mut other = std::process::Command::new("git")
            .args(["hash-object", "--stdin"])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .spawn()
            .expect("spawned");
        if before {
            one.created = SystemTime::now() + std::time::Duration::from_secs(3_600);
        }
        let file = dir.path().join("state.json");
        let mut model = model_with(&root, vec![one.clone()], &file);
        lock(&one, &lock_reason(other.id(), &one.id));
        model.open_cleanup(&root);
        settle(&mut model);
        let offered = model.cleanup().expect("open").stale.len();
        other.kill().expect("killed");
        other.wait().expect("waited");
        if process_start(std::process::id()).is_none() {
            return; // A system whose start times cannot be read: only the pid is asked.
        }
        assert_eq!(offered, usize::from(!before), "started before {before}");
    }
}

#[test]
fn nothing_is_removed_while_an_action_or_a_commit_runs_in_the_session() {
    for commit_job in [false, true] {
        let dir = scratch();
        let (mut model, one, _file) = viewing(dir.path(), false);
        if commit_job {
            model.set_commit_message(&one.id, "work".to_owned());
            model.begin_commit(&one.id).expect("claimed");
        } else {
            model.begin_change(&one.id).expect("claimed");
        }
        model.remove_session(&one.id);
        assert!(!model.has_jobs(), "commit {commit_job}: refused");
        assert!(!model.removing(), "commit {commit_job}");
        // The same call goes through once the job ends: the job was what held it.
        if commit_job {
            model.finish_commit(&one.id, Ok(()));
        } else {
            model.finish_change(&one.id, ChangeKind::Other, Ok(()));
        }
        model.remove_session(&one.id);
        assert!(model.removing(), "commit {commit_job}: queued");
        settle(&mut model);
        assert!(!one.worktree.exists(), "commit {commit_job}");
    }
}

#[test]
fn a_forced_removal_waits_for_the_action_and_the_question_stays() {
    let dir = scratch();
    let (mut model, one, _file) = viewing(dir.path(), false);
    write(&one.worktree, "only-here.txt", "x\n");
    model.remove_session(&one.id);
    settle(&mut model);
    model.begin_change(&one.id).expect("claimed");
    model.confirm_removal(&one.id);
    assert!(!model.has_jobs(), "refused");
    assert!(model.cleanup().expect("open").confirm.is_some());
    model.finish_change(&one.id, ChangeKind::Other, Ok(()));
    model.confirm_removal(&one.id);
    assert!(model.removing(), "the job was what held it");
    settle(&mut model);
    assert!(!one.worktree.exists());
}

#[test]
fn a_gone_session_is_not_forgotten_while_an_action_runs() {
    let dir = scratch();
    let (mut model, one, _file) = viewing(dir.path(), false);
    std::fs::remove_dir_all(&one.worktree).expect("removed");
    model.open_cleanup(&one.workspace_root);
    settle(&mut model);
    model.begin_change(&one.id).expect("claimed");
    model.forget_session(&one.id);
    assert!(!model.has_jobs(), "refused");
    model.finish_change(&one.id, ChangeKind::Other, Ok(()));
    model.forget_session(&one.id);
    assert!(model.removing(), "the job was what held it");
}

#[test]
fn nothing_acts_on_a_session_while_its_removal_is_in_flight() {
    let dir = scratch();
    let (mut model, one, _file) = viewing(dir.path(), false);
    write(&one.worktree, "only-here.txt", "x\n");
    model.set_commit_message(&one.id, "work".to_owned());
    model.remove_session(&one.id);
    assert!(model.removing());
    model.escape_cleanup();
    assert!(model.begin_change(&one.id).is_none(), "action refused");
    assert!(model.begin_commit(&one.id).is_none(), "commit refused");
    assert!(!model.commit_box(&one.id).committing);
    // The dirty worktree stays: once the removal answers, it was all that held them.
    settle(&mut model);
    assert!(!model.removing());
    model.begin_commit(&one.id).expect("claimed");
    model.finish_commit(&one.id, Ok(()));
    model.begin_change(&one.id).expect("claimed");
}
