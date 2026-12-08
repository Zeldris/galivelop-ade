//! A session's changes read from real repositories: uncommitted hunks, accepted or pending, and session commits.

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::*;
use gvade_core::changes::{
    self, BaseFallback, Body, ChangesError, FileChange, HunkState, LineKind, ModeChange, Source,
    Status,
};
use gvade_core::git::GitCli;

fn cli() -> GitCli {
    GitCli::default()
}

fn uncommitted(root: &Path) -> Vec<FileChange> {
    changes::uncommitted(&cli(), root).expect("the changes")
}

fn file<'a>(files: &'a [FileChange], path: &str) -> &'a FileChange {
    files
        .iter()
        .find(|file| file.path == Path::new(path))
        .unwrap_or_else(|| panic!("`{path}` in {files:#?}"))
}

fn hunks(file: &FileChange) -> &[changes::Hunk] {
    match &file.body {
        Body::Text(hunks) => hunks,
        other => panic!("a text body, not {other:?}"),
    }
}

fn numbered(lines: usize) -> String {
    (1..=lines).map(|n| format!("line {n}\n")).collect()
}

#[test]
fn a_file_with_one_accepted_and_one_pending_hunk() {
    let scratch = scratch();
    let root = repo(scratch.path(), "project");
    write(&root, "notes.txt", &numbered(20));
    commit(&root, "notes");
    write(
        &root,
        "notes.txt",
        &numbered(20).replace("line 2\n", "line two\n"),
    );
    git(&root, &["add", "notes.txt"]);
    let both = numbered(20)
        .replace("line 2\n", "line two\n")
        .replace("line 18\n", "line eighteen\n");
    write(&root, "notes.txt", &both);

    let files = uncommitted(&root);
    assert_eq!(files.len(), 1);
    let notes = file(&files, "notes.txt");
    assert_eq!(notes.status, Status::Modified);
    let hunks = hunks(notes);
    assert_eq!(
        hunks.iter().map(|hunk| hunk.state).collect::<Vec<_>>(),
        [HunkState::Accepted, HunkState::Pending]
    );
    assert!(
        hunks[0]
            .lines
            .iter()
            .any(|line| line.kind == LineKind::Added && line.text == "line two")
    );
    assert!(
        hunks[1]
            .lines
            .iter()
            .any(|line| line.kind == LineKind::Removed && line.text == "line 18")
    );
    // Each hunk carries an applicable patch: the file header and the hunk.
    let patch = String::from_utf8(hunks[1].patch.clone()).expect("UTF-8");
    assert!(
        patch.starts_with("diff --git a/notes.txt b/notes.txt\n"),
        "{patch}"
    );
    assert!(patch.contains("\n@@ -15,6 +15,6 @@"), "{patch}");
    assert!(
        patch.ends_with("+line eighteen\n line 19\n line 20\n"),
        "{patch}"
    );
}

#[test]
fn untracked_and_deleted_files() {
    let scratch = scratch();
    let root = repo(scratch.path(), "project");
    write(&root, ".gitignore", "*.log\n");
    write(&root, "gone.txt", "bye\n");
    commit(&root, "files");
    fs::remove_file(root.join("gone.txt")).expect("removed");
    write(&root, "new/fresh.txt", "one\ntwo");
    write(&root, "skip.log", "ignored\n");

    let files = uncommitted(&root);
    assert_eq!(
        files
            .iter()
            .map(|file| file.path.clone())
            .collect::<Vec<_>>(),
        [PathBuf::from("gone.txt"), PathBuf::from("new/fresh.txt")]
    );
    let gone = file(&files, "gone.txt");
    assert_eq!(gone.status, Status::Deleted);
    assert_eq!(hunks(gone)[0].lines[0].text, "bye");
    let fresh = file(&files, "new/fresh.txt");
    assert_eq!(fresh.status, Status::Untracked);
    let kinds: Vec<_> = hunks(fresh)[0].lines.iter().map(|line| line.kind).collect();
    assert_eq!(
        kinds,
        [LineKind::Added, LineKind::Added, LineKind::NoNewline]
    );
}

#[test]
fn a_rename_with_an_edit_keeps_both_paths() {
    let scratch = scratch();
    let root = repo(scratch.path(), "project");
    write(&root, "old.txt", &numbered(10));
    commit(&root, "old");
    git(&root, &["mv", "old.txt", "moved.txt"]);
    write(
        &root,
        "moved.txt",
        &numbered(10).replace("line 5\n", "line five\n"),
    );
    git(&root, &["add", "moved.txt"]);

    let files = uncommitted(&root);
    assert_eq!(files.len(), 1, "{files:#?}");
    let moved = file(&files, "moved.txt");
    assert_eq!(moved.status, Status::Renamed);
    assert_eq!(moved.old_path.as_deref(), Some(Path::new("old.txt")));
    assert_eq!(hunks(moved)[0].state, HunkState::Accepted);
}

#[test]
fn a_binary_file_is_one_entry_with_its_size() {
    let scratch = scratch();
    let root = repo(scratch.path(), "project");
    fs::write(root.join("blob.bin"), vec![0u8; 3000]).expect("written");
    commit(&root, "blob");
    fs::write(root.join("blob.bin"), vec![0u8; 5000]).expect("written");
    git(&root, &["add", "blob.bin"]);
    fs::write(root.join("blob.bin"), vec![1u8; 9000]).expect("written");

    let files = uncommitted(&root);
    assert_eq!(file(&files, "blob.bin").body, Body::Binary { kib: 9 });
}

#[cfg(unix)]
#[test]
fn a_mode_change_is_one_line() {
    use std::os::unix::fs::PermissionsExt;
    let scratch = scratch();
    let root = repo(scratch.path(), "project");
    write(&root, "run.sh", "echo hi\n");
    commit(&root, "script");
    fs::set_permissions(root.join("run.sh"), fs::Permissions::from_mode(0o755)).expect("chmod");

    let files = uncommitted(&root);
    let script = file(&files, "run.sh");
    assert_eq!(
        script.mode,
        Some(ModeChange {
            old: 0o100644,
            new: 0o100755
        })
    );
    assert_eq!(script.body, Body::Text(Vec::new()));
}

#[cfg(unix)]
#[test]
fn symlink_changes_are_one_line_each() {
    use std::os::unix::fs::symlink;
    let scratch = scratch();
    let root = repo(scratch.path(), "project");
    symlink("first", root.join("link")).expect("a symlink");
    write(&root, "plain", "text\n");
    commit(&root, "links");
    fs::remove_file(root.join("link")).expect("removed");
    symlink("second", root.join("link")).expect("a symlink");
    fs::remove_file(root.join("plain")).expect("removed");
    symlink("readme.txt", root.join("plain")).expect("a symlink");

    let files = uncommitted(&root);
    assert_eq!(files.len(), 2, "{files:#?}");
    let link = file(&files, "link");
    let target = link.symlink.clone().expect("a symlink change");
    assert_eq!(
        (target.old_target.as_deref(), target.new_target.as_deref()),
        (Some("first"), Some("second"))
    );
    assert_eq!(link.body, Body::Text(Vec::new()));
    let plain = file(&files, "plain");
    assert_eq!(plain.status, Status::TypeChanged);
    let target = plain.symlink.clone().expect("a symlink change");
    assert_eq!(
        (target.old_target, target.new_target.as_deref()),
        (None, Some("readme.txt"))
    );
}

#[test]
fn paths_with_spaces_and_unicode_are_kept() {
    let scratch = scratch();
    let root = repo(scratch.path(), "project");
    let name = "mis notas ñandú 日本.txt";
    write(&root, name, "uno\n");
    commit(&root, "notas");
    write(&root, name, "dos\n");
    write(&root, "nuevo ü.txt", "x\n");

    let files = uncommitted(&root);
    assert_eq!(hunks(file(&files, name))[0].state, HunkState::Pending);
    assert_eq!(file(&files, "nuevo ü.txt").status, Status::Untracked);
}

#[cfg(unix)]
#[test]
fn paths_with_a_newline_and_a_quote_are_kept() {
    let scratch = scratch();
    let root = repo(scratch.path(), "project");
    let name = "two\nlines \"quoted\".txt";
    write(&root, name, "a\n");
    commit(&root, "odd");
    write(&root, name, "b\n");

    let files = uncommitted(&root);
    assert_eq!(hunks(file(&files, name))[0].lines[1].text, "b");
}

#[test]
fn a_file_past_the_limit_has_counts_until_loaded_whole() {
    let scratch = scratch();
    let root = repo(scratch.path(), "project");
    write(&root, "big.txt", "");
    commit(&root, "empty");
    write(&root, "big.txt", &numbered(6000));

    let files = uncommitted(&root);
    let big = file(&files, "big.txt");
    let Body::TooLarge { added, removed, .. } = big.body else {
        panic!("counts only, not {:?}", big.body);
    };
    assert_eq!((added, removed), (6000, 0));

    let whole = changes::load_whole(&cli(), &root, Source::Uncommitted, Path::new("big.txt"))
        .expect("read")
        .expect("still changed");
    assert_eq!(hunks(&whole)[0].lines.len(), 6000);
}

#[test]
fn session_commits_come_oldest_first_with_their_diffs() {
    let scratch = scratch();
    let root = repo(scratch.path(), "project");
    let base = git(&root, &["rev-parse", "HEAD"]);
    write(&root, "a.txt", "a\n");
    commit(&root, "one");
    write(&root, "b.txt", "b\n");
    commit(&root, "two");

    let commits = changes::session_commits(&cli(), &root, &base, Some("main")).expect("commits");
    assert_eq!(commits.from, base);
    assert_eq!(commits.fallback, None);
    let subjects: Vec<_> = commits.commits.iter().map(|c| c.subject.as_str()).collect();
    assert_eq!(subjects, ["one", "two"]);
    let first = &commits.commits[0].files;
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].path, Path::new("a.txt"));
    assert_eq!(hunks(&first[0])[0].state, HunkState::Committed);
}

#[test]
fn a_base_off_the_history_falls_back_to_the_merge_base() {
    let scratch = scratch();
    let root = repo(scratch.path(), "project");
    let fork = git(&root, &["rev-parse", "HEAD"]);
    git(&root, &["checkout", "--quiet", "-b", "side"]);
    write(&root, "side.txt", "s\n");
    commit(&root, "side");
    let base = git(&root, &["rev-parse", "HEAD"]);
    git(&root, &["checkout", "--quiet", "main"]);
    write(&root, "main.txt", "m\n");
    commit(&root, "kept");

    let commits = changes::session_commits(&cli(), &root, &base, Some("side")).expect("commits");
    assert_eq!(commits.fallback, Some(BaseFallback::NotAncestor));
    assert_eq!(commits.from, fork);
    let subjects: Vec<_> = commits.commits.iter().map(|c| c.subject.as_str()).collect();
    assert_eq!(subjects, ["kept"]);

    let gone = "0123456789abcdef0123456789abcdef01234567";
    let commits = changes::session_commits(&cli(), &root, gone, Some("side")).expect("commits");
    assert_eq!(commits.fallback, Some(BaseFallback::Gone));
    assert_eq!(commits.from, fork);

    let error = changes::session_commits(&cli(), &root, gone, None).expect_err("no base");
    assert!(
        matches!(&error, ChangesError::NoBase { base } if base == gone),
        "{error}"
    );
}

#[test]
fn an_external_diff_or_textconv_in_the_config_never_runs() {
    let scratch = scratch();
    let root = repo(scratch.path(), "project");
    write(&root, ".gitattributes", "*.txt diff=conv\n");
    commit(&root, "attributes");
    git(&root, &["config", "diff.external", "false"]);
    git(&root, &["config", "diff.conv.textconv", "false"]);
    write(&root, "readme.txt", "changed\n");

    let files = changes::uncommitted(&cli(), &root);
    let files = files.unwrap_or_else(|error| panic!("git ran a configured program: {error}"));
    let lines = &hunks(file(&files, "readme.txt"))[0].lines;
    assert_eq!(lines[0].text, "hello");
    assert_eq!(lines[1].text, "changed");
}
