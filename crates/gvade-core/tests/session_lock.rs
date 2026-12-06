//! Done-when 5 of T7: the lock of a running session's worktree, and stale locks offered, never undone alone.

mod common;

use std::path::{Path, PathBuf};

use common::*;
use gvade_core::git::GitCli;
use gvade_core::session::create_session;
use gvade_core::session::lock::{
    LockOutcome, UnlockOutcome, lock_reason, lock_worktree, locked_worktrees, parse_lock_reason,
    process_alive, stale_locks, unlock_stale, unlock_worktree,
};

fn cli() -> GitCli {
    GitCli::default()
}

fn made(root: &Path, name: &str) -> PathBuf {
    create_session(&cli(), root, name)
        .expect("created")
        .worktree
}

/// `None` when the worktree is not locked; else the reason (itself `None` for a lock without one).
fn reason_of(root: &Path, worktree: &Path) -> Option<Option<String>> {
    locked_worktrees(&cli(), root)
        .expect("listed")
        .into_iter()
        .find(|lock| lock.worktree.canonicalize().ok() == worktree.canonicalize().ok())
        .map(|lock| lock.reason)
}

fn lock_by_hand(root: &Path, worktree: &Path, reason: &str) {
    git(
        root,
        &[
            "worktree",
            "lock",
            "--reason",
            reason,
            &worktree.to_string_lossy(),
        ],
    );
}

#[test]
fn the_reason_names_the_pid_and_the_session() {
    assert_eq!(lock_reason(42, "abc"), "gvade pid 42 session abc");
    assert_eq!(
        parse_lock_reason("gvade pid 42 session abc"),
        Some((42, "abc".to_owned()))
    );
}

#[test]
fn other_reasons_do_not_parse() {
    for reason in [
        "",
        "claude agent agent-1 (pid 42)",
        "gvade pid x session a",
        "gvade pid 42 session",
        "gvade pid 42 session a b",
        "gvade pid -1 session a",
        "gvade pid 42  session a",
        "xgvade pid 42 session a",
    ] {
        assert_eq!(parse_lock_reason(reason), None, "{reason:?}");
    }
}

#[test]
fn a_running_session_is_locked_with_its_reason_and_unlocked_at_the_end() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let worktree = made(&root, "s1");
    let outcome = lock_worktree(&cli(), &root, &worktree, 4242, "id-1").expect("locked");
    assert_eq!(outcome, LockOutcome::Locked);
    assert_eq!(
        reason_of(&root, &worktree),
        Some(Some("gvade pid 4242 session id-1".to_owned()))
    );
    // git itself agrees the worktree is locked: a removal without force is refused.
    let path = worktree.to_string_lossy().into_owned();
    assert!(
        !try_git(&root, &["worktree", "remove", &path])
            .status
            .success()
    );

    let outcome = unlock_worktree(&cli(), &root, &worktree, 4242, "id-1").expect("unlocked");
    assert_eq!(outcome, UnlockOutcome::Unlocked);
    assert_eq!(reason_of(&root, &worktree), None);
}

#[test]
fn a_worktree_already_locked_is_reported_and_its_lock_kept() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let worktree = made(&root, "s1");
    lock_by_hand(&root, &worktree, "another tool");
    let outcome = lock_worktree(&cli(), &root, &worktree, 1, "id").expect("no error");
    assert_eq!(
        outcome,
        LockOutcome::AlreadyLocked {
            reason: Some("another tool".to_owned())
        }
    );
    assert_eq!(
        reason_of(&root, &worktree),
        Some(Some("another tool".to_owned()))
    );
}

#[test]
fn a_lock_without_a_reason_is_reported_as_locked() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let worktree = made(&root, "s1");
    git(&root, &["worktree", "lock", &worktree.to_string_lossy()]);
    assert_eq!(
        lock_worktree(&cli(), &root, &worktree, 1, "id").unwrap(),
        LockOutcome::AlreadyLocked { reason: None }
    );
}

#[test]
fn another_tools_lock_is_never_unlocked() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let worktree = made(&root, "s1");
    lock_by_hand(&root, &worktree, "claude agent pid 99");
    let outcome = unlock_worktree(&cli(), &root, &worktree, 99, "id").unwrap();
    assert_eq!(
        outcome,
        UnlockOutcome::HeldByOther {
            reason: Some("claude agent pid 99".to_owned())
        }
    );
    // Another gvade pid or session is not ours either.
    git(&root, &["worktree", "unlock", &worktree.to_string_lossy()]);
    lock_worktree(&cli(), &root, &worktree, 5, "a").unwrap();
    assert!(matches!(
        unlock_worktree(&cli(), &root, &worktree, 5, "b").unwrap(),
        UnlockOutcome::HeldByOther { .. }
    ));
    assert!(matches!(
        unlock_worktree(&cli(), &root, &worktree, 6, "a").unwrap(),
        UnlockOutcome::HeldByOther { .. }
    ));
    assert!(reason_of(&root, &worktree).is_some());
}

#[test]
fn unlocking_what_is_not_locked_says_so() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let worktree = made(&root, "s1");
    assert_eq!(
        unlock_worktree(&cli(), &root, &worktree, 1, "id").unwrap(),
        UnlockOutcome::NotLocked
    );
}

#[test]
fn a_lock_naming_a_dead_pid_is_stale_and_a_live_one_is_not() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let dead = made(&root, "dead");
    let live = made(&root, "live");
    let other = made(&root, "other");
    let _free = made(&root, "free");
    lock_worktree(&cli(), &root, &dead, 1111, "d").unwrap();
    lock_worktree(&cli(), &root, &live, 2222, "l").unwrap();
    lock_by_hand(&root, &other, "gvade pid 1111");

    let alive = |pid: u32| pid == 2222;
    let stale = stale_locks(&cli(), &root, &alive).expect("listed");
    assert_eq!(stale.len(), 1, "{stale:?}");
    assert_eq!(stale[0].pid, 1111);
    assert_eq!(stale[0].session_id, "d");
    assert_same_path(&stale[0].worktree, &dead);
    // Detection only reads: every lock is still there.
    assert!(reason_of(&root, &dead).is_some());
    assert!(reason_of(&root, &live).is_some());
    assert_eq!(
        reason_of(&root, &other),
        Some(Some("gvade pid 1111".to_owned()))
    );
}

#[test]
fn unlocking_a_stale_lock_is_a_separate_explicit_call() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let worktree = made(&root, "s1");
    lock_worktree(&cli(), &root, &worktree, 1111, "d").unwrap();
    let stale = stale_locks(&cli(), &root, &|_| false).unwrap().remove(0);
    assert_eq!(
        unlock_stale(&cli(), &root, &stale).unwrap(),
        UnlockOutcome::Unlocked
    );
    assert_eq!(reason_of(&root, &worktree), None);
}

#[test]
fn a_stale_lock_taken_over_since_the_listing_is_not_unlocked() {
    let scratch = scratch();
    let root = repo(scratch.path(), "p");
    let worktree = made(&root, "s1");
    lock_worktree(&cli(), &root, &worktree, 1111, "d").unwrap();
    let stale = stale_locks(&cli(), &root, &|_| false).unwrap().remove(0);
    git(&root, &["worktree", "unlock", &worktree.to_string_lossy()]);
    lock_by_hand(&root, &worktree, "gvade pid 3333 session z");
    assert!(matches!(
        unlock_stale(&cli(), &root, &stale).unwrap(),
        UnlockOutcome::HeldByOther { .. }
    ));
    assert!(reason_of(&root, &worktree).is_some());
}

#[test]
fn the_process_check_knows_this_process_and_a_finished_one() {
    assert!(process_alive(std::process::id()));
    assert!(!process_alive(0));
    let mut command = if cfg!(windows) {
        let mut command = std::process::Command::new("cmd");
        command.args(["/C", "exit"]);
        command
    } else {
        std::process::Command::new("true")
    };
    let mut child = command.spawn().expect("spawned");
    let pid = child.id();
    child.wait().expect("finished");
    assert!(!process_alive(pid));
}

/// A `kill` that answers in Spanish unless it is told `LC_ALL=C`, as a translated procps one does.
#[cfg(unix)]
#[test]
fn the_signal_probe_reads_the_message_in_the_c_locale_only() {
    use std::os::unix::fs::PermissionsExt;
    let scratch = scratch();
    let fake = scratch.path().join("kill");
    std::fs::write(
        &fake,
        "#!/bin/sh\nif [ \"$LC_ALL\" = C ]; then echo 'Operation not permitted' >&2; else echo 'Operacion no permitida' >&2; fi\nexit 1\n",
    )
    .unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    exec_ready(&fake);
    // Exists, owned by someone else: alive.
    assert!(gvade_core::session::lock::signal_probe(&fake, 1));
}

#[cfg(unix)]
#[test]
fn the_signal_probe_calls_a_missing_process_dead_and_an_unrunnable_program_alive() {
    use std::os::unix::fs::PermissionsExt;
    let scratch = scratch();
    let fake = scratch.path().join("kill");
    std::fs::write(&fake, "#!/bin/sh\necho 'No such process' >&2\nexit 1\n").unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    exec_ready(&fake);
    assert!(!gvade_core::session::lock::signal_probe(&fake, 1));
    assert!(gvade_core::session::lock::signal_probe(
        &scratch.path().join("absent"),
        1
    ));
}

/// A script just written can be "text file busy" while another test's fork still holds its write handle.
#[cfg(unix)]
fn exec_ready(program: &Path) {
    for _ in 0..200 {
        match std::process::Command::new(program).output() {
            Err(error) if error.kind() == std::io::ErrorKind::ExecutableFileBusy => {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            _ => return,
        }
    }
}
