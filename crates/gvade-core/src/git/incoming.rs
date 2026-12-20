//! Refusing an operation that would rewrite what git or the workflow runs from the checkout (Q-289): `git switch`,
//! `git merge` and `git reset` first write the target's files, the hooks folder among them, and only then run
//! `post-checkout`, `post-merge` or `reference-transaction` from it, so a hook the trust gate never hashed would run.
//! The check runs before any of them starts, against what the operation would write in the working tree.
//!
//! Paths are compared without case (a case-insensitive file system writes `.GitHooks/x` into `.githooks`) and read
//! with `-z`, so spaces, quotes and non-ASCII names come through as they are.

use std::path::Path;

use crate::git::{GitCli, GitError};
use crate::trust::git_watched;

/// What the working tree would move to.
pub(crate) enum Target<'a> {
    /// From `HEAD` to this commit (`switch`, `reset --keep`).
    Commit(&'a str),
    /// `HEAD` merged with this commit: only what the merge would write, a fast-forward included.
    Merge(&'a str),
    /// Back to `HEAD` from the index (`merge --abort`).
    Head,
}

/// Fails with [`GitError::RunsChanged`] when `target` changes a path of the trust list's git group, naming them.
pub(crate) fn refuse_changed_runs(
    git: &GitCli,
    root: &Path,
    operation: &str,
    target: Target,
) -> Result<(), GitError> {
    let watched = git_watched(git, root)?;
    if watched.is_empty() {
        return Ok(());
    }
    let watched: Vec<String> = watched.iter().map(|path| path.to_lowercase()).collect();
    let changed = match target {
        Target::Commit(to) => between(git, root, to)?,
        Target::Merge(theirs) => match merged_tree(git, root, theirs)? {
            Some(tree) => between(git, root, &tree)?,
            // A git older than 2.38, or a merge git would refuse anyway: every difference counts.
            None => between(git, root, theirs)?,
        },
        Target::Head => git.read(
            root,
            &[
                "diff-index",
                "--cached",
                "-z",
                "--name-only",
                "--no-renames",
                "HEAD",
                "--",
            ],
        )?,
    };
    let files: Vec<String> = changed
        .split(|byte| *byte == 0)
        .filter(|path| !path.is_empty())
        .map(|path| String::from_utf8_lossy(path).into_owned())
        .filter(|path| {
            let lower = path.to_lowercase();
            watched.iter().any(|watched| touches(&lower, watched))
        })
        .collect();
    if files.is_empty() {
        Ok(())
    } else {
        Err(GitError::RunsChanged {
            path: root.to_owned(),
            operation: operation.to_owned(),
            files,
        })
    }
}

/// Whether a change of `path` reaches `watched`: the same path, one inside it, or a folder or link on its way.
fn touches(path: &str, watched: &str) -> bool {
    watched.is_empty()
        || path == watched
        || path
            .strip_prefix(watched)
            .is_some_and(|rest| rest.starts_with('/'))
        || watched
            .strip_prefix(path)
            .is_some_and(|rest| rest.starts_with('/'))
}

/// The paths that differ between `HEAD` (no commit yet: an empty tree) and `to`, `-z` separated.
fn between(git: &GitCli, root: &Path, to: &str) -> Result<Vec<u8>, GitError> {
    let born = git
        .run(root, &["rev-parse", "--verify", "--quiet", "HEAD^{commit}"])?
        .status
        .success();
    if born {
        git.read(
            root,
            &[
                "diff-tree",
                "-r",
                "-z",
                "--name-only",
                "--no-renames",
                "HEAD",
                to,
                "--",
            ],
        )
    } else {
        git.read(
            root,
            &[
                "ls-tree",
                "-r",
                "-z",
                "--name-only",
                "--full-tree",
                to,
                "--",
            ],
        )
    }
}

/// The tree `git merge` of `theirs` into `HEAD` would write, conflicts included, or `None` when git cannot say.
fn merged_tree(git: &GitCli, root: &Path, theirs: &str) -> Result<Option<String>, GitError> {
    let output = git.run(root, &["merge-tree", "--write-tree", "-z", "HEAD", theirs])?;
    // 0: a clean merge, 1: with conflicts; both print the tree first.
    if !matches!(output.status.code(), Some(0 | 1)) {
        return Ok(None);
    }
    let first = output
        .stdout
        .split(|byte| *byte == 0 || *byte == b'\n')
        .next()
        .unwrap_or_default();
    let tree = String::from_utf8_lossy(first).trim().to_owned();
    Ok((!tree.is_empty() && tree.bytes().all(|byte| byte.is_ascii_hexdigit())).then_some(tree))
}
