//! Listing the repositories of a repos folder.
#![cfg_attr(not(unix), allow(dead_code, unused_imports))]

mod common;

use std::fs;
use std::path::Path;
use std::thread;
use std::time::{Duration, UNIX_EPOCH};

use common::*;
#[cfg(unix)]
use gvade_core::git::Git;
use gvade_core::git::{GitCli, GitError, Head};
use gvade_core::repos::{RepoListing, ReposError, list_repos, name_matches};

fn list(folder: &Path) -> RepoListing {
    list_repos(&GitCli::default(), folder).expect("a listing")
}

fn names(listing: &RepoListing) -> Vec<&str> {
    listing
        .repos
        .iter()
        .map(|repo| repo.name.as_str())
        .collect()
}

fn at(seconds: u64) -> std::time::SystemTime {
    UNIX_EPOCH + Duration::from_secs(seconds)
}

fn dated(parent: &Path, name: &str, seconds: u64) -> std::path::PathBuf {
    let root = init(parent, name);
    commit_at(&root, "first", seconds);
    root
}

#[test]
fn direct_children_are_listed_newest_last_commit_first() {
    let scratch = scratch();
    dated(scratch.path(), "alpha", 1_000);
    dated(scratch.path(), "beta", 3_000);
    let gamma = dated(scratch.path(), "mi gamma ñ", 2_000);
    let listing = list(scratch.path());
    assert_eq!(names(&listing), ["beta", "mi gamma ñ", "alpha"]);
    let entry = &listing.repos[1];
    assert_same_path(&entry.path, &gamma);
    assert_eq!(entry.head, Head::Branch("main".into()));
    assert_eq!(entry.last_commit, Some(at(2_000)));
    assert!(listing.broken.is_empty(), "{:?}", listing.broken);
}

#[test]
fn a_detached_repository_is_listed_with_its_short_sha() {
    let scratch = scratch();
    let root = repo(scratch.path(), "project");
    git(&root, &["checkout", "--quiet", "--detach"]);
    let short = git(&root, &["rev-parse", "--short=7", "HEAD"]);
    assert_eq!(list(scratch.path()).repos[0].head, Head::Detached(short));
}

#[test]
fn a_repository_with_no_commits_is_listed_after_the_others() {
    let scratch = scratch();
    init(scratch.path(), "aaa-empty");
    dated(scratch.path(), "old", 1);
    let listing = list(scratch.path());
    assert_eq!(names(&listing), ["old", "aaa-empty"]);
    assert_eq!(listing.repos[1].last_commit, None);
    assert_eq!(listing.repos[1].head, Head::Branch("main".into()));
}

#[test]
fn equal_times_are_ordered_by_name_without_case() {
    let scratch = scratch();
    for name in ["b", "C", "a"] {
        dated(scratch.path(), name, 5);
    }
    assert_eq!(names(&list(scratch.path())), ["a", "b", "C"]);
}

#[test]
fn only_direct_children_with_a_git_folder_are_listed() {
    let scratch = scratch();
    let folder = scratch.path().join("repos");
    let root = repo(&folder, "project");
    git(
        &root,
        &["worktree", "add", "--quiet", "-b", "side", "../linked"],
    );
    bare(&folder, "bare.git");
    repo(&folder.join("group"), "nested");
    write(&folder, "plain/file.txt", "x");
    write(&folder, "loose.txt", "x");
    let listing = list(&folder);
    assert_eq!(names(&listing), ["project"]);
    assert!(listing.broken.is_empty(), "{:?}", listing.broken);
}

#[test]
fn a_broken_repository_is_reported_without_failing_the_listing() {
    let scratch = scratch();
    // The folder is itself inside a repository, so git would answer for it.
    let outer = repo(scratch.path(), "outer");
    repo(&outer, "good");
    fs::create_dir_all(outer.join("hollow/.git")).expect("an empty .git");
    let listing = list(&outer);
    assert_eq!(names(&listing), ["good"]);
    assert_eq!(listing.broken.len(), 1);
    assert_eq!(listing.broken[0].name, "hollow");
    assert!(
        matches!(listing.broken[0].error, GitError::NotAWorkTree { .. }),
        "{:?}",
        listing.broken[0].error
    );
}

#[test]
fn a_repository_git_cannot_read_is_reported_with_what_git_said() {
    let scratch = scratch();
    repo(scratch.path(), "good");
    let bad = repo(scratch.path(), "bad");
    fs::write(bad.join(".git/config"), "[broken\n").expect("a broken config");
    let listing = list(scratch.path());
    assert_eq!(names(&listing), ["good"]);
    assert_eq!(listing.broken[0].name, "bad");
    assert!(
        listing.broken[0].error.to_string().contains("config"),
        "{}",
        listing.broken[0].error
    );
}

#[test]
fn a_missing_git_binary_fails_the_whole_listing() {
    let scratch = scratch();
    repo(scratch.path(), "project");
    let git = GitCli::with_program(scratch.path().join("no-such-git"));
    let error = list_repos(&git, scratch.path()).expect_err("no binary");
    assert!(
        matches!(error, ReposError::Git(GitError::Missing { .. })),
        "{error:?}"
    );
    assert!(error.to_string().contains("git was not found"), "{error}");
}

#[test]
fn a_repos_folder_that_does_not_exist_is_an_error() {
    let scratch = scratch();
    let error = list_repos(&GitCli::default(), &scratch.path().join("gone")).expect_err("gone");
    assert!(
        matches!(&error, ReposError::Folder { source, .. }
            if source.kind() == std::io::ErrorKind::NotFound),
        "{error:?}"
    );
    assert!(error.to_string().contains("could not read"), "{error}");
}

#[test]
fn a_file_given_as_repos_folder_is_an_error() {
    let scratch = scratch();
    write(scratch.path(), "file", "x");
    let error = list_repos(&GitCli::default(), &scratch.path().join("file")).expect_err("a file");
    assert!(matches!(error, ReposError::Folder { .. }), "{error:?}");
}

#[cfg(unix)]
#[test]
fn a_repos_folder_without_read_permission_is_an_error() {
    use std::os::unix::fs::PermissionsExt;
    let scratch = scratch();
    let folder = scratch.path().join("locked");
    fs::create_dir(&folder).expect("the folder");
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o000)).expect("locked");
    let result = list_repos(&GitCli::default(), &folder);
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o700)).expect("unlocked");
    let error = result.expect_err("unreadable");
    assert!(
        matches!(&error, ReposError::Folder { source, .. }
            if source.kind() == std::io::ErrorKind::PermissionDenied),
        "{error:?}"
    );
}

#[cfg(target_os = "linux")]
#[test]
fn a_name_that_is_not_utf8_keeps_its_exact_path() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    let scratch = scratch();
    let root = repo(scratch.path(), "plain");
    let odd = scratch.path().join(OsStr::from_bytes(b"odd-\xff"));
    fs::rename(root, &odd).expect("renamed");
    let listing = list(scratch.path());
    assert_eq!(listing.repos[0].path, odd);
    assert_eq!(listing.repos[0].name, "odd-\u{fffd}");
}

#[test]
fn the_filter_keeps_names_that_contain_the_text_whatever_the_case() {
    assert!(name_matches("Galivelop-ADE", "ade"));
    assert!(name_matches("Galivelop-ADE", "VELOP"));
    assert!(name_matches("Año Ñandú", "ñandÚ"));
    assert!(name_matches("anything", ""));
    assert!(!name_matches("Galivelop-ADE", "adx"));
    let scratch = scratch();
    repo(scratch.path(), "Alpha");
    repo(scratch.path(), "beta");
    let listing = list(scratch.path());
    let kept: Vec<_> = listing
        .filtered("ALP")
        .map(|repo| repo.name.as_str())
        .collect();
    assert_eq!(kept, ["Alpha"]);
}

#[test]
fn the_listing_can_be_made_on_another_thread() {
    fn sendable<T: Send>() {}
    sendable::<RepoListing>();
    sendable::<ReposError>();
    let scratch = scratch();
    repo(scratch.path(), "project");
    let folder = scratch.path().to_path_buf();
    let listing = thread::spawn(move || list_repos(&GitCli::default(), &folder))
        .join()
        .expect("the thread")
        .expect("a listing");
    assert_eq!(names(&listing), ["project"]);
}

#[cfg(unix)]
#[test]
fn listing_never_runs_a_program_named_by_a_child_repository_config() {
    let scratch = scratch();
    let folder = scratch.path().join("repos");
    let root = repo(&folder, "promisor");
    let marker = promisor_that_runs_a_script(&root);
    // HEAD names a commit that is not there, so reading it asks the promisor remote.
    fs::write(
        root.join(".git/refs/heads/main"),
        format!("{}\n", "1".repeat(40)),
    )
    .expect("a dangling ref");
    let listing = list(&folder);
    assert!(!marker.exists(), "the repository's ssh command was run");
    assert!(listing.repos.is_empty(), "{:?}", listing.repos);
    assert_eq!(listing.broken[0].name, "promisor");
}

#[cfg(unix)]
#[test]
fn a_repository_reached_through_a_symlink_has_the_path_git_resolves() {
    use std::os::unix::fs::symlink;
    let scratch = scratch();
    let real = scratch.path().join("real");
    repo(&real, "project");
    let linked_folder = scratch.path().join("linked");
    symlink(&real, &linked_folder).expect("a linked folder");
    let other = scratch.path().join("other");
    let elsewhere = repo(scratch.path(), "elsewhere");
    fs::create_dir(&other).expect("the folder");
    symlink(&elsewhere, other.join("alias")).expect("a linked child");
    for (folder, child) in [(&linked_folder, "project"), (&other, "alias")] {
        let listing = list(folder);
        let top = GitCli::default()
            .top_level(&folder.join(child))
            .expect("a top level");
        assert_eq!(listing.repos[0].path, top, "{child}");
        assert_ne!(listing.repos[0].path, folder.join(child), "{child}");
    }
}
