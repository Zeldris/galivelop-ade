//! The file tree and its moves (T4, done-when 6).
#![cfg_attr(not(unix), allow(dead_code, unused_imports))]

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use common::{commit, git, repo, scratch, write};
use gvade_core::git::{Git, GitCli};
use gvade_core::tree::{Entry, Kind, Move, Tree, TreeState, entries};

fn tree(files: &[&str]) -> Tree {
    Tree::new(files.iter().map(|path| Entry {
        path: PathBuf::from(path),
        kind: Kind::File,
    }))
}

/// Each visible row as indented text: folders end in `+` when collapsed and `-` when expanded.
fn shown(state: &TreeState) -> Vec<String> {
    state
        .rows()
        .iter()
        .map(|row| {
            let mark = match (row.kind, row.expanded) {
                (Kind::File, _) => "",
                (Kind::Folder, false) => " +",
                (Kind::Folder, true) => " -",
            };
            format!("{}{}{mark}", "  ".repeat(row.depth), row.name)
        })
        .collect()
}

fn selected(state: &TreeState) -> Option<&Path> {
    state.selected()
}

fn sample() -> TreeState {
    TreeState::new(tree(&["b.txt", "src/deep/x.rs", "src/main.rs", "A.txt"]))
}

#[test]
fn folders_come_first_and_each_group_ignores_case() {
    let state = TreeState::new(tree(&[
        "zeta.txt",
        "Beta.txt",
        "alpha.txt",
        "docs/a",
        "Zoo/a",
        "api/a",
    ]));
    assert_eq!(
        shown(&state),
        [
            "api +",
            "docs +",
            "Zoo +",
            "alpha.txt",
            "Beta.txt",
            "zeta.txt"
        ]
    );
    assert_eq!(selected(&state), None);
}

#[test]
fn names_that_differ_only_in_case_keep_a_fixed_order() {
    let one = TreeState::new(tree(&["a", "A"]));
    let other = TreeState::new(tree(&["A", "a"]));
    assert_eq!(shown(&one), ["A", "a"]);
    assert_eq!(shown(&other), ["A", "a"]);
}

#[test]
fn rows_carry_depth_name_kind_and_expansion() {
    let mut state = sample();
    state.toggle(Path::new("src"));
    state.toggle(Path::new("src/deep"));
    assert_eq!(
        shown(&state),
        [
            "src -",
            "  deep -",
            "    x.rs",
            "  main.rs",
            "A.txt",
            "b.txt"
        ]
    );
    assert_eq!(state.rows()[2].path, Path::new("src/deep/x.rs"));
}

#[test]
fn collapsing_a_folder_keeps_what_was_expanded_inside() {
    let mut state = sample();
    state.toggle(Path::new("src"));
    state.toggle(Path::new("src/deep"));
    state.toggle(Path::new("src"));
    assert_eq!(shown(&state), ["src +", "A.txt", "b.txt"]);
    state.toggle(Path::new("src"));
    assert_eq!(shown(&state).len(), 6);
}

#[test]
fn collapsing_around_the_selection_selects_the_folder() {
    let mut state = sample();
    state.toggle(Path::new("src"));
    assert!(state.select(Path::new("src/main.rs")));
    state.toggle(Path::new("src"));
    assert_eq!(selected(&state), Some(Path::new("src")));
}

#[test]
fn only_a_visible_row_can_be_selected() {
    let mut state = sample();
    assert!(!state.select(Path::new("src/main.rs")));
    assert!(!state.select(Path::new("nothing")));
    assert_eq!(selected(&state), None);
    assert!(state.select(Path::new("b.txt")));
    assert_eq!(state.selected_index(), Some(2));
}

#[test]
fn up_and_down_walk_the_visible_rows_and_stop_at_the_ends() {
    let mut state = sample();
    for expected in ["src", "A.txt", "b.txt", "b.txt"] {
        assert_eq!(state.apply(Move::Down), None);
        assert_eq!(selected(&state), Some(Path::new(expected)));
    }
    for expected in ["A.txt", "src", "src"] {
        assert_eq!(state.apply(Move::Up), None);
        assert_eq!(selected(&state), Some(Path::new(expected)));
    }
}

#[test]
fn up_with_no_selection_starts_at_the_bottom() {
    let mut state = sample();
    state.apply(Move::Up);
    assert_eq!(selected(&state), Some(Path::new("b.txt")));
}

#[test]
fn moves_on_an_empty_tree_do_nothing() {
    let mut state = TreeState::new(tree(&[]));
    for movement in [Move::Up, Move::Down, Move::Right, Move::Left, Move::Enter] {
        assert_eq!(state.apply(movement), None);
    }
    assert!(state.rows().is_empty());
    assert_eq!(selected(&state), None);
}

#[test]
fn right_expands_and_left_collapses_or_goes_to_the_parent() {
    let mut state = sample();
    state.select(Path::new("src"));
    state.apply(Move::Right);
    state.apply(Move::Right);
    assert_eq!(
        shown(&state),
        ["src -", "  deep +", "  main.rs", "A.txt", "b.txt"]
    );
    assert_eq!(selected(&state), Some(Path::new("src")));
    state.apply(Move::Down);
    state.apply(Move::Left);
    assert_eq!(selected(&state), Some(Path::new("src")));
    state.apply(Move::Left);
    assert_eq!(shown(&state), ["src +", "A.txt", "b.txt"]);
    // At the top level there is no parent to go to.
    state.apply(Move::Left);
    assert_eq!(selected(&state), Some(Path::new("src")));
}

#[test]
fn enter_opens_a_file_and_nothing_else() {
    let mut state = sample();
    assert_eq!(state.apply(Move::Enter), None);
    state.select(Path::new("src"));
    assert_eq!(state.apply(Move::Enter), None);
    state.select(Path::new("b.txt"));
    assert_eq!(state.apply(Move::Right), None);
    assert_eq!(state.apply(Move::Enter), Some(PathBuf::from("b.txt")));
}

#[test]
fn refresh_keeps_the_expanded_folders_and_selection_that_still_exist() {
    let mut state = sample();
    state.toggle(Path::new("src"));
    state.toggle(Path::new("src/deep"));
    state.select(Path::new("src/main.rs"));
    state.refresh(tree(&["new.txt", "src/deep/y.rs", "src/main.rs"]));
    assert_eq!(
        shown(&state),
        ["src -", "  deep -", "    y.rs", "  main.rs", "new.txt"]
    );
    assert_eq!(selected(&state), Some(Path::new("src/main.rs")));
    assert_eq!(state.selected_index(), Some(3));
}

#[test]
fn refresh_forgets_what_is_gone() {
    let mut state = sample();
    state.toggle(Path::new("src"));
    state.select(Path::new("src/main.rs"));
    state.refresh(tree(&["b.txt"]));
    assert_eq!(selected(&state), None);
    // A folder that comes back later starts collapsed.
    state.refresh(tree(&["src/main.rs"]));
    assert_eq!(shown(&state), ["src +"]);
}

#[test]
fn refresh_does_not_keep_expanded_a_folder_that_became_a_file() {
    let mut state = sample();
    state.toggle(Path::new("src"));
    state.refresh(tree(&["src"]));
    assert_eq!(shown(&state), ["src"]);
    assert!(!state.rows()[0].expanded);
}

#[test]
fn gits_list_shows_repositories_as_folders_and_leaves_deleted_files_out() {
    let dir = scratch();
    let root = repo(dir.path(), "main");
    write(&root, "gone.txt", "x");
    write(&root, "was-folder/file", "x");
    write(&root, ".gitignore", "ignored.txt\n");
    commit(&root, "second");
    let sha = git(&root, &["rev-parse", "HEAD"]);
    git(
        &root,
        &[
            "update-index",
            "--add",
            "--cacheinfo",
            &format!("160000,{sha},module"),
        ],
    );
    fs::create_dir(root.join("module")).expect("the submodule folder");
    repo(&root, "nested");
    fs::remove_file(root.join("gone.txt")).expect("removed");
    fs::remove_dir_all(root.join("was-folder")).expect("removed");
    fs::write(root.join("was-folder"), "x").expect("now a file");
    write(&root, "ignored.txt", "x");

    let files = GitCli::default().files(&root).expect("the list");
    let mut state = TreeState::new(Tree::new(entries(&root, &files)));
    assert_eq!(
        shown(&state),
        [
            "module +",
            "nested +",
            ".gitignore",
            "readme.txt",
            "was-folder"
        ]
    );
    state.select(Path::new("nested"));
    state.apply(Move::Right);
    assert_eq!(
        shown(&state),
        [
            "module +",
            "nested -",
            ".gitignore",
            "readme.txt",
            "was-folder"
        ]
    );
}

#[cfg(unix)]
#[test]
fn a_symlink_to_a_folder_or_to_nothing_is_listed_as_a_file() {
    use std::os::unix::fs::symlink;
    let dir = scratch();
    fs::create_dir(dir.path().join("folder")).expect("the folder");
    symlink("folder", dir.path().join("to-folder")).expect("a link");
    symlink("nothing", dir.path().join("broken")).expect("a link");
    let found = entries(dir.path(), &["to-folder".into(), "broken".into()]);
    assert_eq!(found.len(), 2);
    assert!(found.iter().all(|entry| entry.kind == Kind::File));
}

#[test]
fn a_very_large_repository_is_not_quadratic() {
    // 100 000 files: half in one folder, half spread over 500 folders. Quadratic work would take minutes.
    let files: Vec<Entry> = (0..100_000)
        .map(|n| Entry {
            path: if n % 2 == 0 {
                PathBuf::from(format!("flat/file{n}"))
            } else {
                PathBuf::from(format!("many/dir{}/file{n}", n % 1000))
            },
            kind: Kind::File,
        })
        .collect();
    let start = Instant::now();
    let mut state = TreeState::new(Tree::new(files.clone()));
    state.toggle(Path::new("flat"));
    state.toggle(Path::new("many"));
    for n in 0..500 {
        state.toggle(&PathBuf::from(format!("many/dir{}", n * 2 + 1)));
    }
    assert_eq!(state.rows().len(), 100_000 + 500 + 2);
    for _ in 0..50_000 {
        state.apply(Move::Down);
    }
    state.refresh(Tree::new(files));
    assert_eq!(state.selected_index(), Some(49_999));
    let spent = start.elapsed();
    assert!(spent < Duration::from_secs(60), "{spent:?}");
}
