//! Status of a checkout: branch, upstream, changed paths, merge in progress (T11, Q-261, Q-272), read with
//! `git status --porcelain=v2 -z --branch`.
//!
//! `git status` runs clean and process filters on worktree files, and a status of each submodule with the
//! submodule's own. In an untrusted workspace the filters of its configuration are turned off and submodules are not
//! entered (Q-263), so a file such a filter would normalise, or a dirty submodule, may read differently.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::git::{Git, GitCli, GitError, Head, Trust, path_from};

/// The upstream of a branch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Upstream {
    /// Its short name: `origin/main`, or a local branch name.
    pub name: String,
    /// It is configured but its ref does not exist (deleted and pruned, say); the counts are then zero.
    pub gone: bool,
    /// Commits of the branch that the upstream lacks.
    pub ahead: usize,
    /// Commits of the upstream that the branch lacks.
    pub behind: usize,
}

/// The mark of a changed path or of a folder holding changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    /// `M`: changed, its type included (a file that became a symlink).
    Modified,
    /// `A`
    Added,
    /// `D`
    Deleted,
    /// `R`
    Renamed,
    /// `?`: not tracked and not ignored.
    Untracked,
    /// `U`: unmerged.
    Conflicted,
}

impl Mark {
    /// The letter shown beside the path.
    pub fn letter(self) -> char {
        match self {
            Self::Modified => 'M',
            Self::Added => 'A',
            Self::Deleted => 'D',
            Self::Renamed => 'R',
            Self::Untracked => '?',
            Self::Conflicted => 'U',
        }
    }
}

/// One changed path; staged and unstaged changes of it count as one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    /// Relative to the checkout's root.
    pub path: PathBuf,
    /// Where a renamed file was.
    pub old_path: Option<PathBuf>,
    pub mark: Mark,
}

/// What `git status` says about a checkout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    /// The branch, or the short sha of a detached `HEAD`.
    pub head: Head,
    /// The branch has no commit yet.
    pub unborn: bool,
    pub upstream: Option<Upstream>,
    /// One entry per changed path, in git's order.
    pub changes: Vec<Change>,
    /// `MERGE_HEAD` exists.
    pub merging: bool,
}

impl Status {
    /// The unmerged paths.
    pub fn conflicted(&self) -> impl Iterator<Item = &Path> {
        self.changes
            .iter()
            .filter(|change| change.mark == Mark::Conflicted)
            .map(|change| change.path.as_path())
    }

    /// The mark of every folder holding changes (the root left out): `U` when any file under it is unmerged, the
    /// files' own mark when they all share one, else `M`. A folder a file was renamed out of counts it as deleted.
    pub fn folder_marks(&self) -> BTreeMap<PathBuf, Mark> {
        let mut folders = BTreeMap::new();
        for change in &self.changes {
            for folder in folders_of(&change.path) {
                add(&mut folders, folder, change.mark);
            }
            let Some(old) = &change.old_path else {
                continue;
            };
            for folder in folders_of(old) {
                if !change.path.starts_with(folder) {
                    add(&mut folders, folder, Mark::Deleted);
                }
            }
        }
        folders
    }
}

fn folders_of(path: &Path) -> impl Iterator<Item = &Path> {
    path.ancestors()
        .skip(1)
        .filter(|folder| !folder.as_os_str().is_empty())
}

fn add(folders: &mut BTreeMap<PathBuf, Mark>, folder: &Path, mark: Mark) {
    folders
        .entry(folder.to_path_buf())
        .and_modify(|held| {
            if *held == Mark::Conflicted || mark == Mark::Conflicted {
                *held = Mark::Conflicted;
            } else if *held != mark {
                *held = Mark::Modified;
            }
        })
        .or_insert(mark);
}

/// The status of the checkout at `root`, its top level. It takes no lock, so it never gets in the way of a job; an
/// untrusted one runs none of the repository's code.
pub fn status(git: &GitCli, root: &Path, trust: Trust) -> Result<Status, GitError> {
    // The flags win over the user's configuration, which could hide untracked files, renames or the counts.
    let untrusted = trust == Trust::Untrusted;
    let overrides = if untrusted {
        git.without_repo_filters(root)?
    } else {
        Vec::new()
    };
    let mut args = vec![
        "--no-optional-locks",
        "-c",
        "core.quotepath=off",
        "-c",
        "status.renames=true",
        "status",
        "--porcelain=v2",
        "-z",
        "--branch",
        "--ahead-behind",
        "--untracked-files=all",
    ];
    if untrusted {
        args.push("--ignore-submodules=dirty");
    }
    // Global options, before the subcommand.
    args.splice(0..0, overrides.iter().map(String::as_str));
    let output = git.read(root, &args)?;
    let parsed = parse(&output).ok_or_else(|| GitError::Failed {
        command: format!("git {}", args.join(" ")),
        stderr: "unreadable status output".to_owned(),
    })?;
    let unborn = parsed.unborn;
    let upstream = parsed.upstream.map(|name| {
        // Git prints no counts when the upstream's ref is missing, and none before the first commit.
        let (ahead, behind) = parsed.counts.unwrap_or_default();
        Upstream {
            name,
            gone: parsed.counts.is_none() && !unborn,
            ahead,
            behind,
        }
    });
    Ok(Status {
        // Asked apart: a branch may be called `(detached)`, which is what the header says of a detached `HEAD`.
        head: git.head(root)?,
        unborn,
        upstream,
        changes: parsed.changes,
        merging: git.git_path(root, "MERGE_HEAD")?.exists(),
    })
}

#[derive(Default)]
struct Parsed {
    unborn: bool,
    upstream: Option<String>,
    counts: Option<(usize, usize)>,
    changes: Vec<Change>,
}

/// Reads the NUL-separated records of porcelain v2; `None` when one is not of a known form.
fn parse(output: &[u8]) -> Option<Parsed> {
    let mut parsed = Parsed::default();
    let mut records = output.split(|byte| *byte == 0).filter(|r| !r.is_empty());
    while let Some(record) = records.next() {
        let (kind, rest) = (record.first()?, record.get(2..)?);
        match kind {
            b'#' => header(&mut parsed, &String::from_utf8_lossy(rest))?,
            // `XY sub mH mI mW hH hI path`
            b'1' => {
                let (xy, path) = fields(rest, 8)?;
                push(&mut parsed.changes, path, None, mark_of(xy));
            }
            // `XY sub mH mI mW hH hI Xscore path`, then the original path as a record of its own.
            b'2' => {
                let (xy, path) = fields(rest, 9)?;
                let old = records.next()?;
                // A copy leaves its source where it was.
                let mark = mark_of(xy);
                let old = (!xy.contains(&b'C')).then_some(old);
                push(&mut parsed.changes, path, old, mark);
            }
            // `XY sub m1 m2 m3 mW h1 h2 h3 path`
            b'u' => {
                let (_, path) = fields(rest, 10)?;
                push(&mut parsed.changes, path, None, Mark::Conflicted);
            }
            // A path both removed from the index and left on disk is listed twice; the tracked entry stays.
            b'?' => {
                let path = trimmed(rest);
                if !parsed.changes.iter().any(|change| change.path == path) {
                    push(&mut parsed.changes, rest, None, Mark::Untracked);
                }
            }
            _ => return None,
        }
    }
    Some(parsed)
}

fn header(parsed: &mut Parsed, text: &str) -> Option<()> {
    if text == "branch.oid (initial)" {
        parsed.unborn = true;
    } else if let Some(name) = text.strip_prefix("branch.upstream ") {
        parsed.upstream = Some(name.to_owned());
    } else if let Some(counts) = text.strip_prefix("branch.ab ") {
        let (ahead, behind) = counts.split_once(' ')?;
        parsed.counts = Some((
            ahead.strip_prefix('+')?.parse().ok()?,
            behind.strip_prefix('-')?.parse().ok()?,
        ));
    }
    Some(())
}

/// The `XY` field and the path, which is the last of `count` space-separated fields and may hold spaces.
fn fields(rest: &[u8], count: usize) -> Option<(&[u8], &[u8])> {
    let mut parts = rest.splitn(count, |byte| *byte == b' ');
    let xy = parts.next()?;
    Some((xy, parts.nth(count - 2)?))
}

fn mark_of(xy: &[u8]) -> Mark {
    let (index, worktree) = (xy.first(), xy.get(1));
    if worktree == Some(&b'D') || index == Some(&b'D') {
        Mark::Deleted
    } else if xy.contains(&b'R') {
        Mark::Renamed
    } else if matches!(index, Some(b'A' | b'C')) || matches!(worktree, Some(b'A' | b'C')) {
        Mark::Added
    } else {
        Mark::Modified
    }
}

/// A repository inside the checkout is listed as a folder, with a final slash.
fn trimmed(path: &[u8]) -> PathBuf {
    path_from(path.strip_suffix(b"/").unwrap_or(path))
}

fn push(changes: &mut Vec<Change>, path: &[u8], old: Option<&[u8]>, mark: Mark) {
    changes.push(Change {
        path: trimmed(path),
        old_path: old.map(path_from),
        mark,
    });
}
