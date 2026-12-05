//! The welcome screen's sections, its filter and the single match Enter opens.

mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use common::*;
use gvade_core::git::GitCli;
use gvade_core::repos::{RepoListing, list_repos};
use gvade_core::state::AppState;
use gvade_core::welcome::Welcome;
use gvade_core::workspace::Workspace;

fn recent<'a>(welcome: &Welcome<'a>) -> Vec<(&'a str, bool)> {
    welcome
        .recent
        .iter()
        .map(|item| (item.entry.name.as_str(), item.missing))
        .collect()
}

fn sections<'a>(welcome: &Welcome<'a>) -> Vec<(&'a Path, Vec<&'a str>)> {
    welcome
        .folders
        .iter()
        .map(|section| {
            let names = section.repos.iter().map(|repo| repo.name.as_str());
            (section.folder, names.collect())
        })
        .collect()
}

#[test]
fn sections_filter_and_single_match_from_state_and_repos_folders() {
    let scratch = scratch();
    let git = GitCli::default();
    let work = scratch.path().join("work");
    let more = scratch.path().join("more");
    let unread = scratch.path().join("unread");
    for (folder, name, seconds) in [
        (&work, "alpha", 4_000),
        (&work, "beta", 3_000),
        (&work, "gamma", 2_000),
        (&more, "delta", 1_000),
        (&more, "alphabet", 500),
    ] {
        commit_at(&init(folder, name), "first", seconds);
    }
    let lost = repo(scratch.path(), "lost");
    let mut state = AppState::default();
    for root in [&lost, &work.join("beta")] {
        state.remember(&Workspace::open(&git, root).expect("opens"), UNIX_EPOCH);
    }
    for folder in [&work, &more, &unread] {
        state.add_repos_folder(folder.clone());
    }
    fs::remove_dir_all(lost.join(".git")).expect("no more git");
    let presences = state.presences(&git);
    let listings: BTreeMap<PathBuf, RepoListing> = [&work, &more]
        .into_iter()
        .map(|folder| (folder.clone(), list_repos(&git, folder).expect("lists")))
        .collect();

    let all = Welcome::new(&state, &presences, &listings);
    assert_eq!(recent(&all), [("beta", false), ("lost", true)]);
    assert_eq!(
        sections(&all),
        [
            (work.as_path(), vec!["alpha", "gamma"]),
            (more.as_path(), vec!["delta", "alphabet"]),
            (unread.as_path(), vec![]),
        ]
    );
    assert_eq!(all.single_match(), None, "several");

    let found = all.filtered("ALPHA");
    assert_eq!(recent(&found), []);
    assert_eq!(
        sections(&found),
        [
            (work.as_path(), vec!["alpha"]),
            (more.as_path(), vec!["alphabet"]),
            (unread.as_path(), vec![]),
        ]
    );
    assert_eq!(found.single_match(), None, "one in each of two sections");

    let one = all.filtered("gam");
    assert_same_path(one.single_match().expect("one"), &work.join("gamma"));
    let in_recent = all.filtered("bet");
    assert_eq!(recent(&in_recent), [("beta", false)]);
    assert_eq!(in_recent.single_match(), None, "beta and alphabet");
    let only_recent = all.filtered("eta");
    assert_eq!(recent(&only_recent), [("beta", false)]);
    assert_eq!(
        sections(&only_recent)[0].1,
        Vec::<&str>::new(),
        "not repeated"
    );
    let delta = all.filtered("delt");
    assert_same_path(delta.single_match().expect("one"), &more.join("delta"));

    assert_eq!(all.filtered("nothing like it").single_match(), None);
    let missing = all.filtered("lost");
    assert_eq!(recent(&missing), [("lost", true)]);
    assert_eq!(missing.single_match(), None, "a missing one cannot open");
}

#[test]
fn enter_opens_the_only_recent_match_and_a_repo_shown_twice_is_one_match() {
    let scratch = scratch();
    let git = GitCli::default();
    let root = repo(scratch.path(), "solo");
    let workspace = Workspace::open(&git, &root).expect("opens");
    let mut state = AppState::default();
    state.remember(&workspace, UNIX_EPOCH);
    let nothing = BTreeMap::new();
    // A presence not looked at yet does not mark an entry.
    let welcome = Welcome::new(&state, &BTreeMap::new(), &nothing);
    assert_eq!(welcome.single_match(), Some(workspace.root.as_path()));

    // The same listing under two repos folders: two rows, one repository.
    let mut state = AppState::default();
    state.add_repos_folder("/one".into());
    state.add_repos_folder("/two".into());
    let listings: BTreeMap<PathBuf, RepoListing> = ["/one", "/two"]
        .into_iter()
        .map(|folder| {
            let listing = list_repos(&git, scratch.path()).expect("lists");
            (PathBuf::from(folder), listing)
        })
        .collect();
    let welcome = Welcome::new(&state, &BTreeMap::new(), &listings);
    assert_eq!(welcome.folders.len(), 2);
    assert_same_path(welcome.single_match().expect("one"), &root);
}
