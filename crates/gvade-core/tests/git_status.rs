//! Status of a checkout against real repositories (T11, done-when 1).

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use common::{bare, commit, git, repo, scratch, try_git, write};
use gvade_core::git::status::{Change, Mark, Status, Upstream, status};
use gvade_core::git::{GitCli, GitError, Head, Trust};

fn read(root: &Path) -> Status {
    status(&GitCli::default(), root, Trust::Trusted).expect("a status")
}

fn marks(status: &Status) -> Vec<(String, char)> {
    let mut marks: Vec<_> = status
        .changes
        .iter()
        .map(|c| (c.path.to_string_lossy().into_owned(), c.mark.letter()))
        .collect();
    marks.sort();
    marks
}

fn expected(list: &[(&str, char)]) -> Vec<(String, char)> {
    list.iter().map(|(p, m)| ((*p).to_owned(), *m)).collect()
}

/// A repository whose `main` tracks `origin/main`.
fn tracking(parent: &Path) -> PathBuf {
    let origin = bare(parent, "origin.git");
    let root = repo(parent, "work");
    git(
        &root,
        &["remote", "add", "origin", origin.to_str().unwrap()],
    );
    git(&root, &["push", "--quiet", "-u", "origin", "main"]);
    root
}

fn upstream(ahead: usize, behind: usize, gone: bool) -> Option<Upstream> {
    Some(Upstream {
        name: "origin/main".to_owned(),
        gone,
        ahead,
        behind,
    })
}

#[test]
fn a_clean_branch_without_upstream() {
    let dir = scratch();
    let root = repo(dir.path(), "work");
    let status = read(&root);
    assert_eq!(status.head, Head::Branch("main".to_owned()));
    assert_eq!(status.upstream, None);
    assert!(!status.unborn && !status.merging && status.changes.is_empty());
}

#[test]
fn ahead_and_behind_the_upstream() {
    let dir = scratch();
    let root = tracking(dir.path());
    commit(&root, "on origin");
    git(&root, &["push", "--quiet"]);
    git(&root, &["reset", "--quiet", "--hard", "HEAD~1"]);
    commit(&root, "one");
    commit(&root, "two");
    assert_eq!(read(&root).upstream, upstream(2, 1, false));
}

#[test]
fn an_upstream_whose_ref_is_gone() {
    let dir = scratch();
    let root = tracking(dir.path());
    git(&root, &["update-ref", "-d", "refs/remotes/origin/main"]);
    assert_eq!(read(&root).upstream, upstream(0, 0, true));
}

#[test]
fn an_unborn_branch_with_a_file() {
    let dir = scratch();
    let root = common::init(dir.path(), "work");
    write(&root, "new.txt", "x\n");
    let status = read(&root);
    assert!(status.unborn);
    assert_eq!(status.head, Head::Branch("main".to_owned()));
    assert_eq!(marks(&status), expected(&[("new.txt", '?')]));
}

#[test]
fn a_detached_head_gives_its_short_sha() {
    let dir = scratch();
    let root = repo(dir.path(), "work");
    let sha = git(&root, &["rev-parse", "--short=7", "HEAD"]);
    git(&root, &["checkout", "--quiet", "--detach"]);
    let status = read(&root);
    assert_eq!(status.head, Head::Detached(sha));
    assert_eq!(status.upstream, None);
}

#[test]
fn each_mark_with_spaces_and_non_ascii_paths() {
    let dir = scratch();
    let root = repo(dir.path(), "work");
    for file in ["mod it.txt", "gone.txt", "ñandú/old name.txt", "kept.txt"] {
        write(&root, file, &format!("content of {file}\n"));
    }
    commit(&root, "files");
    // Settings that would hide what the status asks for.
    git(&root, &["config", "status.renames", "false"]);
    git(&root, &["config", "status.showUntrackedFiles", "no"]);
    write(&root, "mod it.txt", "changed\n");
    fs::remove_file(root.join("gone.txt")).unwrap();
    git(&root, &["mv", "ñandú/old name.txt", "new name é.txt"]);
    write(&root, "added.txt", "a\n");
    git(&root, &["add", "added.txt"]);
    write(&root, "dir/deep/untracked file.txt", "u\n");
    git(&root, &["rm", "--quiet", "--cached", "kept.txt"]);
    let status = read(&root);
    assert_eq!(
        marks(&status),
        expected(&[
            ("added.txt", 'A'),
            ("dir/deep/untracked file.txt", '?'),
            ("gone.txt", 'D'),
            ("kept.txt", 'D'),
            ("mod it.txt", 'M'),
            ("new name é.txt", 'R'),
        ])
    );
    let renamed = status.changes.iter().find(|c| c.mark == Mark::Renamed);
    assert_eq!(
        renamed.and_then(|c| c.old_path.clone()),
        Some(PathBuf::from("ñandú/old name.txt"))
    );
}

#[test]
fn a_merge_in_progress_lists_every_kind_of_conflict() {
    let dir = scratch();
    let root = repo(dir.path(), "work");
    for file in [
        "both.txt",
        "ours-deletes.txt",
        "theirs-deletes.txt",
        "moved.txt",
    ] {
        write(&root, file, &format!("1\n2\n3\n{file}\n"));
    }
    commit(&root, "base");
    git(&root, &["switch", "--quiet", "-c", "other"]);
    write(&root, "both.txt", "theirs\n");
    write(&root, "added.txt", "theirs\n");
    write(&root, "ours-deletes.txt", "theirs\n");
    git(&root, &["rm", "--quiet", "theirs-deletes.txt"]);
    git(&root, &["mv", "moved.txt", "moved-theirs.txt"]);
    commit(&root, "theirs");
    git(&root, &["switch", "--quiet", "main"]);
    write(&root, "both.txt", "ours\n");
    write(&root, "added.txt", "ours\n");
    write(&root, "theirs-deletes.txt", "ours\n");
    git(&root, &["rm", "--quiet", "ours-deletes.txt"]);
    git(&root, &["mv", "moved.txt", "moved-ours.txt"]);
    commit(&root, "ours");
    assert!(
        !try_git(&root, &["merge", "--quiet", "other"])
            .status
            .success()
    );
    let status = read(&root);
    assert!(status.merging);
    let mut conflicted: Vec<_> = status.conflicted().collect();
    conflicted.sort();
    // UU, AA, UD, DU, and for the two renames DD, AU and UA.
    let all = [
        "added.txt",
        "both.txt",
        "moved-ours.txt",
        "moved-theirs.txt",
        "moved.txt",
        "ours-deletes.txt",
        "theirs-deletes.txt",
    ];
    assert_eq!(conflicted, all.map(Path::new));
}

#[test]
fn a_resolved_merge_is_still_in_progress() {
    let dir = scratch();
    let root = repo(dir.path(), "work");
    git(&root, &["switch", "--quiet", "-c", "other"]);
    write(&root, "b.txt", "b\n");
    commit(&root, "b");
    git(&root, &["switch", "--quiet", "main"]);
    git(
        &root,
        &["merge", "--quiet", "--no-ff", "--no-commit", "other"],
    );
    let status = read(&root);
    assert!(status.merging);
    assert_eq!(status.conflicted().count(), 0);
    assert_eq!(marks(&status), expected(&[("b.txt", 'A')]));
}

#[test]
fn folders_aggregate_the_marks_under_them() {
    let change = |path: &str, old: Option<&str>, mark| Change {
        path: path.into(),
        old_path: old.map(PathBuf::from),
        mark,
    };
    let status = Status {
        head: Head::Branch("main".to_owned()),
        unborn: false,
        upstream: None,
        merging: false,
        changes: vec![
            change("a/x", None, Mark::Added),
            change("a/b/y", None, Mark::Added),
            change("c/x", None, Mark::Added),
            change("c/y", None, Mark::Modified),
            change("d/x", None, Mark::Modified),
            change("d/y", None, Mark::Conflicted),
            change("d/z", None, Mark::Added),
            change("to/f", Some("from/f"), Mark::Renamed),
            change("top.txt", None, Mark::Modified),
        ],
    };
    let folders: Vec<_> = status
        .folder_marks()
        .into_iter()
        .map(|(path, mark)| (path.to_string_lossy().into_owned(), mark.letter()))
        .collect();
    assert_eq!(
        folders,
        expected(&[
            ("a", 'A'),
            ("a/b", 'A'),
            ("c", 'M'),
            ("d", 'U'),
            ("from", 'D'),
            ("to", 'R'),
        ])
    );
}

#[test]
fn outside_a_repository_the_reason_is_said() {
    let dir = scratch();
    let error = status(&GitCli::default(), dir.path(), Trust::Trusted).unwrap_err();
    assert!(matches!(error, GitError::NotAWorkTree { .. }), "{error}");
}

/// Makes `file`, tracked in `root`, go through a filter of the repository's config that creates `marker`, and gives it
/// a new modification time, so that git has to read it again.
fn filtered(root: &Path, file: &str, kind: &str, marker: &Path) {
    let filter = format!("marking-{kind}");
    let info = PathBuf::from(git(root, &["rev-parse", "--git-path", "info"]));
    write(
        &root.join(info),
        "attributes",
        &format!("{file} filter={filter}\n"),
    );
    // Git runs filters through a shell, which reads forward slashes everywhere.
    let marker = marker.to_str().unwrap().replace('\\', "/");
    let then = if kind == "clean" { "cat" } else { "exit 1" };
    git(
        root,
        &[
            "config",
            &format!("filter.{filter}.{kind}"),
            &format!("touch '{marker}'; {then}"),
        ],
    );
    if kind == "clean" {
        git(
            root,
            &["config", &format!("filter.{filter}.required"), "true"],
        );
    }
    let later = SystemTime::now() + Duration::from_secs(60);
    let open = fs::File::options().write(true).open(root.join(file));
    open.unwrap().set_modified(later).unwrap();
}

/// An untrusted status leaves `marker` unmade; a trusted one makes it, which shows the filter was in the way.
fn only_trusted_runs_it(root: &Path, marker: &Path) {
    let cli = GitCli::default();
    let untrusted = status(&cli, root, Trust::Untrusted).expect("a status");
    assert!(!marker.exists(), "the repository's filter ran");
    assert_eq!(marks(&untrusted), expected(&[]));
    status(&cli, root, Trust::Trusted).expect("a status");
    assert!(marker.exists(), "the filter never runs: the test is void");
}

#[test]
fn an_untrusted_status_runs_no_clean_filter() {
    let dir = scratch();
    let root = repo(dir.path(), "work");
    let marker = dir.path().join("ran");
    filtered(&root, "readme.txt", "clean", &marker);
    only_trusted_runs_it(&root, &marker);
}

#[test]
fn an_untrusted_status_runs_no_process_filter() {
    let dir = scratch();
    let root = repo(dir.path(), "work");
    let marker = dir.path().join("ran");
    filtered(&root, "readme.txt", "process", &marker);
    only_trusted_runs_it(&root, &marker);
}

#[test]
fn an_untrusted_status_runs_no_filter_of_a_submodule() {
    let dir = scratch();
    let root = repo(dir.path(), "work");
    let inner = repo(&root, "inner");
    commit(&root, "a repository inside");
    let marker = dir.path().join("ran");
    filtered(&inner, "readme.txt", "clean", &marker);
    only_trusted_runs_it(&root, &marker);
}

#[test]
fn a_filter_that_cannot_be_turned_off_refuses_the_untrusted_status() {
    let dir = scratch();
    let root = repo(dir.path(), "work");
    git(&root, &["config", "filter.a=b.clean", "cat"]);
    let error = status(&GitCli::default(), &root, Trust::Untrusted).unwrap_err();
    assert!(error.to_string().contains("a=b"), "{error}");
}
