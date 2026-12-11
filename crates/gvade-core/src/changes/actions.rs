//! Accept, take back, reject and undo of a checkout's uncommitted changes (T9, Q-251, Q-252; the workspace's, T11).
//!
//! Every action carries the [`FileChange`] (and [`Hunk`]) it was built from: when the worktree changed since, it does
//! nothing and returns [`ActionError::Stale`], and the caller refreshes. A file action checks that the file still
//! reads the same; a hunk action checks with `git apply --check` that the hunk still applies. A reject first saves
//! what it discards under the folder of its [`Checkout`], as `<UTC time>.patch`; the newest of those is what
//! [`undo_last_reject`] applies again. Patch files are never deleted here.

use crate::trust::TrustProof;
use std::error::Error;
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::git::{GitCli, GitError, Trust, line, path_from};

use super::parse::quoted;
use super::{Body, ChangesError, FileChange, Hunk, HunkState, Reader, Status, read_uncommitted};

/// Whose rejects are saved: each has its own folder under `<common git dir>/gvade`, so a session called `workspace`
/// shares nothing with the workspace checkout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Checkout<'a> {
    /// The workspace checkout: `workspace-rejected/`, or `workspace-rejected/worktrees/<id>/` when the workspace is a
    /// linked worktree, so that no two checkouts undo each other's rejects.
    Workspace,
    /// An agent session's worktree, by the session's name: `rejected/<name>/`.
    Session(&'a str),
}

/// Why an action did nothing.
#[derive(Debug)]
pub enum ActionError {
    /// Git or the changes could not be read.
    Changes(ChangesError),
    /// The file changed since it was shown (or the hunk no longer applies): refresh and try again.
    Stale { path: PathBuf },
    /// An untracked file is accepted or rejected whole, never by hunk.
    UntrackedHunk { path: PathBuf },
    /// The change is accepted: it is taken back before it can be rejected.
    Accepted { path: PathBuf },
    /// The action does not apply to this change (a committed hunk, a conflicted file, a hunk in the wrong state).
    Unsupported { path: PathBuf, why: &'static str },
    /// The session name cannot be a folder name.
    SessionName { name: String },
    /// The patch could not be saved: nothing was rejected.
    Save { path: PathBuf, source: io::Error },
    /// There is no saved reject; `session` is `None` for the workspace checkout.
    NothingToUndo { session: Option<String> },
    /// The last reject no longer applies: the person applies `patch` by hand.
    UndoFailed { patch: PathBuf, reason: String },
}

impl fmt::Display for ActionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Changes(error) => error.fmt(f),
            Self::Stale { path } => write!(
                f,
                "`{}` changed since shown: refresh to see it again",
                path.display()
            ),
            Self::UntrackedHunk { path } => write!(
                f,
                "`{}` is untracked: it is accepted or rejected whole, not by hunk",
                path.display()
            ),
            Self::Accepted { path } => write!(
                f,
                "`{}` has accepted changes: take them back before rejecting",
                path.display()
            ),
            Self::Unsupported { path, why } => write!(f, "`{}`: {why}", path.display()),
            Self::SessionName { name } => {
                write!(f, "`{name}` cannot name the folder of saved rejects")
            }
            Self::Save { path, source } => write!(
                f,
                "could not save the patch `{}`, nothing was rejected: {source}",
                path.display()
            ),
            Self::NothingToUndo {
                session: Some(session),
            } => write!(f, "session `{session}` has no reject to undo"),
            Self::NothingToUndo { session: None } => {
                write!(f, "the workspace has no reject to undo")
            }
            Self::UndoFailed { patch, reason } => write!(
                f,
                "the reject no longer applies; its patch is kept in `{}` to apply by hand: {reason}",
                patch.display()
            ),
        }
    }
}

impl Error for ActionError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Changes(error) => Some(error),
            Self::Save { source, .. } => Some(source),
            _ => None,
        }
    }
}

impl From<ChangesError> for ActionError {
    fn from(error: ChangesError) -> Self {
        Self::Changes(error)
    }
}

impl From<GitError> for ActionError {
    fn from(error: GitError) -> Self {
        Self::Changes(ChangesError::Git(error))
    }
}

/// Puts the whole file in the index: `git add`, or `git rm --cached` for a deleted file.
pub fn accept_file(
    git: &GitCli,
    trust: TrustProof,
    worktree: &Path,
    file: &FileChange,
) -> Result<(), ActionError> {
    trust.allows(worktree)?;
    actionable(file)?;
    not_a_repository(worktree, file)?;
    unchanged(git, worktree, file)?;
    let path = utf8(&file.path)?;
    if file.status == Status::Deleted {
        index_paths(git, worktree, &["rm", "--cached", "--quiet"], &[path])?;
    } else {
        index_paths(git, worktree, &["add", "--all"], &[path])?;
    }
    Ok(())
}

/// Takes the whole file out of the index (`git restore --staged`); its worktree content stays.
pub fn take_back_file(
    git: &GitCli,
    trust: TrustProof,
    worktree: &Path,
    file: &FileChange,
) -> Result<(), ActionError> {
    trust.allows(worktree)?;
    actionable(file)?;
    unchanged(git, worktree, file)?;
    let mut paths = vec![utf8(&file.path)?];
    if let Some(old) = &file.old_path {
        paths.push(utf8(old)?);
    }
    if has_head(git, worktree)? {
        index_paths(git, worktree, &["restore", "--staged"], &paths)?;
    } else {
        // No commit yet: nothing to restore from, the paths simply leave the index.
        index_paths(
            git,
            worktree,
            &["rm", "--cached", "--quiet", "--ignore-unmatch"],
            &paths,
        )?;
    }
    Ok(())
}

/// Puts a pending hunk in the index (`git apply --cached --recount`).
pub fn accept_hunk(
    git: &GitCli,
    trust: TrustProof,
    worktree: &Path,
    file: &FileChange,
    hunk: &Hunk,
) -> Result<(), ActionError> {
    trust.allows(worktree)?;
    hunk_actionable(file, hunk, HunkState::Pending)?;
    let patch = hunk_patch(file, hunk)?;
    // The worktree still holds the hunk and the index does not: otherwise the view is out of date.
    applies(git, worktree, file, &patch, &["-R"])?;
    applies(git, worktree, file, &patch, &["--cached"])?;
    apply(git, worktree, &patch, &["--cached"])?;
    Ok(())
}

/// Takes an accepted hunk out of the index (`git apply -R --cached`); the worktree keeps it.
pub fn take_back_hunk(
    git: &GitCli,
    trust: TrustProof,
    worktree: &Path,
    file: &FileChange,
    hunk: &Hunk,
) -> Result<(), ActionError> {
    trust.allows(worktree)?;
    hunk_actionable(file, hunk, HunkState::Accepted)?;
    let patch = hunk_patch(file, hunk)?;
    applies(git, worktree, file, &patch, &["-R", "--cached"])?;
    apply(git, worktree, &patch, &["-R", "--cached"])?;
    Ok(())
}

/// Discards the file's pending changes after saving them: a tracked file goes back to the index (`git restore`), an
/// untracked file is deleted. Returns the saved patch.
pub fn reject_file(
    git: &GitCli,
    trust: TrustProof,
    worktree: &Path,
    checkout: Checkout<'_>,
    file: &FileChange,
) -> Result<PathBuf, ActionError> {
    trust.allows(worktree)?;
    actionable(file)?;
    not_a_repository(worktree, file)?;
    let folder = rejects_folder(git, worktree, checkout)?;
    unchanged(git, worktree, file)?;
    let path = utf8(&file.path)?;
    if file.status == Status::Untracked {
        let patch = new_file_patch(git, worktree, path)?;
        let saved = save(&folder, &patch)?;
        fs::remove_file(worktree.join(&file.path)).map_err(|source| {
            ActionError::Changes(ChangesError::Read {
                path: file.path.clone(),
                source,
            })
        })?;
        return Ok(saved);
    }
    if has_accepted(git, worktree, path)? {
        return Err(ActionError::Accepted {
            path: file.path.clone(),
        });
    }
    let patch = git.read(
        worktree,
        &[
            "--literal-pathspecs",
            "-c",
            "core.quotepath=off",
            "diff",
            "--binary",
            "--no-ext-diff",
            "--no-textconv",
            "--no-color",
            "--no-relative",
            // The repository's `diff.context` or `diff.submodule` must not shape a patch `git apply` then refuses.
            "--unified=3",
            "--submodule=short",
            "--src-prefix=a/",
            "--dst-prefix=b/",
            "--",
            path,
        ],
    )?;
    let saved = save(&folder, &patch)?;
    index_paths(git, worktree, &["restore", "--worktree"], &[path])?;
    Ok(saved)
}

/// Discards a pending hunk after saving it (`git apply -R` on the worktree). Returns the saved patch.
pub fn reject_hunk(
    git: &GitCli,
    trust: TrustProof,
    worktree: &Path,
    checkout: Checkout<'_>,
    file: &FileChange,
    hunk: &Hunk,
) -> Result<PathBuf, ActionError> {
    trust.allows(worktree)?;
    if hunk.state == HunkState::Accepted && file.status != Status::Untracked {
        return Err(ActionError::Accepted {
            path: file.path.clone(),
        });
    }
    hunk_actionable(file, hunk, HunkState::Pending)?;
    let folder = rejects_folder(git, worktree, checkout)?;
    let patch = hunk_patch(file, hunk)?;
    // Still in the worktree, and not staged since it was shown: reverting the worktree alone would leave it in the
    // index, to be committed.
    applies(git, worktree, file, &patch, &["-R"])?;
    applies(git, worktree, file, &patch, &["--cached"])?;
    let saved = save(&folder, &patch)?;
    apply(git, worktree, &patch, &["-R"])?;
    Ok(saved)
}

/// Applies the checkout's newest saved reject again (`git apply`) and returns its patch file, which stays.
pub fn undo_last_reject(
    git: &GitCli,
    trust: TrustProof,
    worktree: &Path,
    checkout: Checkout<'_>,
) -> Result<PathBuf, ActionError> {
    trust.allows(worktree)?;
    let folder = rejects_folder(git, worktree, checkout)?;
    let last = fs::read_dir(&folder)
        .ok()
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().is_some_and(|ext| ext == "patch"))
        .max()
        .ok_or_else(|| ActionError::NothingToUndo {
            session: match checkout {
                Checkout::Workspace => None,
                Checkout::Session(name) => Some(name.to_owned()),
            },
        })?;
    let failed = |reason: String| ActionError::UndoFailed {
        patch: last.clone(),
        reason,
    };
    let patch = fs::read(&last).map_err(|error| failed(error.to_string()))?;
    let reason = |error: ActionError| match error {
        ActionError::Changes(ChangesError::Git(GitError::Failed { stderr, .. })) => stderr,
        other => other.to_string(),
    };
    apply(git, worktree, &patch, &["--check"]).map_err(|error| failed(reason(error)))?;
    apply(git, worktree, &patch, &[]).map_err(|error| failed(reason(error)))?;
    Ok(last)
}

fn actionable(file: &FileChange) -> Result<(), ActionError> {
    if file.status == Status::Conflicted {
        return Err(ActionError::Unsupported {
            path: file.path.clone(),
            why: "the conflict is resolved first",
        });
    }
    Ok(())
}

/// A nested repository or a worktree inside the checkout is listed as one untracked folder: adding it would record a
/// gitlink, and it has no patch to save before deleting it.
fn not_a_repository(worktree: &Path, file: &FileChange) -> Result<(), ActionError> {
    let folder = || fs::symlink_metadata(worktree.join(&file.path)).is_ok_and(|meta| meta.is_dir());
    if file.status == Status::Untracked && folder() {
        return Err(ActionError::Unsupported {
            path: file.path.clone(),
            why: "a repository or worktree inside the checkout is not accepted or rejected as a file",
        });
    }
    Ok(())
}

fn hunk_actionable(file: &FileChange, hunk: &Hunk, wanted: HunkState) -> Result<(), ActionError> {
    if file.status == Status::Untracked {
        return Err(ActionError::UntrackedHunk {
            path: file.path.clone(),
        });
    }
    actionable(file)?;
    if hunk.state != wanted {
        return Err(ActionError::Unsupported {
            path: file.path.clone(),
            why: match hunk.state {
                HunkState::Committed => "a committed hunk is read-only",
                HunkState::Accepted => "the hunk is already accepted",
                HunkState::Pending => "the hunk is not accepted",
            },
        });
    }
    Ok(())
}

/// Fails with [`ActionError::Stale`] unless `file` reads now as it did when shown. Only its own paths are read
/// again, within the limits; whole only when it was shown whole and is now past them.
fn unchanged(git: &GitCli, worktree: &Path, file: &FileChange) -> Result<(), ActionError> {
    let mut paths = vec![utf8(&file.path)?];
    if let Some(old) = &file.old_path {
        paths.push(utf8(old)?);
    }
    // Every action holds the trust proof of this checkout.
    let reader = Reader::new(git, worktree, Trust::Trusted)?;
    let limited = read_uncommitted(&reader, worktree, true, &paths)?;
    if limited.contains(file) {
        return Ok(());
    }
    let shown_whole = !matches!(file.body, Body::TooLarge { .. });
    let now_too_large = limited
        .iter()
        .any(|now| now.path == file.path && matches!(now.body, Body::TooLarge { .. }));
    if shown_whole
        && now_too_large
        && read_uncommitted(&reader, worktree, false, &paths)?.contains(file)
    {
        return Ok(());
    }
    Err(ActionError::Stale {
        path: file.path.clone(),
    })
}

/// The hunk's patch as `git apply` takes it for one hunk: a rename or copy header would move the whole file with
/// it, so the hunk is written against the new path only.
fn hunk_patch(file: &FileChange, hunk: &Hunk) -> Result<Vec<u8>, ActionError> {
    if file.old_path.is_none() {
        return Ok(hunk.patch.clone());
    }
    let path = utf8(&file.path)?.as_bytes();
    let renaming: [&[u8]; 6] = [
        b"similarity index ",
        b"dissimilarity index ",
        b"rename from ",
        b"rename to ",
        b"copy from ",
        b"copy to ",
    ];
    let mut out = Vec::with_capacity(hunk.patch.len());
    let mut in_header = true;
    for line in hunk.patch.split_inclusive(|byte| *byte == b'\n') {
        if in_header && line.starts_with(b"@@") {
            in_header = false;
        }
        if !in_header {
            out.extend_from_slice(line);
        } else if renaming.iter().any(|prefix| line.starts_with(prefix)) {
            continue;
        } else if line.starts_with(b"diff --git ") {
            out.extend_from_slice(b"diff --git ");
            out.extend(quoted("a/", path));
            out.push(b' ');
            out.extend(quoted("b/", path));
            out.push(b'\n');
        } else if line.starts_with(b"--- ") && !line.starts_with(b"--- /dev/null") {
            out.extend_from_slice(b"--- ");
            out.extend(quoted("a/", path));
            out.push(b'\n');
        } else {
            out.extend_from_slice(line);
        }
    }
    Ok(out)
}

/// Fails with [`ActionError::Stale`] unless the hunk applies with `flags` (`git apply --check`).
fn applies(
    git: &GitCli,
    worktree: &Path,
    file: &FileChange,
    patch: &[u8],
    flags: &[&str],
) -> Result<(), ActionError> {
    let mut check = vec!["--check"];
    check.extend_from_slice(flags);
    match apply(git, worktree, patch, &check) {
        Err(ActionError::Changes(ChangesError::Git(GitError::Failed { .. }))) => {
            Err(ActionError::Stale {
                path: file.path.clone(),
            })
        }
        other => other,
    }
}

/// `git apply` of `patch` from standard input; whitespace settings of the repository do not refuse it.
fn apply(git: &GitCli, worktree: &Path, patch: &[u8], flags: &[&str]) -> Result<(), ActionError> {
    let mut args = vec!["apply", "--recount", "--whitespace=nowarn"];
    args.extend_from_slice(flags);
    args.push("-");
    git.read_with(worktree, &args, &[], patch)?;
    Ok(())
}

/// A git command that takes literal paths after `--`.
fn index_paths(
    git: &GitCli,
    worktree: &Path,
    command: &[&str],
    paths: &[&str],
) -> Result<(), ActionError> {
    let mut args = vec!["--literal-pathspecs"];
    args.extend_from_slice(command);
    args.push("--");
    args.extend_from_slice(paths);
    git.read(worktree, &args)?;
    Ok(())
}

fn has_head(git: &GitCli, worktree: &Path) -> Result<bool, ActionError> {
    let output = git.run(
        worktree,
        &["rev-parse", "--verify", "--quiet", "HEAD^{commit}"],
    )?;
    Ok(output.status.success())
}

/// Whether the index holds a change of `path` against `HEAD` (or any entry of it, with no commit yet).
fn has_accepted(git: &GitCli, worktree: &Path, path: &str) -> Result<bool, ActionError> {
    let base = if has_head(git, worktree)? {
        "HEAD"
    } else {
        // The empty tree.
        "4b825dc642cb6eb9a060e54bf8d69288fbee4904"
    };
    let args = [
        "--literal-pathspecs",
        "diff",
        "--cached",
        "--quiet",
        "--no-ext-diff",
        "--no-textconv",
        base,
        "--",
        path,
    ];
    let output = git.run(worktree, &args)?;
    match output.status.code() {
        Some(0) => Ok(false),
        Some(1) => Ok(true),
        _ => Err(GitCli::rejected(worktree, &args, &output).into()),
    }
}

/// An untracked file as a new-file patch, binary content included (`--binary`).
fn new_file_patch(git: &GitCli, worktree: &Path, path: &str) -> Result<Vec<u8>, ActionError> {
    let args = [
        "-c",
        "core.quotepath=off",
        "diff",
        "--no-index",
        "--binary",
        "--unified=3",
        "--no-ext-diff",
        "--no-textconv",
        "--no-color",
        "--src-prefix=a/",
        "--dst-prefix=b/",
        "--",
        "/dev/null",
        path,
    ];
    let output = git.run(worktree, &args)?;
    // `--no-index` exits 1 when the sides differ, which they always do here.
    match output.status.code() {
        Some(1) if !output.stdout.is_empty() => Ok(output.stdout),
        _ => Err(GitCli::rejected(worktree, &args, &output).into()),
    }
}

/// The folder of `checkout`'s rejects under `<common git dir>/gvade`, not created yet.
fn rejects_folder(
    git: &GitCli,
    worktree: &Path,
    checkout: Checkout<'_>,
) -> Result<PathBuf, ActionError> {
    if let Checkout::Session(name) = checkout {
        let plain = !name.is_empty()
            && name != "."
            && name != ".."
            && !name.contains(['/', '\\', ':', '\0']);
        if !plain {
            return Err(ActionError::SessionName {
                name: name.to_owned(),
            });
        }
    }
    let output = git.read(worktree, &["rev-parse", "--git-common-dir"])?;
    let gvade = worktree.join(path_from(line(&output))).join("gvade");
    Ok(match checkout {
        Checkout::Workspace => {
            let folder = gvade.join("workspace-rejected");
            match linked_worktree(git, worktree)? {
                Some(id) => folder.join("worktrees").join(id),
                None => folder,
            }
        }
        Checkout::Session(name) => gvade.join("rejected").join(name),
    })
}

/// The name of the checkout's own git dir when it is a linked worktree (`<common git dir>/worktrees/<name>`).
fn linked_worktree(git: &GitCli, worktree: &Path) -> Result<Option<OsString>, ActionError> {
    let output = git.read(worktree, &["rev-parse", "--git-dir"])?;
    let dir = worktree.join(path_from(line(&output)));
    let linked = dir.parent().and_then(Path::file_name) == Some(OsStr::new("worktrees"));
    Ok(dir.file_name().filter(|_| linked).map(OsStr::to_owned))
}

/// Writes `patch` to a new `<UTC time>.patch` in `folder`; the time sorts by name, a clash gets a suffix.
fn save(folder: &Path, patch: &[u8]) -> Result<PathBuf, ActionError> {
    let now = jiff::Timestamp::now();
    let stamp = format!(
        "{}.{:09}Z",
        now.strftime("%Y%m%dT%H%M%S"),
        now.subsec_nanosecond()
    );
    let failed = |path: &Path, source| ActionError::Save {
        path: path.to_path_buf(),
        source,
    };
    fs::create_dir_all(folder).map_err(|source| failed(folder, source))?;
    for attempt in 0..100 {
        let name = if attempt == 0 {
            format!("{stamp}.patch")
        } else {
            format!("{stamp}-{attempt:02}.patch")
        };
        let path = folder.join(name);
        match fs::File::create_new(&path) {
            Ok(mut out) => {
                let written = out.write_all(patch).and_then(|()| out.sync_all());
                if let Err(source) = written {
                    let _ = fs::remove_file(&path);
                    return Err(failed(&path, source));
                }
                return Ok(path);
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(source) => return Err(failed(&path, source)),
        }
    }
    Err(failed(
        folder,
        io::Error::new(io::ErrorKind::AlreadyExists, "no free patch name"),
    ))
}

/// A path git takes as an argument.
fn utf8(path: &Path) -> Result<&str, ActionError> {
    path.to_str().ok_or_else(|| {
        ActionError::Changes(ChangesError::Unexpected(format!(
            "`{}` is not UTF-8",
            path.display()
        )))
    })
}
