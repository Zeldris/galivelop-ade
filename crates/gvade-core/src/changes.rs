//! What an agent session changed in its worktree (T9, Q-250): the uncommitted changes, hunk by hunk, each accepted
//! (in the index) or pending (only in the worktree), and the commits made since the session base. Read-only.
//!
//! Every diff runs through [`GitCli`] (redirecting variables cleared, no fsmonitor) with `--no-ext-diff
//! --no-textconv -M --no-color --submodule=short` and `core.quotepath=off` (Q-256): an external diff or textconv
//! driver from the repository's config never runs, and the config cannot reshape the output. Clean filters
//! (`filter.<driver>.clean`) do run on worktree files, as with `git status`: they are kept on purpose (Git LFS and the
//! like need them), and a session only exists past T8's trust gate. A read of an untrusted checkout (the workspace's,
//! T11) runs none of the repository's filters or hooks and does not enter submodules. Paths come from `--raw -z`;
//! each patch section is matched to its entry by its header.

mod actions;
mod parse;
mod untracked;

use std::error::Error;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::git::{GitCli, GitError, Trust, line, path_from};

pub use actions::{
    ActionError, Checkout, accept_file, accept_hunk, reject_file, reject_hunk, take_back_file,
    take_back_hunk, undo_last_reject,
};
use parse::Counts;
pub use parse::{MAX_DIFF_BYTES, MAX_DIFF_LINES};

/// How a file changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Added,
    Modified,
    Deleted,
    /// Moved, maybe with an edit; [`FileChange::old_path`] holds where it was.
    Renamed,
    Copied,
    /// A regular file became a symlink or the other way round.
    TypeChanged,
    /// Not tracked and not ignored: a new file git does not know of yet.
    Untracked,
    /// Unmerged after a conflicting merge: listed without hunks until the conflict is resolved.
    Conflicted,
}

/// Where a hunk stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HunkState {
    /// In the index (`git diff --cached`).
    Accepted,
    /// Only in the worktree (`git diff`).
    Pending,
    /// Part of a session commit.
    Committed,
}

/// The kind of one line of a hunk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineKind {
    Context,
    Added,
    Removed,
    /// `\ No newline at end of file`.
    NoNewline,
}

/// One line of a hunk, without its marker and line ending.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffLine {
    pub kind: LineKind,
    pub text: String,
}

/// One hunk of a file's diff.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hunk {
    pub state: HunkState,
    /// The `@@ … @@` line.
    pub header: String,
    pub lines: Vec<DiffLine>,
    /// The file's patch header plus this hunk, byte for byte as git wrote it: input for `git apply`.
    pub patch: Vec<u8>,
}

/// A mode change, such as a file made executable: one line in the view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModeChange {
    pub old: u32,
    pub new: u32,
}

/// A symlink created, removed or pointed elsewhere: one line in the view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SymlinkChange {
    /// `None` when the old side was not a symlink (or did not exist).
    pub old_target: Option<String>,
    pub new_target: Option<String>,
}

/// What a file's diff shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Body {
    /// Its hunks; empty for a pure rename, a mode change, a symlink or an empty new file.
    Text(Vec<Hunk>),
    /// "binary file, N KiB", the size of its newest side rounded up.
    Binary { kib: u64 },
    /// Past [`MAX_DIFF_BYTES`] or [`MAX_DIFF_LINES`]: counts only, until [`load_whole`] reads it. An untracked file
    /// is not read whole for them: its lines are counted only up to just past the limit.
    TooLarge {
        added: u64,
        removed: u64,
        bytes: u64,
        lines: u64,
    },
}

/// One changed file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileChange {
    /// Relative to the worktree; the new path of a rename.
    pub path: PathBuf,
    /// The old path of a rename or copy.
    pub old_path: Option<PathBuf>,
    pub status: Status,
    pub mode: Option<ModeChange>,
    pub symlink: Option<SymlinkChange>,
    pub body: Body,
    /// For an uncommitted binary or too large file, whose body shows only sizes or counts: what an action compares
    /// to tell that the file changed since it was shown. `None` otherwise.
    pub stamp: Option<Stamp>,
}

/// The index blob and the worktree file's size and modification time of an uncommitted file, read without its
/// content. A rewrite that keeps the size within the same modification time is not seen, as with git's own index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stamp {
    index: Option<Vec<u8>>,
    len: Option<u64>,
    modified: Option<SystemTime>,
}

/// One commit of the session, with its diff against its first parent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Commit {
    pub sha: String,
    pub subject: String,
    pub files: Vec<FileChange>,
}

/// Why the commits are listed from a merge base instead of the session base.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BaseFallback {
    /// The base commit no longer exists: merge base of the base branch and `HEAD`.
    Gone,
    /// The base commit is not an ancestor of `HEAD` (history rewritten): merge base of the base and `HEAD`.
    NotAncestor,
}

/// The session's commits, oldest first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionCommits {
    /// The commit they are listed from (exclusive).
    pub from: String,
    /// Set when `from` is a merge base and not the session base.
    pub fallback: Option<BaseFallback>,
    pub commits: Vec<Commit>,
}

/// Both parts of a session's changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Changes {
    pub uncommitted: Vec<FileChange>,
    pub commits: SessionCommits,
}

/// Which diff [`load_whole`] reads again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source<'a> {
    Uncommitted,
    /// A session commit, by its full sha.
    Commit(&'a str),
}

/// Why the changes could not be read.
#[derive(Debug)]
pub enum ChangesError {
    Git(GitError),
    /// An untracked file could not be read.
    Read {
        path: PathBuf,
        source: io::Error,
    },
    /// Git's output did not have the expected shape, or the worktree changed between two calls.
    Unexpected(String),
    /// Neither the base commit nor a merge base with the base branch is there.
    NoBase {
        base: String,
    },
}

impl fmt::Display for ChangesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Git(error) => error.fmt(f),
            Self::Read { path, source } => {
                write!(f, "could not read `{}`: {source}", path.display())
            }
            Self::Unexpected(what) => {
                write!(f, "unexpected git output, refresh to read it again: {what}")
            }
            Self::NoBase { base } => write!(
                f,
                "the session base `{base}` is gone and no merge base with its branch was found"
            ),
        }
    }
}

impl Error for ChangesError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Git(error) => Some(error),
            Self::Read { source, .. } => Some(source),
            _ => None,
        }
    }
}

impl From<GitError> for ChangesError {
    fn from(error: GitError) -> Self {
        Self::Git(error)
    }
}

/// The changes of the session whose worktree is `worktree`, cut from `base_commit` on `base_branch` (the fields of
/// the session record).
pub fn read(
    git: &GitCli,
    worktree: &Path,
    base_commit: &str,
    base_branch: Option<&str>,
    trust: Trust,
) -> Result<Changes, ChangesError> {
    Ok(Changes {
        uncommitted: uncommitted(git, worktree, trust)?,
        commits: session_commits(git, worktree, base_commit, base_branch, trust)?,
    })
}

/// `HEAD` against the worktree, sorted by path: each file merges its accepted (index) and pending (worktree) hunks;
/// untracked files that are not ignored come as new files.
pub fn uncommitted(
    git: &GitCli,
    worktree: &Path,
    trust: Trust,
) -> Result<Vec<FileChange>, ChangesError> {
    read_uncommitted(&Reader::new(git, worktree, trust)?, worktree, true, &[])
}

/// One file of `source` read whole, past the limits ("Show anyway"); `None` when it is no longer changed.
pub fn load_whole(
    git: &GitCli,
    worktree: &Path,
    source: Source<'_>,
    path: &Path,
    trust: Trust,
) -> Result<Option<FileChange>, ChangesError> {
    let reader = Reader::new(git, worktree, trust)?;
    let files = match source {
        Source::Uncommitted => read_uncommitted(&reader, worktree, false, &[])?,
        Source::Commit(sha) => commit_files(&reader, worktree, checked_sha(sha)?, false)?,
    };
    Ok(files
        .into_iter()
        .find(|file| file.path == path || file.old_path.as_deref() == Some(path)))
}

/// The commits `<base>..HEAD`, oldest first, each with its diff; from the merge base when the base is gone (with
/// `base_branch`) or not an ancestor of `HEAD`, and [`SessionCommits::fallback`] says so.
pub fn session_commits(
    git: &GitCli,
    worktree: &Path,
    base_commit: &str,
    base_branch: Option<&str>,
    trust: Trust,
) -> Result<SessionCommits, ChangesError> {
    let reader = Reader::new(git, worktree, trust)?;
    let no_base = || ChangesError::NoBase {
        base: base_commit.to_owned(),
    };
    let base = match checked_sha(base_commit) {
        Ok(sha) => revision(git, worktree, &format!("{sha}^{{commit}}"))?,
        Err(_) => None,
    };
    let (from, fallback) = match base {
        Some(base) if is_ancestor(git, worktree, &base)? => (base, None),
        Some(base) => (
            merge_base(git, worktree, &base)?.ok_or_else(no_base)?,
            Some(BaseFallback::NotAncestor),
        ),
        None => {
            let branch = base_branch.ok_or_else(no_base)?;
            let tip = revision(git, worktree, &format!("refs/heads/{branch}^{{commit}}"))?
                .ok_or_else(no_base)?;
            (
                merge_base(git, worktree, &tip)?.ok_or_else(no_base)?,
                Some(BaseFallback::Gone),
            )
        }
    };
    let range = format!("{from}..HEAD");
    let log = git.read(
        worktree,
        &[
            "log",
            "--no-show-signature",
            "--no-color",
            "--reverse",
            "-z",
            "--format=%H%x1f%s",
            &range,
            "--",
        ],
    )?;
    let mut commits = Vec::new();
    for record in log
        .split(|byte| *byte == 0)
        .filter(|record| !record.is_empty())
    {
        let record = String::from_utf8_lossy(record);
        let (sha, subject) = record.split_once('\x1f').unwrap_or((&record, ""));
        let sha = sha.trim().to_owned();
        let files = commit_files(&reader, worktree, checked_sha(&sha)?, true)?;
        commits.push(Commit {
            sha,
            subject: subject.to_owned(),
            files,
        });
    }
    Ok(SessionCommits {
        from,
        fallback,
        commits,
    })
}

/// The git calls of one read, and what keeps them from running the code of an untrusted checkout.
struct Reader<'a> {
    git: &'a GitCli,
    /// Global `-c` options, before every diff; empty when the checkout is trusted.
    overrides: Vec<String>,
    untrusted: bool,
}

impl<'a> Reader<'a> {
    fn new(git: &'a GitCli, worktree: &Path, trust: Trust) -> Result<Self, GitError> {
        let untrusted = trust == Trust::Untrusted;
        let mut overrides = Vec::new();
        if untrusted {
            overrides = git.without_repo_filters(worktree)?;
            // A worktree diff refreshes a stale index and writes it, which runs the `post-index-change` hook.
            overrides.extend(["-c".to_owned(), "core.hooksPath=/dev/null".to_owned()]);
        }
        Ok(Self {
            git,
            overrides,
            untrusted,
        })
    }

    /// One `git diff`, with the arguments of [`diff_args`].
    fn diff(
        &self,
        worktree: &Path,
        extra: &[&str],
        revisions: &[&str],
        paths: &[&str],
    ) -> Result<Vec<u8>, GitError> {
        // A submodule's own configuration is not looked at, so its worktree is not read.
        let mut extra = extra.to_vec();
        if self.untrusted {
            extra.push("--ignore-submodules=dirty");
        }
        let mut args: Vec<&str> = self.overrides.iter().map(String::as_str).collect();
        args.extend(diff_args(&extra, revisions, paths));
        self.git.read(worktree, &args)
    }
}

/// The uncommitted changes, of only `paths` (literal) when there are any.
fn read_uncommitted(
    reader: &Reader<'_>,
    worktree: &Path,
    limit: bool,
    paths: &[&str],
) -> Result<Vec<FileChange>, ChangesError> {
    let git = reader.git;
    let accepted = diff_files(
        reader,
        worktree,
        &["--cached"],
        paths,
        HunkState::Accepted,
        limit,
    )?;
    let pending = diff_files(reader, worktree, &[], paths, HunkState::Pending, limit)?;
    let mut files = accepted;
    for file in pending {
        match files.iter().position(|known| known.path == file.path) {
            Some(index) => {
                let known = files.remove(index);
                files.push(merged(known, file));
            }
            None => files.push(file),
        }
    }
    let mut args = vec![
        "--literal-pathspecs",
        "-c",
        "core.quotepath=off",
        "ls-files",
        "-z",
        "--others",
        "--exclude-standard",
        "--",
    ];
    args.extend_from_slice(paths);
    let others = git.read(worktree, &args)?;
    for rel in others
        .split(|byte| *byte == 0)
        .filter(|rel| !rel.is_empty())
    {
        let rel = rel.strip_suffix(b"/").unwrap_or(rel);
        files.push(untracked::untracked_file(worktree, rel, limit)?);
    }
    files.sort_by(|left, right| left.path.cmp(&right.path));
    stamp(git, worktree, &mut files)?;
    Ok(files)
}

/// Sets [`FileChange::stamp`] on the files whose body does not show their content.
fn stamp(git: &GitCli, worktree: &Path, files: &mut [FileChange]) -> Result<(), ChangesError> {
    let blind: Vec<usize> = (0..files.len())
        .filter(|&index| {
            matches!(
                files[index].body,
                Body::Binary { .. } | Body::TooLarge { .. }
            )
        })
        .collect();
    if blind.is_empty() {
        return Ok(());
    }
    let mut args = vec!["--literal-pathspecs", "ls-files", "--stage", "-z", "--"];
    let names: Vec<String> = blind
        .iter()
        .filter_map(|&index| files[index].path.to_str().map(str::to_owned))
        .collect();
    args.extend(names.iter().map(String::as_str));
    let staged = git.read(worktree, &args)?;
    // `<mode> <blob> <stage>\t<path>`, one record per stage.
    let mut blobs: Vec<(PathBuf, Vec<u8>)> = Vec::new();
    for record in staged
        .split(|byte| *byte == 0)
        .filter(|record| !record.is_empty())
    {
        if let Some(tab) = record.iter().position(|byte| *byte == b'\t') {
            blobs.push((path_from(&record[tab + 1..]), record[..tab].to_vec()));
        }
    }
    for index in blind {
        let file = &mut files[index];
        let meta = fs::symlink_metadata(worktree.join(&file.path)).ok();
        let index_blob: Vec<u8> = blobs
            .iter()
            .filter(|(path, _)| *path == file.path)
            .flat_map(|(_, blob)| blob.iter().copied().chain(*b"\n"))
            .collect();
        file.stamp = Some(Stamp {
            index: (!index_blob.is_empty()).then_some(index_blob),
            len: meta.as_ref().map(fs::Metadata::len),
            modified: meta.and_then(|meta| meta.modified().ok()),
        });
    }
    Ok(())
}

/// One file seen in both the index diff and the worktree diff.
fn merged(accepted: FileChange, pending: FileChange) -> FileChange {
    let mode = match (accepted.mode, pending.mode) {
        (Some(old), Some(new)) => (old.old != new.new).then_some(ModeChange {
            old: old.old,
            new: new.new,
        }),
        (old, new) => old.or(new),
    };
    let symlink = match (accepted.symlink, pending.symlink) {
        (Some(old), Some(new)) => Some(SymlinkChange {
            old_target: old.old_target,
            new_target: new.new_target,
        }),
        (old, new) => old.or(new),
    };
    let counts = |body: &Body| match body {
        Body::TooLarge {
            added,
            removed,
            bytes,
            lines,
        } => (*added, *removed, *bytes, *lines),
        Body::Text(hunks) => hunks.iter().fold(Counts::default(), |acc, hunk| {
            let added = hunk
                .lines
                .iter()
                .filter(|l| l.kind == LineKind::Added)
                .count() as u64;
            let removed = hunk
                .lines
                .iter()
                .filter(|l| l.kind == LineKind::Removed)
                .count() as u64;
            (
                acc.0 + added,
                acc.1 + removed,
                acc.2 + hunk.patch.len() as u64,
                acc.3 + hunk.lines.len() as u64,
            )
        }),
        Body::Binary { .. } => Counts::default(),
    };
    let body = match (accepted.body, pending.body) {
        (_, Body::Binary { kib }) | (Body::Binary { kib }, _) => Body::Binary { kib },
        (old @ Body::TooLarge { .. }, new) | (old, new @ Body::TooLarge { .. }) => {
            let (a, b) = (counts(&old), counts(&new));
            Body::TooLarge {
                added: a.0 + b.0,
                removed: a.1 + b.1,
                bytes: a.2 + b.2,
                lines: a.3 + b.3,
            }
        }
        (Body::Text(mut old), Body::Text(new)) => {
            old.extend(new);
            Body::Text(old)
        }
    };
    FileChange {
        path: pending.path,
        old_path: accepted.old_path.or(pending.old_path),
        status: accepted.status,
        mode,
        symlink,
        body,
        stamp: None,
    }
}

fn commit_files(
    reader: &Reader<'_>,
    worktree: &Path,
    sha: &str,
    limit: bool,
) -> Result<Vec<FileChange>, ChangesError> {
    let parent = format!("{sha}^1");
    diff_files(
        reader,
        worktree,
        &[&parent, sha],
        &[],
        HunkState::Committed,
        limit,
    )
}

/// The arguments every diff shares: no program the config names runs, and the output keeps git's default shape.
fn diff_args<'a>(extra: &[&'a str], revisions: &[&'a str], paths: &[&'a str]) -> Vec<&'a str> {
    let mut args = vec![
        "--literal-pathspecs",
        "-c",
        "core.quotepath=off",
        "diff",
        "--no-ext-diff",
        "--no-textconv",
        "-M",
        "--no-color",
        "--no-relative",
        // `diff.submodule=log` would print a `Submodule` log with no `diff --git` header to pair.
        "--submodule=short",
        "--src-prefix=a/",
        "--dst-prefix=b/",
    ];
    args.extend_from_slice(extra);
    args.extend_from_slice(revisions);
    args.push("--");
    args.extend_from_slice(paths);
    args
}

/// One diff (`revisions` as `git diff` takes them), each raw entry paired with its patch sections.
fn diff_files(
    reader: &Reader<'_>,
    worktree: &Path,
    revisions: &[&str],
    paths: &[&str],
    state: HunkState,
    limit: bool,
) -> Result<Vec<FileChange>, ChangesError> {
    let git = reader.git;
    let raw = reader.diff(worktree, &["--raw", "-z", "--no-abbrev"], revisions, paths)?;
    let entries = parse::parse_raw(&raw).map_err(ChangesError::Unexpected)?;
    let (entries, unmerged) = parse::split_unmerged(entries);
    let patch = reader.diff(worktree, &["--patch", "--unified=3"], revisions, paths)?;
    let mut sections = parse::split_sections(&patch).into_iter();
    let mut files = Vec::new();
    for entry in &entries {
        let expected = parse::expected_header(entry);
        let mut parsed = Vec::new();
        for _ in 0..parse::sections_for(entry) {
            let lines = sections.next().ok_or_else(|| {
                ChangesError::Unexpected(format!(
                    "no patch for `{}`",
                    String::from_utf8_lossy(&entry.path)
                ))
            })?;
            if lines.first().copied() != Some(expected.as_slice()) {
                return Err(ChangesError::Unexpected(format!(
                    "the patch of `{}` starts with `{}`",
                    String::from_utf8_lossy(&entry.path),
                    String::from_utf8_lossy(lines.first().copied().unwrap_or_default())
                )));
            }
            parsed.push(parse::parse_section(&lines, state, limit));
        }
        files.push(parse::file_change(entry, parsed, || {
            blob_kib(git, worktree, entry).unwrap_or(0)
        }));
    }
    if sections.next().is_some() {
        return Err(ChangesError::Unexpected(
            "more patches than files".to_owned(),
        ));
    }
    files.extend(unmerged.iter().map(|path| FileChange {
        path: path_from(path),
        old_path: None,
        status: Status::Conflicted,
        mode: None,
        symlink: None,
        body: Body::Text(Vec::new()),
        stamp: None,
    }));
    Ok(files)
}

/// The size of a binary file's newest side: the blob git names, or the worktree file when git has not hashed it.
fn blob_kib(git: &GitCli, worktree: &Path, entry: &parse::RawEntry) -> Option<u64> {
    let unhashed = |sha: &str| sha.bytes().all(|byte| byte == b'0');
    let sha = if entry.new_mode == 0 {
        &entry.old_sha
    } else if unhashed(&entry.new_sha) {
        let len = fs::symlink_metadata(worktree.join(path_from(&entry.path)))
            .ok()?
            .len();
        return Some(kib_of(len));
    } else {
        &entry.new_sha
    };
    let sha = checked_sha(sha).ok()?;
    let output = git.read(worktree, &["cat-file", "-s", sha]).ok()?;
    let size = String::from_utf8_lossy(line(&output)).trim().parse().ok()?;
    Some(kib_of(size))
}

/// Bytes as KiB, rounded up.
pub(crate) fn kib_of(bytes: u64) -> u64 {
    bytes.div_ceil(1024)
}

/// A commit id given to git as an argument: hex only, so it can never be read as an option.
fn checked_sha(sha: &str) -> Result<&str, ChangesError> {
    if (4..=64).contains(&sha.len()) && sha.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        Ok(sha)
    } else {
        Err(ChangesError::Unexpected(format!(
            "`{sha}` is not a commit id"
        )))
    }
}

fn revision(git: &GitCli, worktree: &Path, spec: &str) -> Result<Option<String>, ChangesError> {
    let output = git.run(worktree, &["rev-parse", "--verify", "--quiet", spec])?;
    Ok(output
        .status
        .success()
        .then(|| String::from_utf8_lossy(line(&output.stdout)).into_owned()))
}

fn is_ancestor(git: &GitCli, worktree: &Path, base: &str) -> Result<bool, ChangesError> {
    let args = ["merge-base", "--is-ancestor", base, "HEAD"];
    let output = git.run(worktree, &args)?;
    match output.status.code() {
        Some(0) => Ok(true),
        Some(1) => Ok(false),
        _ => Err(GitCli::rejected(worktree, &args, &output).into()),
    }
}

fn merge_base(git: &GitCli, worktree: &Path, other: &str) -> Result<Option<String>, ChangesError> {
    let args = ["merge-base", other, "HEAD"];
    let output = git.run(worktree, &args)?;
    match output.status.code() {
        Some(0) => Ok(Some(
            String::from_utf8_lossy(line(&output.stdout)).into_owned(),
        )),
        Some(1) => Ok(None),
        _ => Err(GitCli::rejected(worktree, &args, &output).into()),
    }
}
