//! Opening workspaces from real repositories.

mod common;

use common::*;
use gvade_core::git::{GitCli, GitError, Head};
use gvade_core::workspace::{OpenError, Workspace, initials};

fn open(path: &std::path::Path) -> Result<Workspace, OpenError> {
    Workspace::open(&GitCli::default(), path)
}

#[test]
fn any_path_inside_a_working_tree_opens_its_top_level() {
    let scratch = scratch();
    let root = repo(scratch.path(), "mi proyecto ñ");
    write(&root, "src/deep/file.txt", "x");
    for path in [
        root.clone(),
        root.join("src/deep"),
        root.join("src/deep/file.txt"),
    ] {
        let workspace = open(&path).expect("a workspace");
        assert_same_path(&workspace.root, &root);
        assert_eq!(workspace.name, "mi proyecto ñ");
        assert_eq!(workspace.head, Head::Branch("main".into()));
        assert!(!workspace.uses_workflow);
    }
}

#[test]
fn a_repository_with_gw_json_uses_the_workflow() {
    let scratch = scratch();
    let root = repo(scratch.path(), "project");
    write(&root, ".claude/gw.json", "{}");
    write(&root, "sub/file.txt", "x");
    assert!(open(&root.join("sub")).expect("a workspace").uses_workflow);
}

#[test]
fn a_claude_folder_alone_does_not_mean_the_workflow() {
    let scratch = scratch();
    let root = repo(scratch.path(), "project");
    write(&root, ".claude/settings.json", "{}");
    assert!(!open(&root).expect("a workspace").uses_workflow);
}

#[test]
fn a_linked_worktree_opens_as_itself() {
    let scratch = scratch();
    let root = repo(scratch.path(), "project");
    git(
        &root,
        &["worktree", "add", "--quiet", "-b", "side", "../linked"],
    );
    let linked = scratch.path().join("linked");
    let workspace = open(&linked).expect("a workspace");
    assert_same_path(&workspace.root, &linked);
    assert_eq!(workspace.name, "linked");
    assert_eq!(workspace.head, Head::Branch("side".into()));
}

#[test]
fn a_repository_with_no_commits_opens_on_its_branch() {
    let scratch = scratch();
    let root = init(scratch.path(), "empty");
    assert_eq!(
        open(&root).expect("a workspace").head,
        Head::Branch("main".into())
    );
}

#[test]
fn a_detached_repository_opens_with_the_short_sha() {
    let scratch = scratch();
    let root = repo(scratch.path(), "project");
    git(&root, &["checkout", "--quiet", "--detach"]);
    let short = git(&root, &["rev-parse", "--short=7", "HEAD"]);
    assert_eq!(
        open(&root).expect("a workspace").head,
        Head::Detached(short)
    );
}

#[test]
fn a_path_that_does_not_exist_is_refused() {
    let scratch = scratch();
    let error = open(&scratch.path().join("gone")).expect_err("nothing there");
    assert!(matches!(error, OpenError::PathNotFound { .. }), "{error:?}");
    assert!(error.to_string().contains("does not exist"), "{error}");
}

#[test]
fn a_path_outside_git_is_refused() {
    let scratch = scratch();
    let error = open(scratch.path()).expect_err("no repository");
    assert!(
        matches!(error, OpenError::NotARepository { .. }),
        "{error:?}"
    );
    assert!(
        error.to_string().contains("not inside a git working tree"),
        "{error}"
    );
}

#[test]
fn a_bare_repository_is_refused() {
    let scratch = scratch();
    let root = bare(scratch.path(), "project.git");
    let error = open(&root).expect_err("bare");
    assert!(
        matches!(error, OpenError::BareRepository { .. }),
        "{error:?}"
    );
    assert!(error.to_string().contains("bare repository"), "{error}");
}

#[test]
fn a_missing_git_binary_is_reported_as_such() {
    let scratch = scratch();
    let root = repo(scratch.path(), "project");
    let git = GitCli::with_program(scratch.path().join("no-such-git"));
    let error = Workspace::open(&git, &root).expect_err("no binary");
    assert!(
        matches!(error, OpenError::Git(GitError::Missing { .. })),
        "{error:?}"
    );
    assert!(error.to_string().contains("git was not found"), "{error}");
}

#[test]
fn initials_are_the_first_letters_of_the_first_two_words() {
    for (name, expected) in [
        ("galivelop-ade", "GA"),
        ("claude_repo", "CR"),
        ("site.example.com", "SE"),
        ("mi proyecto nuevo", "MP"),
        ("  --a__b ", "AB"),
        (".config", "C"),
        ("galivelop", "G"),
        ("x", "X"),
        ("ñandú-óscar", "ÑÓ"),
        ("日本 語", "日語"),
        ("ß-ok", "SO"),
        ("2048-game", "2G"),
        ("---", "-"),
        ("", ""),
        ("  ", ""),
    ] {
        assert_eq!(initials(name), expected, "{name:?}");
    }
}
