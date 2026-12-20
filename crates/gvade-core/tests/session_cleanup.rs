//! Done-when 9 of T7: what an ended session leaves behind, removing it, and worktrees nobody recorded.
#![cfg_attr(not(unix), allow(dead_code, unused_imports))]

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use common::*;
use gvade_core::git::GitCli;
use gvade_core::session::cleanup::{
    CleanupStatus, ForgetOutcome, Merged, Refusal, RemoveOutcome, Uncommitted, Unpushed,
    Unrecorded, UnrecordedKind, forget, list_unrecorded, remove, remove_forced, remove_unrecorded,
    status,
};
use gvade_core::session::lock::{lock_reason, lock_worktree, locked_worktrees};
use gvade_core::session::{SessionRecord, SessionState, create_session};
use gvade_core::state::AppState;

const OURS: u32 = 4242;

fn cli() -> GitCli {
    GitCli::default()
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

/// A commit in the session's worktree.
fn work(record: &SessionRecord, file: &str) {
    write(&record.worktree, file, "work\n");
    commit(&record.worktree, file);
}

fn tip(root: &Path, reference: &str) -> String {
    git(root, &["rev-parse", reference])
}

fn exists(root: &Path, reference: &str) -> bool {
    try_git(root, &["rev-parse", "--verify", "--quiet", reference])
        .status
        .success()
}

fn state(record: &SessionRecord) -> CleanupStatus {
    status(&cli(), record).expect("status")
}

#[test]
fn a_branch_with_nothing_new_is_merged_clean_and_pushed_nowhere() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let record = made(&root, "s1");
    let got = state(&record);
    assert_eq!(got.merged, Merged::Yes);
    assert_eq!(got.uncommitted, Uncommitted::Clean);
    assert_eq!(got.unpushed, Unpushed::NoUpstream);
}

#[test]
fn work_on_the_branch_is_not_merged_until_the_base_branch_has_it() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let record = made(&root, "s1");
    work(&record, "a.txt");
    assert_eq!(state(&record).merged, Merged::No);
    git(&root, &["merge", "--quiet", "--ff-only", &record.branch]);
    assert_eq!(state(&record).merged, Merged::Yes);
}

#[test]
fn merged_is_against_the_base_branch_tip_not_the_one_the_base_started_at() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let record = made(&root, "s1");
    work(&record, "a.txt");
    // The workspace moves to another branch; the base branch is the one that counts.
    git(&root, &["checkout", "--quiet", "-b", "other"]);
    assert_eq!(state(&record).merged, Merged::No);
    git(&root, &["checkout", "--quiet", "main"]);
    git(&root, &["merge", "--quiet", "--ff-only", &record.branch]);
    git(&root, &["checkout", "--quiet", "other"]);
    assert_eq!(state(&record).merged, Merged::Yes);
}

#[test]
fn without_a_base_branch_merged_is_against_the_workspace_head() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let mut record = made(&root, "s1");
    record.base_branch = None;
    work(&record, "a.txt");
    assert_eq!(state(&record).merged, Merged::No);
    git(&root, &["merge", "--quiet", "--ff-only", &record.branch]);
    assert_eq!(state(&record).merged, Merged::Yes);
}

#[test]
fn a_deleted_base_branch_is_a_state() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let mut record = made(&root, "s1");
    record.base_branch = Some("gone".to_owned());
    assert_eq!(state(&record).merged, Merged::BaseMissing);
}

#[test]
fn uncommitted_changes_are_counted() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let record = made(&root, "s1");
    write(&record.worktree, "new.txt", "x");
    write(&record.worktree, "readme.txt", "changed\n");
    assert_eq!(state(&record).uncommitted, Uncommitted::Dirty(2));
}

#[test]
fn unpushed_commits_are_told_from_the_upstream() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let remote = bare(scratch.path(), "remote.git");
    git(
        &root,
        &["remote", "add", "origin", &remote.to_string_lossy()],
    );
    let record = made(&root, "s1");
    work(&record, "a.txt");
    git(
        &record.worktree,
        &["push", "--quiet", "-u", "origin", &record.branch],
    );
    assert_eq!(state(&record).unpushed, Unpushed::Synced);
    work(&record, "b.txt");
    work(&record, "c.txt");
    assert_eq!(state(&record).unpushed, Unpushed::Commits(2));
}

#[test]
fn a_missing_worktree_and_a_missing_branch_are_states_not_errors() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let record = made(&root, "s1");
    fs::remove_dir_all(&record.worktree).expect("deleted");
    let got = state(&record);
    assert_eq!(got.uncommitted, Uncommitted::WorktreeMissing);
    assert_eq!(got.merged, Merged::Yes);
    git(&root, &["worktree", "prune"]);
    git(&root, &["branch", "-D", &record.branch]);
    let got = state(&record);
    assert_eq!(got.merged, Merged::BranchMissing);
    assert_eq!(got.unpushed, Unpushed::BranchMissing);
}

#[test]
fn a_plain_remove_takes_the_worktree_and_the_branch_of_a_merged_clean_session() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let record = made(&root, "s1");
    let out = remove(&cli(), &record, OURS).expect("removed");
    assert_eq!(out, RemoveOutcome::Removed);
    assert!(!record.worktree.exists());
    assert!(!exists(&root, &format!("refs/heads/{}", record.branch)));
}

#[test]
fn a_plain_remove_refuses_with_each_reason_and_removes_nothing() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let record = made(&root, "s1");
    work(&record, "a.txt");
    write(&record.worktree, "dirty.txt", "x");
    let out = remove(&cli(), &record, OURS).expect("answered");
    let RemoveOutcome::Refused(reasons) = out else {
        panic!("expected a refusal, got {out:?}");
    };
    assert!(reasons.contains(&Refusal::NotMerged), "{reasons:?}");
    assert!(
        reasons.contains(&Refusal::Uncommitted { files: 1 }),
        "{reasons:?}"
    );
    assert!(record.worktree.is_dir());
    assert!(exists(&root, &format!("refs/heads/{}", record.branch)));
}

#[test]
fn a_plain_remove_refuses_a_merged_branch_with_commits_not_on_its_upstream() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let remote = bare(scratch.path(), "remote.git");
    git(
        &root,
        &["remote", "add", "origin", &remote.to_string_lossy()],
    );
    let record = made(&root, "s1");
    git(
        &record.worktree,
        &["push", "--quiet", "-u", "origin", &record.branch],
    );
    work(&record, "a.txt");
    git(&root, &["merge", "--quiet", "--ff-only", &record.branch]);
    let RemoveOutcome::Refused(reasons) = remove(&cli(), &record, OURS).expect("answered") else {
        panic!("expected a refusal");
    };
    assert_eq!(reasons, vec![Refusal::Unpushed { commits: 1 }]);
    assert!(record.worktree.is_dir());
}

#[test]
fn a_forced_remove_keeps_the_old_tip_under_the_removed_ref() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let record = made(&root, "s1");
    work(&record, "a.txt");
    write(&record.worktree, "dirty.txt", "x");
    let old = tip(&root, &record.branch);
    let out = remove_forced(&cli(), &record, OURS).expect("removed");
    assert_eq!(out, RemoveOutcome::Removed);
    assert!(!record.worktree.exists());
    assert!(!exists(&root, &format!("refs/heads/{}", record.branch)));
    assert_eq!(tip(&root, "refs/gvade/removed/s1"), old);
}

#[test]
fn a_forced_remove_removes_nothing_when_the_ref_cannot_be_written() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let record = made(&root, "s1");
    work(&record, "a.txt");
    // A file where the ref's folder should be.
    fs::write(root.join(".git").join("refs").join("gvade"), "in the way").expect("blocked");
    let err = remove_forced(&cli(), &record, OURS).expect_err("refused");
    assert!(err.to_string().contains("update-ref"), "{err}");
    assert!(record.worktree.is_dir());
    assert!(exists(&root, &format!("refs/heads/{}", record.branch)));
}

#[test]
fn a_worktree_locked_by_this_session_is_unlocked_to_be_removed() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let record = made(&root, "s1");
    lock_worktree(&cli(), &root, &record.worktree, OURS, &record.id).expect("locked");
    assert_eq!(
        remove(&cli(), &record, OURS).expect("removed"),
        RemoveOutcome::Removed
    );
    assert!(!record.worktree.exists());
}

#[test]
fn a_lock_of_another_pid_or_another_tool_is_never_undone_even_when_forced() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let record = made(&root, "s1");
    let theirs = lock_reason(OURS + 1, &record.id);
    git(
        &root,
        &[
            "worktree",
            "lock",
            "--reason",
            &theirs,
            &record.worktree.to_string_lossy(),
        ],
    );
    for forced in [false, true] {
        let out = if forced {
            remove_forced(&cli(), &record, OURS)
        } else {
            remove(&cli(), &record, OURS)
        }
        .expect("answered");
        assert_eq!(
            out,
            RemoveOutcome::Refused(vec![Refusal::Locked {
                reason: Some(theirs.clone())
            }]),
            "forced: {forced}"
        );
    }
    assert!(record.worktree.is_dir());
    assert_eq!(locked_worktrees(&cli(), &root).expect("listed").len(), 1);
    assert!(exists(&root, &format!("refs/heads/{}", record.branch)));
}

#[test]
fn removing_a_session_whose_worktree_is_gone_takes_its_branch() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let record = made(&root, "s1");
    fs::remove_dir_all(&record.worktree).expect("deleted");
    assert_eq!(
        remove(&cli(), &record, OURS).expect("removed"),
        RemoveOutcome::Removed
    );
    assert!(!exists(&root, &format!("refs/heads/{}", record.branch)));
}

#[test]
fn a_session_with_a_space_in_its_path_is_removed() {
    let scratch = scratch();
    let root = repo(scratch.path(), "my project");
    let record = made(&root, "s1");
    assert!(record.worktree.to_string_lossy().contains("my project"));
    assert_eq!(
        remove(&cli(), &record, OURS).expect("removed"),
        RemoveOutcome::Removed
    );
    assert!(!record.worktree.exists());
}

#[test]
fn forgetting_a_record_needs_its_worktree_gone() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let record = made(&root, "s1");
    let mut app = AppState::default();
    app.add_session(record.clone());
    assert!(!app.forget_missing_session(&record.id), "worktree is there");
    assert!(app.session(&record.id).is_some());
    fs::remove_dir_all(&record.worktree).expect("deleted");
    assert!(!app.forget_missing_session("nobody"));
    assert!(app.forget_missing_session(&record.id));
    assert!(app.session(&record.id).is_none());
}

/// A path canonicalised as far as it exists: a deleted worktree keeps its name under its canonical parent, so git's
/// `C:/…` and the record's `C:\…` compare equal on Windows.
fn canon(path: &Path) -> PathBuf {
    if let Ok(real) = path.canonicalize() {
        return real;
    }
    match (path.parent(), path.file_name()) {
        (Some(parent), Some(name)) if !parent.as_os_str().is_empty() => canon(parent).join(name),
        _ => path.to_path_buf(),
    }
}

/// Whether git lists this worktree.
fn listed(root: &Path, worktree: &Path) -> bool {
    let wanted = canon(worktree);
    git(root, &["worktree", "list", "--porcelain"])
        .lines()
        .filter_map(|one| one.strip_prefix("worktree "))
        .any(|one| canon(Path::new(one)) == wanted)
}

#[test]
fn forget_drops_the_entry_of_a_gone_worktree_and_keeps_the_branch() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let record = made(&root, "s1");
    let other = made(&root, "s2");
    fs::remove_dir_all(&record.worktree).expect("deleted");
    fs::remove_dir_all(&other.worktree).expect("deleted");
    assert!(listed(&root, &record.worktree), "git still lists it");
    assert_eq!(
        forget(&cli(), &record).expect("forgotten"),
        ForgetOutcome::Forgotten
    );
    assert!(!listed(&root, &record.worktree));
    assert!(listed(&root, &other.worktree), "only that entry");
    assert!(exists(&root, &format!("refs/heads/{}", record.branch)));
}

#[test]
fn forget_refuses_while_the_worktree_folder_is_there() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let record = made(&root, "s1");
    assert_eq!(
        forget(&cli(), &record).expect("answered"),
        ForgetOutcome::WorktreePresent
    );
    assert!(listed(&root, &record.worktree));
    assert!(record.worktree.join(".git").exists());
}

#[test]
fn forget_refuses_a_locked_entry_whose_folder_is_gone() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let record = made(&root, "s1");
    lock_worktree(&cli(), &root, &record.worktree, OURS, &record.id).expect("locked");
    fs::remove_dir_all(&record.worktree).expect("deleted");
    assert_eq!(
        forget(&cli(), &record).expect("answered"),
        ForgetOutcome::Locked {
            reason: Some(lock_reason(OURS, &record.id))
        }
    );
    assert!(listed(&root, &record.worktree), "the entry stays");
    assert_eq!(locked_worktrees(&cli(), &root).expect("listed").len(), 1);
}

#[test]
fn forget_without_an_entry_is_done() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let record = made(&root, "s1");
    fs::remove_dir_all(&record.worktree).expect("deleted");
    git(&root, &["worktree", "prune"]);
    assert!(!listed(&root, &record.worktree));
    assert_eq!(
        forget(&cli(), &record).expect("forgotten"),
        ForgetOutcome::Forgotten
    );
    assert!(exists(&root, &format!("refs/heads/{}", record.branch)));
}

fn unrecorded(root: &Path, records: &[SessionRecord]) -> Vec<(String, UnrecordedKind)> {
    let mut found: Vec<_> = list_unrecorded(&cli(), root, records)
        .expect("listed")
        .into_iter()
        .map(|one| (one.name, one.kind))
        .collect();
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found
}

fn foreign_worktrees(root: &Path) -> PathBuf {
    root.join(".claude").join("worktrees")
}

#[test]
fn unrecorded_worktrees_are_foreign_with_a_branch_and_orphan_without() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let mine = made(&root, "mine");
    let dir = foreign_worktrees(&root);
    git(
        &root,
        &[
            "worktree",
            "add",
            "--quiet",
            "-b",
            "tool/x",
            &dir.join("other tool").to_string_lossy(),
        ],
    );
    git(
        &root,
        &[
            "worktree",
            "add",
            "--quiet",
            "--detach",
            &dir.join("bare").to_string_lossy(),
        ],
    );
    // Outside the folder: not listed at all.
    git(
        &root,
        &[
            "worktree",
            "add",
            "--quiet",
            "-b",
            "far",
            &scratch.path().join("far").to_string_lossy(),
        ],
    );
    assert_eq!(
        unrecorded(&root, &[mine]),
        vec![
            ("bare".to_owned(), UnrecordedKind::Orphan),
            ("other tool".to_owned(), UnrecordedKind::Foreign),
        ]
    );
}

#[test]
fn a_worktree_whose_gitdir_is_gone_is_an_orphan_and_a_recorded_one_is_not_listed() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let mine = made(&root, "mine");
    let lost = made(&root, "lost");
    let ids: Vec<_> = fs::read_dir(root.join(".git").join("worktrees"))
        .expect("metadata")
        .map(|entry| entry.expect("entry").path())
        .collect();
    let gone = ids
        .into_iter()
        .find(|path| {
            path.join("gitdir").is_file()
                && fs::read_to_string(path.join("gitdir"))
                    .expect("gitdir")
                    .contains("lost")
        })
        .expect("the lost one's metadata");
    fs::remove_dir_all(gone).expect("gitdir deleted");
    assert_eq!(
        unrecorded(&root, std::slice::from_ref(&mine)),
        vec![("lost".to_owned(), UnrecordedKind::Orphan)]
    );
    assert_eq!(unrecorded(&root, &[mine, lost]), vec![]);
}

#[test]
fn listing_removes_nothing_and_remove_unrecorded_takes_only_what_it_is_given() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let dir = foreign_worktrees(&root);
    let other = dir.join("other tool");
    git(
        &root,
        &[
            "worktree",
            "add",
            "--quiet",
            "-b",
            "tool/x",
            &other.to_string_lossy(),
        ],
    );
    git(
        &root,
        &[
            "worktree",
            "add",
            "--quiet",
            "--detach",
            &dir.join("bare").to_string_lossy(),
        ],
    );
    let listed = list_unrecorded(&cli(), &root, &[]).expect("listed");
    assert_eq!(listed.len(), 2);
    assert!(other.is_dir() && dir.join("bare").is_dir());
    let item = listed
        .iter()
        .find(|one| one.name == "other tool")
        .expect("item");
    write(&other, "dirty.txt", "x");
    let out = remove_unrecorded(&cli(), &root, &[], item, false).expect("answered");
    assert_eq!(
        out,
        RemoveOutcome::Refused(vec![Refusal::Uncommitted { files: 1 }])
    );
    assert!(other.is_dir());
    let old = tip(&root, "tool/x");
    assert_eq!(
        remove_unrecorded(&cli(), &root, &[], item, true).expect("removed"),
        RemoveOutcome::Removed
    );
    assert!(!other.exists());
    assert!(!exists(&root, "refs/heads/tool/x"));
    assert_eq!(tip(&root, "refs/gvade/removed/tool/x"), old);
    assert!(dir.join("bare").is_dir(), "the other one stays");
}

#[test]
fn a_foreign_worktree_whose_folder_was_deleted_is_an_orphan_and_pruned_on_request() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let gone = foreign_worktrees(&root).join("gone");
    git(
        &root,
        &[
            "worktree",
            "add",
            "--quiet",
            "-b",
            "tool/gone",
            &gone.to_string_lossy(),
        ],
    );
    fs::remove_dir_all(&gone).expect("deleted");
    let listed = list_unrecorded(&cli(), &root, &[]).expect("listed");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].kind, UnrecordedKind::Orphan);
    assert!(listed[0].prunable);
    assert_eq!(
        remove_unrecorded(&cli(), &root, &[], &listed[0], false).expect("removed"),
        RemoveOutcome::Removed
    );
    assert!(
        list_unrecorded(&cli(), &root, &[])
            .expect("listed")
            .is_empty()
    );
}

#[test]
fn a_folder_git_no_longer_knows_is_deleted_only_when_forced() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let lost = made(&root, "lost");
    fs::remove_dir_all(root.join(".git").join("worktrees")).expect("gitdir deleted");
    let listed = list_unrecorded(&cli(), &root, &[]).expect("listed");
    assert_eq!(listed.len(), 1);
    assert!(!listed[0].listed);
    assert_eq!(
        remove_unrecorded(&cli(), &root, &[], &listed[0], false).expect("answered"),
        RemoveOutcome::Refused(vec![Refusal::Unreadable])
    );
    assert!(lost.worktree.is_dir());
    assert_eq!(
        remove_unrecorded(&cli(), &root, &[], &listed[0], true).expect("removed"),
        RemoveOutcome::Removed
    );
    assert!(!lost.worktree.exists());
}

fn item(path: &Path) -> Unrecorded {
    Unrecorded {
        path: path.to_path_buf(),
        name: path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default(),
        branch: None,
        kind: UnrecordedKind::Orphan,
        listed: false,
        prunable: false,
        locked: None,
    }
}

fn refused(out: RemoveOutcome) -> Vec<Refusal> {
    let RemoveOutcome::Refused(reasons) = out else {
        panic!("expected a refusal, got {out:?}");
    };
    reasons
}

fn kept(root: &Path) -> String {
    git(root, &["for-each-ref", "--format=%(refname)", "refs/gvade"])
}

#[test]
fn a_forced_remove_keeps_the_uncommitted_changes_as_a_commit_on_the_tip() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let record = made(&root, "s1");
    work(&record, "a.txt");
    write(&record.worktree, "a.txt", "changed\n");
    write(&record.worktree, "new.txt", "untracked\n");
    let old = tip(&root, &record.branch);
    assert_eq!(
        remove_forced(&cli(), &record, OURS).expect("removed"),
        RemoveOutcome::Removed
    );
    assert_eq!(tip(&root, "refs/gvade/removed/s1"), old);
    let wip = "refs/gvade/removed/s1-wip";
    assert_eq!(tip(&root, &format!("{wip}^")), old);
    assert_eq!(
        git(&root, &["show", &format!("{wip}:a.txt")]).trim(),
        "changed"
    );
    assert_eq!(
        git(&root, &["show", &format!("{wip}:new.txt")]).trim(),
        "untracked"
    );
}

#[test]
fn a_forced_remove_never_overwrites_a_kept_ref() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let record = made(&root, "s1");
    work(&record, "a.txt");
    let older = tip(&root, "HEAD");
    git(&root, &["update-ref", "refs/gvade/removed/s1", &older]);
    let old = tip(&root, &record.branch);
    assert_eq!(
        remove_forced(&cli(), &record, OURS).expect("removed"),
        RemoveOutcome::Removed
    );
    assert_eq!(tip(&root, "refs/gvade/removed/s1"), older);
    assert_eq!(tip(&root, "refs/gvade/removed/s1-2"), old);
}

#[test]
fn a_forced_call_refused_by_a_lock_writes_no_ref() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let record = made(&root, "s1");
    work(&record, "a.txt");
    git(
        &root,
        &[
            "worktree",
            "lock",
            "--reason",
            "another tool",
            &record.worktree.to_string_lossy(),
        ],
    );
    let reasons = refused(remove_forced(&cli(), &record, OURS).expect("answered"));
    assert!(matches!(reasons[0], Refusal::Locked { .. }), "{reasons:?}");
    assert_eq!(kept(&root), "");
}

#[test]
fn a_detached_session_head_is_refused_plain_and_kept_when_forced() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let record = made(&root, "s1");
    git(&record.worktree, &["checkout", "--quiet", "--detach"]);
    work(&record, "a.txt");
    let head = tip(&record.worktree, "HEAD");
    assert_eq!(
        refused(remove(&cli(), &record, OURS).expect("answered")),
        vec![Refusal::HeadOnNoBranch]
    );
    assert!(record.worktree.is_dir());
    assert_eq!(
        remove_forced(&cli(), &record, OURS).expect("removed"),
        RemoveOutcome::Removed
    );
    assert_eq!(tip(&root, "refs/gvade/removed/s1-head"), head);
}

#[test]
fn an_unrecorded_detached_worktree_with_a_commit_is_kept_when_forced() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let bare_tree = foreign_worktrees(&root).join("bare");
    git(
        &root,
        &[
            "worktree",
            "add",
            "--quiet",
            "--detach",
            &bare_tree.to_string_lossy(),
        ],
    );
    write(&bare_tree, "a.txt", "x\n");
    commit(&bare_tree, "a.txt");
    let head = tip(&bare_tree, "HEAD");
    let one = item(&bare_tree);
    assert_eq!(
        refused(remove_unrecorded(&cli(), &root, &[], &one, false).expect("answered")),
        vec![Refusal::HeadOnNoBranch]
    );
    assert_eq!(
        remove_unrecorded(&cli(), &root, &[], &one, true).expect("removed"),
        RemoveOutcome::Removed
    );
    assert_eq!(tip(&root, "refs/gvade/removed/bare-head"), head);
}

#[test]
fn removing_one_prunable_worktree_leaves_the_others_entry() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let dir = foreign_worktrees(&root);
    for name in ["a", "b"] {
        let at = dir.join(name);
        git(
            &root,
            &[
                "worktree",
                "add",
                "--quiet",
                "-b",
                &format!("tool/{name}"),
                &at.to_string_lossy(),
            ],
        );
        fs::remove_dir_all(&at).expect("deleted");
    }
    let listed = list_unrecorded(&cli(), &root, &[]).expect("listed");
    let one = listed.iter().find(|one| one.name == "a").expect("a");
    assert_eq!(
        remove_unrecorded(&cli(), &root, &[], one, false).expect("removed"),
        RemoveOutcome::Removed
    );
    let left = list_unrecorded(&cli(), &root, &[]).expect("listed");
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].name, "b");
    assert!(left[0].prunable);
}

#[test]
fn a_merged_branch_that_the_workspace_head_lacks_is_refused_before_anything_goes() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    git(&root, &["checkout", "--quiet", "-b", "version/x"]);
    let record = made(&root, "s1");
    work(&record, "a.txt");
    git(&root, &["checkout", "--quiet", "main"]);
    git(&root, &["branch", "--force", "version/x", &record.branch]);
    assert_eq!(state(&record).merged, Merged::Yes);
    assert_eq!(
        refused(remove(&cli(), &record, OURS).expect("answered")),
        vec![Refusal::BranchNotInHead]
    );
    assert!(record.worktree.is_dir());
    assert!(exists(&root, &format!("refs/heads/{}", record.branch)));
}

#[test]
fn a_plain_remove_of_an_unrecorded_branch_with_new_commits_is_refused() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let other = foreign_worktrees(&root).join("tool");
    git(
        &root,
        &[
            "worktree",
            "add",
            "--quiet",
            "-b",
            "tool/x",
            &other.to_string_lossy(),
        ],
    );
    write(&other, "a.txt", "x\n");
    commit(&other, "a.txt");
    let out = remove_unrecorded(&cli(), &root, &[], &item(&other), false).expect("answered");
    let reasons = refused(out);
    assert!(reasons.contains(&Refusal::NotMerged), "{reasons:?}");
    assert!(other.is_dir());
}

#[test]
fn a_folder_that_is_not_a_gone_worktree_of_this_repo_is_never_deleted() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let dir = foreign_worktrees(&root);
    fs::create_dir_all(&dir).expect("dir");
    // A clone.
    let clone = dir.join("clone");
    git(
        scratch.path(),
        &[
            "clone",
            "--quiet",
            &root.to_string_lossy(),
            &clone.to_string_lossy(),
        ],
    );
    // A folder that looks like ours but holds a listed worktree.
    let holder = dir.join("holder");
    fs::create_dir_all(&holder).expect("holder");
    fs::write(
        holder.join(".git"),
        format!("gitdir: {}\n", root.join(".git/worktrees/holder").display()),
    )
    .expect("gitfile");
    let inner = holder.join("inner");
    git(
        &root,
        &[
            "worktree",
            "add",
            "--quiet",
            "-b",
            "tool/in",
            &inner.to_string_lossy(),
        ],
    );
    for path in [&clone, &holder] {
        let out = remove_unrecorded(&cli(), &root, &[], &item(path), true).expect("answered");
        assert_eq!(
            refused(out),
            vec![Refusal::NotAGoneWorktree],
            "{}",
            path.display()
        );
        assert!(path.is_dir());
    }
    assert!(inner.is_dir());
}

#[cfg(unix)]
#[test]
fn a_symlink_or_a_dotdot_path_is_outside_the_worktrees() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let dir = foreign_worktrees(&root);
    fs::create_dir_all(&dir).expect("dir");
    let outside = scratch.path().join("outside");
    fs::create_dir_all(&outside).expect("outside");
    let link = dir.join("link");
    std::os::unix::fs::symlink(&outside, &link).expect("link");
    let out = remove_unrecorded(&cli(), &root, &[], &item(&link), true).expect("answered");
    assert_eq!(refused(out), vec![Refusal::OutsideWorktrees]);
    assert!(outside.is_dir());
    // A link to a folder that is inside, and a gone worktree of this repository.
    let lost = made(&root, "lost");
    fs::remove_dir_all(root.join(".git").join("worktrees")).expect("gitdir deleted");
    let alias = dir.join("alias");
    std::os::unix::fs::symlink(&lost.worktree, &alias).expect("alias");
    let out = remove_unrecorded(&cli(), &root, &[], &item(&alias), true).expect("answered");
    assert_eq!(refused(out), vec![Refusal::OutsideWorktrees]);
    assert!(alias.exists() && lost.worktree.is_dir());
    let inside = dir.join("inside");
    fs::create_dir_all(&inside).expect("inside");
    fs::create_dir_all(dir.join("elsewhere")).expect("elsewhere");
    let dotted = dir.join("elsewhere").join("..").join("inside");
    let out = remove_unrecorded(&cli(), &root, &[], &item(&dotted), true).expect("answered");
    assert_eq!(refused(out), vec![Refusal::OutsideWorktrees]);
    assert!(inside.is_dir());
}

#[test]
fn a_stale_item_is_read_again_a_locked_or_recorded_worktree_is_not_removed() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let other = foreign_worktrees(&root).join("tool");
    git(
        &root,
        &[
            "worktree",
            "add",
            "--quiet",
            "-b",
            "tool/x",
            &other.to_string_lossy(),
        ],
    );
    git(
        &root,
        &[
            "worktree",
            "lock",
            "--reason",
            "busy",
            &other.to_string_lossy(),
        ],
    );
    // The snapshot says unlisted and unlocked.
    let out = remove_unrecorded(&cli(), &root, &[], &item(&other), true).expect("answered");
    assert_eq!(
        refused(out),
        vec![Refusal::Locked {
            reason: Some("busy".to_owned())
        }]
    );
    assert!(other.is_dir());
    let record = made(&root, "s1");
    let records = std::slice::from_ref(&record);
    let out =
        remove_unrecorded(&cli(), &root, records, &item(&record.worktree), true).expect("answered");
    assert_eq!(refused(out), vec![Refusal::Recorded]);
    assert!(record.worktree.is_dir());
}

#[cfg(unix)]
#[test]
fn an_unreadable_commit_count_is_an_error_not_synced() {
    use std::os::unix::fs::PermissionsExt;
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let remote = bare(scratch.path(), "remote.git");
    git(
        &root,
        &["remote", "add", "origin", &remote.to_string_lossy()],
    );
    let record = made(&root, "s1");
    git(
        &record.worktree,
        &["push", "--quiet", "-u", "origin", &record.branch],
    );
    let script = scratch.path().join("git-wrapper.sh");
    fs::write(
        &script,
        "#!/bin/sh\nfor a in \"$@\"; do\n  if [ \"$a\" = rev-list ]; then echo oops; exit 0; fi\ndone\nexec git \"$@\"\n",
    )
    .expect("script");
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).expect("executable");
    exec_ready(&script);
    let err = status(&GitCli::with_program(&script), &record).expect_err("not a number");
    assert!(err.to_string().contains("not a number"), "{err}");
}

#[test]
fn a_running_session_is_not_forgotten_and_a_folder_without_git_is_unreadable() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let mut record = made(&root, "s1");
    assert_eq!(state(&record).uncommitted, Uncommitted::Clean);
    fs::remove_file(record.worktree.join(".git")).expect("gitfile deleted");
    assert_eq!(state(&record).uncommitted, Uncommitted::Unreadable);
    fs::remove_dir_all(&record.worktree).expect("deleted");
    record.ended = None;
    let mut app = AppState::default();
    app.add_session(record.clone());
    assert!(!app.forget_missing_session(&record.id));
    assert!(app.session(&record.id).is_some());
}

fn index_of(record: &SessionRecord) -> PathBuf {
    record
        .worktree
        .join(git(&record.worktree, &["rev-parse", "--git-path", "index"]).trim())
}

#[test]
fn a_forced_remove_of_a_worktree_git_cannot_read_removes_nothing() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let record = made(&root, "s1");
    write(&record.worktree, "dirty.txt", "precious\n");
    fs::write(index_of(&record), "garbage").expect("corrupt");
    let err = remove_forced(&cli(), &record, OURS).expect_err("refused");
    assert!(err.to_string().contains("cannot be read"), "{err}");
    assert_eq!(
        fs::read_to_string(record.worktree.join("dirty.txt")).expect("kept"),
        "precious\n"
    );
    assert!(exists(&root, &format!("refs/heads/{}", record.branch)));
    assert_eq!(kept(&root), "");
}

#[test]
fn a_keep_that_fails_leaves_the_index_and_the_files_as_they_were() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let record = made(&root, "s1");
    work(&record, "a.txt");
    write(&record.worktree, "a.txt", "changed\n");
    write(&record.worktree, "staged.txt", "staged\n");
    git(&record.worktree, &["add", "staged.txt"]);
    write(&record.worktree, "loose.txt", "loose\n");
    let before = fs::read(index_of(&record)).expect("index");
    // A file where the refs' folder should be: the refs cannot be written, after the wip commit was made.
    fs::write(root.join(".git").join("refs").join("gvade"), "in the way").expect("blocked");
    let err = remove_forced(&cli(), &record, OURS).expect_err("refused");
    assert!(err.to_string().contains("update-ref"), "{err}");
    assert_eq!(fs::read(index_of(&record)).expect("index"), before);
    assert_eq!(
        fs::read_to_string(record.worktree.join("a.txt")).expect("a"),
        "changed\n"
    );
    assert!(record.worktree.join("loose.txt").is_file());
    let leftovers: Vec<_> = fs::read_dir(index_of(&record).parent().expect("folder"))
        .expect("listed")
        .flatten()
        .filter(|one| one.file_name().to_string_lossy().starts_with("index.gvade"))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
    assert!(exists(&root, &format!("refs/heads/{}", record.branch)));
}

#[test]
fn a_taken_companion_or_a_folder_clash_moves_the_whole_set_to_the_next_number() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let record = made(&root, "s1");
    work(&record, "a.txt");
    write(&record.worktree, "dirty.txt", "x\n");
    let old = tip(&root, &record.branch);
    git(&root, &["update-ref", "refs/gvade/removed/s1-wip", &old]);
    git(&root, &["update-ref", "refs/gvade/removed/s1-2/x", &old]);
    assert_eq!(
        remove_forced(&cli(), &record, OURS).expect("removed"),
        RemoveOutcome::Removed
    );
    assert!(!exists(&root, "refs/gvade/removed/s1"), "no half set");
    assert_eq!(tip(&root, "refs/gvade/removed/s1-3"), old);
    assert_eq!(tip(&root, "refs/gvade/removed/s1-3-wip^"), old);
}

#[test]
fn the_wip_commit_keeps_what_was_staged_as_its_second_parent() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let record = made(&root, "s1");
    write(&record.worktree, "b.txt", "staged\n");
    git(&record.worktree, &["add", "b.txt"]);
    write(&record.worktree, "b.txt", "edited\n");
    assert_eq!(
        remove_forced(&cli(), &record, OURS).expect("removed"),
        RemoveOutcome::Removed
    );
    let wip = "refs/gvade/removed/s1-wip";
    assert_eq!(
        git(&root, &["show", &format!("{wip}:b.txt")]).trim(),
        "edited"
    );
    assert_eq!(
        git(&root, &["show", &format!("{wip}^2:b.txt")]).trim(),
        "staged"
    );
}

#[test]
fn a_relative_gitdir_entry_of_a_missing_worktree_is_forgotten() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let record = made(&root, "s1");
    let admin = root.join(".git").join("worktrees");
    let entry = fs::read_dir(&admin)
        .expect("admin")
        .flatten()
        .next()
        .expect("entry")
        .path();
    fs::remove_dir_all(&record.worktree).expect("deleted");
    fs::write(entry.join("gitdir"), "../../../.claude/worktrees/s1/.git\n").expect("relative");
    assert_eq!(
        remove(&cli(), &record, OURS).expect("removed"),
        RemoveOutcome::Removed
    );
    assert!(!entry.exists(), "the entry is forgotten");
}
