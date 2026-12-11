//! Accept, take back, reject and undo of a session's changes on real repositories, and the reason of each refusal.

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::*;
use gvade_core::changes::{self, ActionError, Body, FileChange, Hunk, HunkState, Status};
use gvade_core::git::GitCli;

const SESSION: &str = "s1";

fn cli() -> GitCli {
    GitCli::default()
}

fn file(root: &Path, path: &str) -> FileChange {
    changes::uncommitted(&cli(), root)
        .expect("the changes")
        .into_iter()
        .find(|file| file.path == Path::new(path))
        .unwrap_or_else(|| panic!("`{path}` changed"))
}

fn hunks(file: &FileChange) -> Vec<Hunk> {
    match &file.body {
        Body::Text(hunks) => hunks.clone(),
        other => panic!("a text body, not {other:?}"),
    }
}

fn numbered(lines: usize) -> String {
    (1..=lines).map(|n| format!("line {n}\n")).collect()
}

/// A repository whose `notes.txt` has two pending hunks: line 2 and line 18 changed.
fn two_hunks(parent: &Path) -> PathBuf {
    let root = repo(parent, "project");
    write(&root, "notes.txt", &numbered(20));
    commit(&root, "notes");
    write(&root, "notes.txt", &edited());
    root
}

fn edited() -> String {
    numbered(20)
        .replace("line 2\n", "line two\n")
        .replace("line 18\n", "line eighteen\n")
}

fn read(root: &Path, path: &str) -> Vec<u8> {
    fs::read(root.join(path)).expect("the file")
}

fn rejects(common_dir: &Path) -> Vec<PathBuf> {
    let folder = common_dir.join("gvade").join("rejected").join(SESSION);
    let mut found: Vec<_> = fs::read_dir(folder)
        .map(|entries| {
            entries
                .map(|entry| entry.expect("an entry").path())
                .collect()
        })
        .unwrap_or_default();
    found.sort();
    found
}

#[test]
fn a_pending_hunk_is_accepted_and_taken_back_without_touching_the_worktree() {
    let scratch = scratch();
    let root = two_hunks(scratch.path());
    let notes = file(&root, "notes.txt");
    let second = hunks(&notes)[1].clone();

    changes::accept_hunk(&cli(), common::trusted(&root), &root, &notes, &second).expect("accepted");
    let staged = git(&root, &["diff", "--cached"]);
    assert!(staged.contains("+line eighteen"), "{staged}");
    assert!(!staged.contains("line two"), "{staged}");
    assert_eq!(read(&root, "notes.txt"), edited().into_bytes());

    let notes = file(&root, "notes.txt");
    let states: Vec<_> = hunks(&notes).iter().map(|hunk| hunk.state).collect();
    assert_eq!(states, [HunkState::Accepted, HunkState::Pending]);
    let accepted = hunks(&notes)[0].clone();
    changes::take_back_hunk(&cli(), common::trusted(&root), &root, &notes, &accepted)
        .expect("taken back");
    assert_eq!(git(&root, &["diff", "--cached"]), "");
    assert_eq!(read(&root, "notes.txt"), edited().into_bytes());
}

#[test]
fn files_are_accepted_and_taken_back_whole_untracked_and_deleted_included() {
    let scratch = scratch();
    let root = two_hunks(scratch.path());
    write(&root, "new.txt", "fresh\n");
    fs::remove_file(root.join("readme.txt")).expect("deleted");

    for path in ["notes.txt", "new.txt", "readme.txt"] {
        changes::accept_file(&cli(), common::trusted(&root), &root, &file(&root, path))
            .expect("accepted");
    }
    assert_eq!(
        git(&root, &["status", "--porcelain"]),
        "A  new.txt\nM  notes.txt\nD  readme.txt"
    );

    for path in ["notes.txt", "new.txt", "readme.txt"] {
        changes::take_back_file(&cli(), common::trusted(&root), &root, &file(&root, path))
            .expect("taken back");
    }
    assert_eq!(
        git(&root, &["status", "--porcelain"]),
        " M notes.txt\n D readme.txt\n?? new.txt"
    );
    assert_eq!(read(&root, "notes.txt"), edited().into_bytes());
}

#[test]
fn a_new_file_is_taken_back_in_a_repository_with_no_commit() {
    let scratch = scratch();
    let root = init(scratch.path(), "empty");
    write(&root, "first.txt", "one\n");
    changes::accept_file(
        &cli(),
        common::trusted(&root),
        &root,
        &file(&root, "first.txt"),
    )
    .expect("accepted");
    assert_eq!(git(&root, &["status", "--porcelain"]), "A  first.txt");
    let added = file(&root, "first.txt");
    assert_eq!(added.status, Status::Added);
    changes::take_back_file(&cli(), common::trusted(&root), &root, &added).expect("taken back");
    assert_eq!(git(&root, &["status", "--porcelain"]), "?? first.txt");
}

#[test]
fn a_rejected_hunk_is_saved_in_the_common_git_dir_and_undone() {
    let scratch = scratch();
    let main = two_hunks(scratch.path());
    commit(&main, "both edits are on main now");
    let linked = scratch.path().join("linked");
    git(
        &main,
        &[
            "worktree",
            "add",
            "--quiet",
            "-b",
            "session",
            linked.to_str().expect("UTF-8"),
            "HEAD~1",
        ],
    );
    write(&linked, "notes.txt", &edited());
    let notes = file(&linked, "notes.txt");
    let first = hunks(&notes)[0].clone();

    let saved = changes::reject_hunk(
        &cli(),
        common::trusted(&linked),
        &linked,
        SESSION,
        &notes,
        &first,
    )
    .expect("rejected");
    // Git names the common directory its own way on Windows (long names, `/`): compare the files, not the text.
    let canonical = |path: &PathBuf| fs::canonicalize(path).expect("an existing patch");
    let found: Vec<_> = rejects(&main.join(".git")).iter().map(canonical).collect();
    assert_eq!(found, [canonical(&saved)]);
    assert_eq!(fs::read(&saved).expect("the patch"), first.patch);
    let name = saved
        .file_name()
        .expect("a name")
        .to_string_lossy()
        .into_owned();
    let stamp = name.strip_suffix("Z.patch").expect("a UTC time");
    assert!(
        stamp.len() == 25
            && stamp.as_bytes()[8] == b'T'
            && stamp.as_bytes()[15] == b'.'
            && stamp.bytes().filter(u8::is_ascii_digit).count() == 23,
        "{name}"
    );
    let expected = numbered(20).replace("line 18\n", "line eighteen\n");
    assert_eq!(read(&linked, "notes.txt"), expected.into_bytes());

    let undone = changes::undo_last_reject(&cli(), common::trusted(&linked), &linked, SESSION)
        .expect("undone");
    assert_eq!(undone, saved);
    assert_eq!(read(&linked, "notes.txt"), edited().into_bytes());
    assert!(saved.exists(), "the patch stays");
}

#[test]
fn a_rejected_file_goes_back_to_the_index_and_is_undone() {
    let scratch = scratch();
    let root = two_hunks(scratch.path());
    let saved = changes::reject_file(
        &cli(),
        common::trusted(&root),
        &root,
        SESSION,
        &file(&root, "notes.txt"),
    )
    .expect("rejected");
    assert_eq!(git(&root, &["status", "--porcelain"]), "");
    let patch = String::from_utf8(fs::read(&saved).expect("the patch")).expect("UTF-8");
    assert!(
        patch.starts_with("diff --git a/notes.txt b/notes.txt\n"),
        "{patch}"
    );
    assert!(
        patch.contains("+line two\n") && patch.contains("+line eighteen\n"),
        "{patch}"
    );

    changes::undo_last_reject(&cli(), common::trusted(&root), &root, SESSION).expect("undone");
    assert_eq!(read(&root, "notes.txt"), edited().into_bytes());
}

#[test]
fn a_rejected_untracked_binary_file_is_saved_as_a_binary_new_file_patch_and_undone() {
    let scratch = scratch();
    let root = repo(scratch.path(), "project");
    let content = [0u8, 159, 146, 150, 0, 1, 2, 3, 255];
    fs::write(root.join("image.bin"), content).expect("the file");
    let image = file(&root, "image.bin");
    assert_eq!(image.status, Status::Untracked);

    let saved = changes::reject_file(&cli(), common::trusted(&root), &root, SESSION, &image)
        .expect("rejected");
    assert!(!root.join("image.bin").exists());
    let patch = fs::read(&saved).expect("the patch");
    let text = String::from_utf8_lossy(&patch);
    assert!(
        text.contains("new file mode 100644") && text.contains("GIT binary patch"),
        "{text}"
    );

    changes::undo_last_reject(&cli(), common::trusted(&root), &root, SESSION).expect("undone");
    assert_eq!(read(&root, "image.bin"), content);
}

#[test]
fn the_newest_reject_is_the_one_undone() {
    let scratch = scratch();
    let root = two_hunks(scratch.path());
    write(&root, "a.txt", "a\n");
    write(&root, "b.txt", "b\n");
    changes::reject_file(
        &cli(),
        common::trusted(&root),
        &root,
        SESSION,
        &file(&root, "a.txt"),
    )
    .expect("rejected");
    let last = changes::reject_file(
        &cli(),
        common::trusted(&root),
        &root,
        SESSION,
        &file(&root, "b.txt"),
    )
    .expect("rejected");
    assert_eq!(
        changes::undo_last_reject(&cli(), common::trusted(&root), &root, SESSION).expect("undone"),
        last
    );
    assert!(root.join("b.txt").exists() && !root.join("a.txt").exists());
}

#[test]
fn an_action_built_from_an_older_diff_is_refused_as_stale_and_changes_nothing() {
    let scratch = scratch();
    let root = two_hunks(scratch.path());
    let shown = file(&root, "notes.txt");
    let first = hunks(&shown)[0].clone();
    let newer = edited().replace("line two\n", "line TWO\n");
    write(&root, "notes.txt", &newer);

    let stale = |result: Result<(), ActionError>| match result {
        Err(ActionError::Stale { path }) => assert_eq!(path, Path::new("notes.txt")),
        other => panic!("stale, not {other:?}"),
    };
    stale(changes::accept_file(
        &cli(),
        common::trusted(&root),
        &root,
        &shown,
    ));
    stale(changes::accept_hunk(
        &cli(),
        common::trusted(&root),
        &root,
        &shown,
        &first,
    ));
    stale(changes::reject_file(&cli(), common::trusted(&root), &root, SESSION, &shown).map(drop));
    stale(
        changes::reject_hunk(
            &cli(),
            common::trusted(&root),
            &root,
            SESSION,
            &shown,
            &first,
        )
        .map(drop),
    );
    let error =
        changes::accept_file(&cli(), common::trusted(&root), &root, &shown).expect_err("stale");
    assert!(error.to_string().contains("changed since shown"), "{error}");

    assert_eq!(git(&root, &["diff", "--cached"]), "");
    assert_eq!(read(&root, "notes.txt"), newer.into_bytes());
    assert_eq!(rejects(&root.join(".git")), Vec::<PathBuf>::new());
}

#[test]
fn a_hunk_of_an_untracked_file_is_refused() {
    let scratch = scratch();
    let root = repo(scratch.path(), "project");
    write(&root, "new.txt", "one\ntwo\n");
    let new = file(&root, "new.txt");
    let hunk = hunks(&new).first().cloned().expect("a hunk");

    for result in [
        changes::accept_hunk(&cli(), common::trusted(&root), &root, &new, &hunk),
        changes::reject_hunk(&cli(), common::trusted(&root), &root, SESSION, &new, &hunk).map(drop),
    ] {
        match result {
            Err(ActionError::UntrackedHunk { path }) => assert_eq!(path, Path::new("new.txt")),
            other => panic!("refused as untracked, not {other:?}"),
        }
    }
    assert_eq!(read(&root, "new.txt"), b"one\ntwo\n");
    assert_eq!(git(&root, &["status", "--porcelain"]), "?? new.txt");
}

#[test]
fn an_accepted_change_is_taken_back_before_it_can_be_rejected() {
    let scratch = scratch();
    let root = two_hunks(scratch.path());
    let shown = file(&root, "notes.txt");
    changes::accept_hunk(
        &cli(),
        common::trusted(&root),
        &root,
        &shown,
        &hunks(&shown)[0],
    )
    .expect("accepted");
    let notes = file(&root, "notes.txt");
    let accepted = hunks(&notes)[0].clone();

    for result in [
        changes::reject_file(&cli(), common::trusted(&root), &root, SESSION, &notes),
        changes::reject_hunk(
            &cli(),
            common::trusted(&root),
            &root,
            SESSION,
            &notes,
            &accepted,
        ),
    ] {
        match result {
            Err(ActionError::Accepted { path }) => assert_eq!(path, Path::new("notes.txt")),
            other => panic!("refused as accepted, not {other:?}"),
        }
    }
    assert_eq!(read(&root, "notes.txt"), edited().into_bytes());
    assert_eq!(rejects(&root.join(".git")), Vec::<PathBuf>::new());
}

#[cfg(unix)]
#[test]
fn a_patch_that_cannot_be_saved_stops_the_reject() {
    use std::os::unix::fs::PermissionsExt;
    let scratch = scratch();
    let root = two_hunks(scratch.path());
    write(&root, "new.txt", "keep me\n");
    let rejected = root.join(".git").join("gvade").join("rejected");
    fs::create_dir_all(&rejected).expect("the folder");
    fs::set_permissions(&rejected, fs::Permissions::from_mode(0o500)).expect("read-only");

    let notes = file(&root, "notes.txt");
    let results = [
        changes::reject_file(&cli(), common::trusted(&root), &root, SESSION, &notes),
        changes::reject_hunk(
            &cli(),
            common::trusted(&root),
            &root,
            SESSION,
            &notes,
            &hunks(&notes)[0],
        ),
        changes::reject_file(
            &cli(),
            common::trusted(&root),
            &root,
            SESSION,
            &file(&root, "new.txt"),
        ),
    ];
    fs::set_permissions(&rejected, fs::Permissions::from_mode(0o700)).expect("writable again");
    for result in results {
        match result {
            Err(ActionError::Save { path, source }) => {
                assert!(path.starts_with(&rejected), "{}", path.display());
                assert_eq!(source.kind(), std::io::ErrorKind::PermissionDenied);
            }
            other => panic!("a failed save, not {other:?}"),
        }
    }
    assert_eq!(read(&root, "notes.txt"), edited().into_bytes());
    assert_eq!(read(&root, "new.txt"), b"keep me\n");
}

#[test]
fn an_undo_that_no_longer_applies_names_the_patch_file() {
    let scratch = scratch();
    let root = two_hunks(scratch.path());
    let notes = file(&root, "notes.txt");
    let saved = changes::reject_hunk(
        &cli(),
        common::trusted(&root),
        &root,
        SESSION,
        &notes,
        &hunks(&notes)[0],
    )
    .expect("rejected");
    let moved_on = numbered(20)
        .replace("line 2\n", "line deux\n")
        .replace("line 18\n", "line eighteen\n");
    write(&root, "notes.txt", &moved_on);

    let error = changes::undo_last_reject(&cli(), common::trusted(&root), &root, SESSION)
        .expect_err("no longer applies");
    match &error {
        ActionError::UndoFailed { patch, .. } => assert_eq!(patch, &saved),
        other => panic!("a failed undo, not {other:?}"),
    }
    assert!(
        error.to_string().contains(&saved.display().to_string()),
        "{error}"
    );
    assert_eq!(read(&root, "notes.txt"), moved_on.into_bytes());
    assert!(saved.exists());
}

#[test]
fn an_undo_with_no_reject_and_a_session_name_with_a_slash_are_refused() {
    let scratch = scratch();
    let root = repo(scratch.path(), "project");
    match changes::undo_last_reject(&cli(), common::trusted(&root), &root, SESSION) {
        Err(ActionError::NothingToUndo { session }) => assert_eq!(session, SESSION),
        other => panic!("nothing to undo, not {other:?}"),
    }
    match changes::undo_last_reject(&cli(), common::trusted(&root), &root, "../escape") {
        Err(ActionError::SessionName { name }) => assert_eq!(name, "../escape"),
        other => panic!("a bad session name, not {other:?}"),
    }
}

#[test]
fn a_hunk_staged_since_it_was_shown_is_not_rejected() {
    let scratch = scratch();
    let root = two_hunks(scratch.path());
    let shown = file(&root, "notes.txt");
    git(&root, &["add", "notes.txt"]);

    match changes::reject_hunk(
        &cli(),
        common::trusted(&root),
        &root,
        SESSION,
        &shown,
        &hunks(&shown)[0],
    ) {
        Err(ActionError::Stale { path }) => assert_eq!(path, Path::new("notes.txt")),
        other => panic!("stale, not {other:?}"),
    }
    assert_eq!(git(&root, &["status", "--porcelain"]), "M  notes.txt");
    assert_eq!(read(&root, "notes.txt"), edited().into_bytes());
    assert_eq!(rejects(&root.join(".git")), Vec::<PathBuf>::new());
}

#[test]
fn one_hunk_of_a_staged_rename_is_taken_back_without_undoing_the_rename() {
    let scratch = scratch();
    let root = repo(scratch.path(), "project");
    write(&root, "old.txt", &numbered(20));
    commit(&root, "old");
    git(&root, &["mv", "old.txt", "new.txt"]);
    write(&root, "new.txt", &edited());
    git(&root, &["add", "new.txt"]);
    let renamed = file(&root, "new.txt");
    assert_eq!(renamed.status, Status::Renamed);

    changes::take_back_hunk(
        &cli(),
        common::trusted(&root),
        &root,
        &renamed,
        &hunks(&renamed)[0],
    )
    .expect("taken back");
    assert_eq!(
        git(&root, &["status", "--porcelain"]),
        "RM old.txt -> new.txt"
    );
    let staged = git(&root, &["diff", "--cached", "-M"]);
    assert!(
        staged.contains("+line eighteen") && !staged.contains("line two"),
        "{staged}"
    );

    let renamed = file(&root, "new.txt");
    let accepted = hunks(&renamed)
        .into_iter()
        .find(|hunk| hunk.state == HunkState::Accepted)
        .expect("the other hunk, still accepted");
    changes::take_back_hunk(&cli(), common::trusted(&root), &root, &renamed, &accepted)
        .expect("taken back");
    let staged = git(&root, &["diff", "--cached", "-M"]);
    assert!(
        staged.contains("rename from old.txt") && !staged.contains("eighteen"),
        "{staged}"
    );
    assert_eq!(read(&root, "new.txt"), edited().into_bytes());
}

#[test]
fn a_rejected_file_is_undone_whatever_diff_context_the_repository_sets() {
    let scratch = scratch();
    let root = two_hunks(scratch.path());
    git(&root, &["config", "diff.context", "0"]);
    changes::reject_file(
        &cli(),
        common::trusted(&root),
        &root,
        SESSION,
        &file(&root, "notes.txt"),
    )
    .expect("rejected");
    changes::undo_last_reject(&cli(), common::trusted(&root), &root, SESSION).expect("undone");
    assert_eq!(read(&root, "notes.txt"), edited().into_bytes());
}

#[cfg(unix)]
#[test]
fn an_action_reads_again_only_its_own_file() {
    use std::os::unix::fs::PermissionsExt;
    let scratch = scratch();
    let root = two_hunks(scratch.path());
    write(&root, "other.txt", "unreadable later\n");
    let shown = file(&root, "notes.txt");
    let other = root.join("other.txt");
    fs::set_permissions(&other, fs::Permissions::from_mode(0o000)).expect("unreadable");

    let result = changes::accept_file(&cli(), common::trusted(&root), &root, &shown);
    fs::set_permissions(&other, fs::Permissions::from_mode(0o600)).expect("readable again");
    result.expect("accepted without reading other.txt");
    assert_eq!(
        git(&root, &["status", "--porcelain"]),
        "M  notes.txt\n?? other.txt"
    );
}

#[test]
fn a_binary_file_rewritten_to_the_same_size_since_shown_is_stale() {
    let scratch = scratch();
    let root = repo(scratch.path(), "project");
    let image = root.join("image.bin");
    let content = |seed: u8| -> Vec<u8> {
        (0..100u8)
            .map(|n| n.wrapping_mul(seed) ^ 0x80)
            .chain([0])
            .collect()
    };
    fs::write(&image, content(3)).expect("the file");
    commit(&root, "image");
    fs::write(&image, content(5)).expect("the file");
    let shown = file(&root, "image.bin");
    assert!(matches!(shown.body, Body::Binary { .. }), "{shown:?}");

    fs::write(&image, content(7)).expect("the file");
    let later = fs::metadata(&image)
        .and_then(|meta| meta.modified())
        .expect("a time")
        + std::time::Duration::from_secs(5);
    fs::File::options()
        .write(true)
        .open(&image)
        .and_then(|out| out.set_modified(later))
        .expect("a newer time");

    match changes::accept_file(&cli(), common::trusted(&root), &root, &shown) {
        Err(ActionError::Stale { path }) => assert_eq!(path, Path::new("image.bin")),
        other => panic!("stale, not {other:?}"),
    }
    assert_eq!(git(&root, &["diff", "--cached"]), "");
}
