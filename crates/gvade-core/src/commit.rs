//! Committing what is accepted in a session's worktree (T9, Q-254), and the message the commit box starts with.
//!
//! The commit is a plain `git commit` through [`GitCli`], never with `--no-verify`: the repo's own hooks run, which
//! is safe because a session only exists past T8's trust gate. Only the index is committed, so pending hunks stay in
//! the worktree.

use std::error::Error;
use std::fmt;
use std::path::Path;

use regex::Regex;

use crate::git::{GitCli, GitError, line};
use crate::workflow;

/// The task id pattern when `gw.json` names none or an unusable one: a capital letter and a number.
const DEFAULT_TASK_ID: &str = r"[A-Z]\d+[a-z]?";

/// Words in the log's task row after which the task in progress is named.
const IN_PROGRESS_MARKERS: [&str; 2] = ["in progress", "en curso"];

/// Why a commit was not made.
#[derive(Debug)]
pub enum CommitError {
    /// The index holds nothing that differs from `HEAD`; git was not run.
    NothingAccepted,
    /// `git commit` ran and failed, a refusing hook among the reasons; `output` is what it printed, standard output
    /// then standard error, so the hook's own words are there.
    Refused { output: String },
    /// Git could not be asked.
    Git(GitError),
}

impl fmt::Display for CommitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NothingAccepted => {
                write!(f, "nothing is accepted: accept a file or hunk to commit it")
            }
            Self::Refused { output } => write!(f, "the commit was refused: {output}"),
            Self::Git(error) => write!(f, "{error}"),
        }
    }
}

impl Error for CommitError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Git(error) => Some(error),
            _ => None,
        }
    }
}

impl From<GitError> for CommitError {
    fn from(error: GitError) -> Self {
        Self::Git(error)
    }
}

/// Commits what is accepted (the index) in the worktree at `root` with `message`, and gives the new commit's full
/// sha. Nothing accepted is refused before git runs; a hook's refusal comes back with its output.
pub fn commit(git: &GitCli, root: &Path, message: &str) -> Result<String, CommitError> {
    if !has_accepted(git, root)? {
        return Err(CommitError::NothingAccepted);
    }
    let output = git.run(root, &["commit", "--quiet", "-m", message])?;
    if !output.status.success() {
        let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
        text.push_str(&String::from_utf8_lossy(&output.stderr));
        return Err(CommitError::Refused {
            output: text.trim().to_owned(),
        });
    }
    let sha = git.read(root, &["rev-parse", "--verify", "HEAD"])?;
    Ok(String::from_utf8_lossy(line(&sha)).into_owned())
}

/// Whether the index differs from `HEAD` (from the empty tree on a branch without commits).
fn has_accepted(git: &GitCli, root: &Path) -> Result<bool, CommitError> {
    let args = [
        "diff",
        "--cached",
        "--quiet",
        "--no-ext-diff",
        "--no-textconv",
        "--ignore-submodules=none",
    ];
    let output = git.run(root, &args)?;
    match output.status.code() {
        Some(0) => Ok(false),
        Some(1) => Ok(true),
        _ => Err(GitCli::rejected(root, &args, &output).into()),
    }
}

/// The message the commit box starts with for the worktree at `root`: `<task id>: ` when the workflow log names a
/// task in progress, `type(<task id>): ` when `gw.json` also sets `commitFormat` to `conventional`, empty elsewhere.
pub fn prefilled_message(root: &Path) -> String {
    let card = workflow::read_card(root, None);
    let Some(task) = card.task else {
        return String::new();
    };
    let paths = workflow::read_paths(root, &mut Vec::new());
    let Some(id) = task_id(&task, paths.task_id.as_deref()) else {
        return String::new();
    };
    if paths.conventional {
        format!("type({id}): ")
    } else {
        format!("{id}: ")
    }
}

/// The id of the task in progress in the log's task row: the first id after an "in progress" marker, or the first
/// id of the row when it has no marker.
fn task_id(row: &str, pattern: Option<&str>) -> Option<String> {
    let whole = |pattern: &str| Regex::new(&format!(r"\b(?:{pattern})\b")).ok();
    let id = pattern.and_then(whole).or_else(|| whole(DEFAULT_TASK_ID))?;
    let lower = row.to_lowercase();
    let start = IN_PROGRESS_MARKERS
        .iter()
        .filter_map(|marker| lower.find(marker).map(|at| at + marker.len()))
        .min()
        // Lower-casing can move byte offsets in rare scripts: fall back to the whole row.
        .filter(|at| row.is_char_boundary(*at))
        .unwrap_or(0);
    id.find(&row[start..])
        .or_else(|| id.find(row))
        .map(|found| found.as_str().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_id_after_the_in_progress_marker_wins_over_earlier_ones() {
        let row = "`0.1` (shell). T4, T5 done. In progress: T9 (diff view)";
        assert_eq!(task_id(row, None).as_deref(), Some("T9"));
    }

    #[test]
    fn a_row_without_a_marker_gives_its_first_id() {
        assert_eq!(task_id("F0 — the workflow", None).as_deref(), Some("F0"));
    }

    #[test]
    fn a_row_without_an_id_gives_none() {
        assert_eq!(task_id("nothing yet", None), None);
    }

    #[test]
    fn the_configured_pattern_is_used_and_a_broken_one_falls_back() {
        assert_eq!(
            task_id("work on ABC-12", Some(r"[A-Z]+-\d+")).as_deref(),
            Some("ABC-12")
        );
        assert_eq!(task_id("work on T3", Some("(")).as_deref(), Some("T3"));
    }

    #[test]
    fn an_id_inside_a_word_is_not_taken() {
        assert_eq!(
            task_id("the A1B2C chunk, then D7", None).as_deref(),
            Some("D7")
        );
    }
}
