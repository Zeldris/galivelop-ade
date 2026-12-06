//! Done-when 9 of T7: what an ended session leaves behind, removing it, and worktrees nobody recorded.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use common::*;
use gvade_core::git::GitCli;
use gvade_core::session::cleanup::{
    CleanupStatus, Merged, Refusal, RemoveOutcome, Uncommitted, Unpushed, UnrecordedKind,
    list_unrecorded, remove, remove_forced, remove_unrecorded, status,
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
    let out = remove_unrecorded(&cli(), &root, item, false).expect("answered");
    assert_eq!(
        out,
        RemoveOutcome::Refused(vec![Refusal::Uncommitted { files: 1 }])
    );
    assert!(other.is_dir());
    let old = tip(&root, "tool/x");
    assert_eq!(
        remove_unrecorded(&cli(), &root, item, true).expect("removed"),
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
        remove_unrecorded(&cli(), &root, &listed[0], false).expect("removed"),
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
        remove_unrecorded(&cli(), &root, &listed[0], false).expect("answered"),
        RemoveOutcome::Refused(vec![Refusal::Unreadable])
    );
    assert!(lost.worktree.is_dir());
    assert_eq!(
        remove_unrecorded(&cli(), &root, &listed[0], true).expect("removed"),
        RemoveOutcome::Removed
    );
    assert!(!lost.worktree.exists());
}
