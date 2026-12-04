//! What the welcome screen lists (Q-83, Q-90, Q-92): the recent list, then one section per repos folder.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::repos::{RepoEntry, RepoListing, name_matches};
use crate::state::{AppState, Presence, RecentEntry};

/// An entry of the "Recent" section.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecentItem<'a> {
    pub entry: &'a RecentEntry,
    /// Its repository is gone (Q-97); an entry not looked at yet, or that could not be told, is not.
    pub missing: bool,
}

/// The section of one repos folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderSection<'a> {
    pub folder: &'a Path,
    /// The repositories of its listing that are not in the recent list, in listing order; none while it has no
    /// listing.
    pub repos: Vec<&'a RepoEntry>,
}

/// The sections of the welcome screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Welcome<'a> {
    /// The recent list, newest first.
    pub recent: Vec<RecentItem<'a>>,
    /// One per repos folder, in the order they were added, also when empty: its header holds the folder's actions.
    pub folders: Vec<FolderSection<'a>>,
}

impl<'a> Welcome<'a> {
    /// The sections for `state`, with what [`AppState::presences`] found and the listings read so far, by repos
    /// folder. Why a folder has no listing, and its broken repositories, stay with the caller.
    pub fn new(
        state: &'a AppState,
        presences: &BTreeMap<PathBuf, Presence>,
        listings: &'a BTreeMap<PathBuf, RepoListing>,
    ) -> Self {
        let recent = state
            .recent()
            .iter()
            .map(|entry| RecentItem {
                entry,
                missing: presences.get(&entry.path).is_some_and(Presence::is_missing),
            })
            .collect();
        let is_recent = |repo: &RepoEntry| state.recent().iter().any(|e| e.path == repo.path);
        let folders = state
            .repos_folders()
            .iter()
            .map(|folder| FolderSection {
                folder,
                repos: listings
                    .get(folder)
                    .into_iter()
                    .flat_map(|listing| &listing.repos)
                    .filter(|repo| !is_recent(repo))
                    .collect(),
            })
            .collect();
        Self { recent, folders }
    }

    /// The same sections with only the entries whose name contains `text`, whatever the case.
    pub fn filtered(&self, text: &str) -> Self {
        let mut found = self.clone();
        found
            .recent
            .retain(|item| name_matches(&item.entry.name, text));
        for section in &mut found.folders {
            section.repos.retain(|repo| name_matches(&repo.name, text));
        }
        found
    }

    /// The repository Enter opens: the only one shown, even if it shows in two folder sections. `None` with none or
    /// several, and when the only one is missing, which cannot be opened.
    pub fn single_match(&self) -> Option<&'a Path> {
        let recent = self.recent.iter().map(|item| {
            let path: &'a Path = &item.entry.path;
            (path, item.missing)
        });
        let listed = self
            .folders
            .iter()
            .flat_map(|section| &section.repos)
            .map(|repo| {
                let path: &'a Path = &repo.path;
                (path, false)
            });
        let mut shown = recent.chain(listed);
        let (first, missing) = shown.next()?;
        (!missing && shown.all(|(path, _)| path == first)).then_some(first)
    }
}
