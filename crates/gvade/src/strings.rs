//! Every interface string, in English, in this module alone (Q-89), ready for translation. What git, the system or
//! the core's state file say about a failure goes through as they say it.

#![allow(non_snake_case)]

use crate::model::{GitAction, GitResult};
use std::path::Path;

use gvade_core::content::ReadError;
use gvade_core::git::status::Mark;
use gvade_core::git::{GitError, Head};
use gvade_core::questions::AnswerError;
use gvade_core::repos::{BrokenRepo, ReposError};
use gvade_core::state::{SetAside, StateError};
use gvade_core::time::{RelativeTime, TimeUnit};
use gvade_core::workflow::{Notice, Problem, SOURCE_LIMIT, Source};
use gvade_core::workspace::OpenError;

/// Start of the notice of a state file that was renamed.
pub fn STATE_SET_ASIDE() -> &'static str {
    "The saved state could not be used"
}
/// Start of the notice of a state file that could not be loaded nor renamed.
pub fn STATE_NOT_LOADED() -> &'static str {
    "The saved state could not be loaded"
}
/// Start of the notice of a failed save.
pub fn STATE_NOT_SAVED() -> &'static str {
    "Your changes could not be saved"
}
/// The system names no folder for the state file.
pub fn NO_CONFIG_FOLDER() -> &'static str {
    "No config folder was found: what you open will not be remembered."
}

/// The notice of a state file that was renamed.
pub fn state_set_aside(report: &SetAside) -> String {
    format!(
        "{} ({}). The file was kept as {}.",
        STATE_SET_ASIDE(),
        report.reason,
        report.moved_to.display()
    )
}

/// The notice of a state file that could not be loaded.
pub fn state_not_loaded(error: &StateError) -> String {
    format!("{}: {}", STATE_NOT_LOADED(), state_error(error))
}

/// The notice of a failed save.
pub fn state_not_saved(error: &StateError) -> String {
    format!("{}: {}", STATE_NOT_SAVED(), state_error(error))
}

fn state_error(error: &StateError) -> String {
    match error {
        StateError::SetAside {
            path,
            reason,
            source,
        } => format!(
            "{} could not be used ({reason}) and could not be renamed to keep it: {source}",
            path.display()
        ),
        StateError::Write {
            path,
            source,
            set_aside,
        } => {
            let failed = format!("{} could not be written: {source}", path.display());
            match set_aside {
                Some(report) => format!("{failed}. {}", state_set_aside(report)),
                None => failed,
            }
        }
    }
}

/// Opening a path where there is nothing.
pub fn path_not_found(path: &Path) -> String {
    format!("{} does not exist.", path.display())
}

/// Opening a path outside git.
pub fn not_a_repository(path: &Path) -> String {
    format!("{} is not inside a git repository.", path.display())
}

/// Opening a bare repository.
pub fn bare_repository(path: &Path) -> String {
    format!(
        "{} belongs to a bare repository, which has no files to show.",
        path.display()
    )
}

/// Opening a known repository that is no longer there.
pub fn repository_missing(path: &Path) -> String {
    format!(
        "{} is missing: it is gone or is no longer a git repository.",
        path.display()
    )
}

/// Opening a known repository that git or the filesystem could not answer for.
pub fn repository_unverified(path: &Path, reason: &str) -> String {
    format!("{} could not be checked: {reason}", path.display())
}

/// There is no git to run.
pub fn git_missing(program: &Path) -> String {
    format!(
        "git was not found (tried to run {}). Install git or check the PATH.",
        program.display()
    )
}

/// Why git gave no answer.
pub fn git_error(error: &GitError) -> String {
    match error {
        GitError::Missing { program } => git_missing(program),
        GitError::Spawn { program, source } => {
            format!("{} could not be run: {source}", program.display())
        }
        GitError::NotAWorkTree { path } => not_a_repository(path),
        GitError::Bare { path } => bare_repository(path),
        GitError::Failed { command, stderr } => format!("{command} failed: {stderr}"),
        GitError::Untrusted { .. } | GitError::RunsChanged { .. } => error.to_string(),
    }
}

/// Why a path was not opened.
pub fn open_error(error: &OpenError) -> String {
    match error {
        OpenError::PathNotFound { path } => path_not_found(path),
        OpenError::NotARepository { path } => not_a_repository(path),
        OpenError::BareRepository { path } => bare_repository(path),
        OpenError::Git(error) => git_error(error),
    }
}

/// Reading a file that is gone.
pub fn file_not_found(path: &Path) -> String {
    format!("{} no longer exists.", path.display())
}

/// Why a file is not shown.
pub fn read_error(error: &ReadError) -> String {
    match error {
        ReadError::NotFound { path } => file_not_found(path),
        ReadError::IsFolder { path } => format!("{} is a folder.", path.display()),
        ReadError::NotARegularFile { path } => {
            format!("{} is not a regular file.", path.display())
        }
        ReadError::OutsideWorkspace { path } => format!(
            "{} points outside the workspace and is not read.",
            path.display()
        ),
        ReadError::Unreadable { path, source } => {
            format!("{} could not be read: {source}", path.display())
        }
    }
}

/// A repos folder that cannot be read.
pub fn folder_unreadable(folder: &Path, reason: &str) -> String {
    format!("{} could not be read: {reason}", folder.display())
}

/// Why a repos folder has no listing.
pub fn repos_error(error: &ReposError) -> String {
    match error {
        ReposError::Folder { path, source } => folder_unreadable(path, &source.to_string()),
        ReposError::Git(error) => git_error(error),
    }
}

/// A repository of a repos folder that git could not answer for.
pub fn broken_repo(repo: &BrokenRepo) -> String {
    format!(
        "{} could not be read: {}",
        repo.name,
        git_error(&repo.error)
    )
}

/// The workspaces sidebar.
pub fn SIDEBAR() -> &'static str {
    "Workspaces"
}
/// The workspace header.
pub fn HEADER() -> &'static str {
    "Workspace"
}
/// The tree pane.
pub fn TREE() -> &'static str {
    "Files"
}
/// The file view.
pub fn FILE_VIEW() -> &'static str {
    "File"
}
/// The handle that resizes the tree pane.
pub fn RESIZE_TREE() -> &'static str {
    "Resize the file tree"
}
/// The terminal panel's button and title.
pub fn TERMINAL() -> &'static str {
    "Terminal"
}
/// The terminal panel.
pub fn TERMINAL_PANEL() -> &'static str {
    "Terminal panel"
}
/// The title of the panel with no workspace to start a terminal in.
pub fn NO_TERMINAL_PLACE() -> &'static str {
    "No workspace open"
}
/// Before the reason why a terminal did not start.
pub fn TERMINAL_FAILED() -> &'static str {
    "The terminal did not start:"
}
/// The line under the last screen of a shell that ended.
pub fn SHELL_ENDED() -> &'static str {
    "The shell ended"
}
/// The action that starts the shell of a place again.
pub fn RESTART() -> &'static str {
    "Restart"
}
/// The handle that resizes the terminal panel.
pub fn RESIZE_TERMINAL() -> &'static str {
    "Resize the terminal panel"
}

/// The section of what was opened before.
pub fn RECENT() -> &'static str {
    "Recent"
}
/// The button that asks for a folder to open.
pub fn OPEN_FOLDER() -> &'static str {
    "Open folder"
}
/// The title of the folder dialog.
pub fn DIALOG_TITLE() -> &'static str {
    "Choose a folder"
}
/// The path field.
pub fn PATH_FIELD() -> &'static str {
    "Path of a repository"
}
/// The button that opens the typed path.
pub fn OPEN() -> &'static str {
    "Open"
}
/// The filter over the lists.
pub fn FILTER_FIELD() -> &'static str {
    "Filter by name"
}
/// The button that adds a repos folder.
pub fn ADD_REPOS_FOLDER() -> &'static str {
    "Add a repos folder"
}
/// The notice for a folder that was added as a repos folder because it holds repositories (T46).
pub fn folder_added(folder: &std::path::Path) -> String {
    format!(
        "`{}` is not a repository but holds some: added as a repos folder.",
        folder.display()
    )
}
/// The button that takes a repos folder out.
pub fn REMOVE_REPOS_FOLDER() -> &'static str {
    "Remove folder"
}
/// The button that takes a missing repository out of the recent list.
pub fn REMOVE() -> &'static str {
    "Remove"
}
/// The button that closes a notice.
pub fn DISMISS() -> &'static str {
    "Dismiss"
}
/// The mark of a repository that uses Galivelop-workflow (Q-88).
pub fn WORKFLOW() -> &'static str {
    "workflow"
}
/// The name, for assistive technology, of the bar that marks the active workspace.
pub fn ACTIVE_WORKSPACE() -> &'static str {
    "Active workspace"
}
/// The name, for assistive technology, of the sidebar's entry that reads [`OPEN`].
pub fn OPEN_ENTRY() -> &'static str {
    "Open a workspace"
}
/// The item of a workspace's context menu.
pub fn CLOSE_WORKSPACE() -> &'static str {
    "Close workspace"
}
/// The sign on the close button of a workspace.
pub fn CLOSE_SIGN() -> &'static str {
    "\u{d7}"
}
/// The button of the workspace header that scans it again.
pub fn REFRESH() -> &'static str {
    "Refresh"
}
/// The header's note of a merge waiting to be committed or aborted.
pub fn MERGE_IN_PROGRESS() -> &'static str {
    "merge in progress"
}

/// The header's button that reads GitHub again (pull requests and CI).
pub fn REFRESH_GITHUB() -> &'static str {
    "Refresh GitHub"
}
/// The same button while a read runs: it ends it.
pub fn CANCEL_GITHUB() -> &'static str {
    "Cancel GitHub read"
}
/// What the refresh button shows, short because the header is tight; the long text is its name.
pub fn REFRESH_GITHUB_SHORT() -> &'static str {
    "GitHub"
}
/// What the cancel button shows.
pub fn CANCEL_GITHUB_SHORT() -> &'static str {
    "Stop"
}
/// The name of the list of the CI's checks.
pub fn CI_LIST() -> &'static str {
    "CI checks"
}
/// A check of the list that `ciIgnore` leaves out of the verdict.
pub fn CI_IGNORED() -> &'static str {
    "ignored"
}
/// The CI list's note when the commit has no check.
pub fn CI_NO_CHECKS() -> &'static str {
    "No checks"
}
/// The CI list's note when nothing was read yet.
pub fn CI_NOT_READ() -> &'static str {
    "Not read yet"
}
/// The CI list's note when it has no check to list: why, when it is not known.
pub fn ci_list_empty(shown: &crate::github::CiShown) -> String {
    use crate::github::CiShown;
    match shown {
        CiShown::NotRead => CI_NOT_READ().to_owned(),
        CiShown::Unknown(why) => format!("CI unknown: {why}"),
        _ => CI_NO_CHECKS().to_owned(),
    }
}
/// The CI list's note when the last read failed and what is listed is the one before.
pub fn ci_read_failed(why: &str) -> String {
    format!("The last read failed: {why}")
}
/// The button of a check's link.
pub fn CI_OPEN_LINK() -> &'static str {
    "Open"
}
/// What the header's CI mark says, as glyph and word, never colour alone (Q-309, Q-316).
pub fn ci_mark(shown: &crate::github::CiShown) -> String {
    use crate::github::CiShown;
    match shown {
        CiShown::NotRead => "\u{2026} CI".to_owned(),
        CiShown::Passing => "\u{2713} CI passing".to_owned(),
        CiShown::Failing => "\u{2717} CI failing".to_owned(),
        CiShown::Pending => "\u{25cb} CI pending".to_owned(),
        CiShown::NoCi => "\u{2013} no CI".to_owned(),
        CiShown::Unknown(_) => "? CI unknown".to_owned(),
    }
}
/// The spoken form of the CI mark, with the reason when it is not known.
pub fn ci_spoken(shown: &crate::github::CiShown) -> String {
    use crate::github::CiShown;
    match shown {
        CiShown::Unknown(why) => format!("{}: {why}", ci_mark(shown)),
        _ => ci_mark(shown),
    }
}
/// A check's state as a word.
pub fn check_state(state: gvade_core::github::pulls::CheckState) -> &'static str {
    use gvade_core::github::pulls::CheckState;
    match state {
        CheckState::Passed => "passing",
        CheckState::Failed => "failing",
        CheckState::Pending => "pending",
        CheckState::Skipped => "skipped",
    }
}

/// The GitHub dialog's name.
pub fn GITHUB_DIALOG() -> &'static str {
    "GitHub"
}
/// The header's short label when `gh` is not installed; the long text is its name.
pub fn GH_CHIP_MISSING() -> &'static str {
    "No gh"
}
pub fn GH_CHIP_MISSING_NAME() -> &'static str {
    "GitHub CLI not installed: show how to get it"
}
/// The header's short label when nobody is signed in.
pub fn GH_CHIP_SIGNED_OUT() -> &'static str {
    "Sign in"
}
pub fn GH_CHIP_SIGNED_OUT_NAME() -> &'static str {
    "Not signed in to GitHub: sign in"
}
/// The header's short label when the workspace has no repo on github.com.
pub fn GH_CHIP_NO_REPO() -> &'static str {
    "No GitHub"
}
pub fn GH_CHIP_NO_REPO_NAME() -> &'static str {
    "This workspace has no repo on github.com: why"
}
/// `gh` is missing: what it is and the next step.
pub fn GH_MISSING_TEXT() -> &'static str {
    "GitHub features use the GitHub CLI (`gh`), which is not installed. Install it, sign in once with it, and press Refresh."
}
pub fn GH_INSTALL() -> &'static str {
    "Open the install page"
}
/// Not signed in: what it is and the next step.
pub fn GH_SIGNED_OUT_TEXT() -> &'static str {
    "You are not signed in to github.com. Sign in to see pull requests and CI for this repo."
}
pub fn GH_SIGN_IN() -> &'static str {
    "Sign in"
}
/// No repo on github.com: what it is and the next step; the reason follows.
pub fn GH_NO_REPO_TEXT() -> &'static str {
    "This workspace has no repo on github.com, so there is nothing to read from GitHub. To use it, give the repo an `origin` remote on github.com."
}
/// The workspace is not trusted: the workflow's own CI verdict is not used.
pub fn GH_UNTRUSTED_NOTE() -> &'static str {
    "This workspace is not trusted: the CI shown comes from GitHub's checks, not from the repo's own script. Trust the workspace to use the script."
}
/// Signed in: who and where the token is kept.
pub fn gh_signed_in(login: &str) -> String {
    format!("Signed in to github.com as {login}.")
}
/// A read of GitHub failed: the reason follows.
pub fn GH_READ_FAILED() -> &'static str {
    "GitHub could not be read:"
}
/// The one-time code's label and the steps around it.
pub fn LOGIN_CODE() -> &'static str {
    "One-time code"
}
pub fn LOGIN_WAITING() -> &'static str {
    "Starting the sign-in\u{2026}"
}
pub fn LOGIN_STEPS() -> &'static str {
    "Copy the code, open GitHub, type it there and approve. This window waits up to 10 minutes."
}
pub fn LOGIN_COPY() -> &'static str {
    "Copy code"
}
pub fn LOGIN_OPEN_BROWSER() -> &'static str {
    "Open browser"
}
pub fn LOGIN_GIT_ON() -> &'static str {
    "\u{2611} Use this login for git push and fetch too"
}
pub fn LOGIN_GIT_OFF() -> &'static str {
    "\u{2610} Use this login for git push and fetch too"
}
pub fn LOGIN_GIT_NAME_ON() -> &'static str {
    "Use this login for git push and fetch too, ticked"
}
pub fn LOGIN_GIT_NAME_OFF() -> &'static str {
    "Use this login for git push and fetch too, not ticked"
}
pub fn LOGIN_SIGNED() -> &'static str {
    "Signed in."
}
pub fn LOGIN_PLAIN_FILE() -> &'static str {
    "Warning: gh kept the token in a plain file (hosts.yml), not in the system keyring."
}
pub fn LOGIN_NO_GIT() -> &'static str {
    "Signed in, but git was not set up with this login:"
}
pub fn login_failed(why: &str) -> String {
    format!("Sign-in failed: {why}")
}

pub fn FETCH() -> &'static str {
    "Fetch"
}
pub fn BRING_IN() -> &'static str {
    "Bring in"
}
pub fn PUSH() -> &'static str {
    "Push"
}
pub fn ABORT_MERGE() -> &'static str {
    "Abort merge"
}
/// The header's button that holds Fetch, Bring in and Push when the window is narrow, and the menu's own name.
pub fn GIT_MENU() -> &'static str {
    "Git"
}
pub fn GIT_MENU_DIALOG() -> &'static str {
    "Git menu"
}
/// Why the git buttons of an untrusted workspace take nothing.
pub fn TRUST_FIRST() -> &'static str {
    "trust this repo first"
}
/// The header's button that opens the trust dialog.
pub fn TRUST_REPO() -> &'static str {
    "Trust\u{2026}"
}
/// The trust dialog's yes when no session waits for it.
pub fn TRUST_ONLY() -> &'static str {
    "Trust"
}
/// The workflow band's button that runs the repo's check as a job.
pub fn RUN_CHECK() -> &'static str {
    "Run check"
}
/// Why the band's Run check takes nothing while a git job runs.
pub fn GIT_JOB_RUNNING() -> &'static str {
    "another git job is running"
}
/// The band's line for the last check that ran: its commit and its closing line.
pub fn last_check(commit: &str, line: &str) -> String {
    format!("Last check on {commit}: {line}")
}
pub fn UNDO_MERGE() -> &'static str {
    "Undo merge"
}
pub fn JOB_CANCELLED() -> &'static str {
    "cancelled"
}
pub fn JOB_STRIP() -> &'static str {
    "Git job"
}
pub fn JOB_OUTPUT() -> &'static str {
    "Git job output"
}
pub fn SHOW_OUTPUT() -> &'static str {
    "Show output"
}
pub fn HIDE_OUTPUT() -> &'static str {
    "Hide output"
}
pub fn CANCEL_JOB() -> &'static str {
    "Cancel job"
}
pub fn NO_OUTPUT() -> &'static str {
    "No output yet."
}
pub fn MERGE_DIALOG() -> &'static str {
    "Merge the upstream?"
}
/// The header's branch menu: the group titles, the items and the field.
pub fn BRANCH_MENU() -> &'static str {
    "Branches"
}
/// The menu's own name, apart from the header button that opens it.
pub fn BRANCH_MENU_DIALOG() -> &'static str {
    "Branch menu"
}
pub fn BRANCHES_LOCAL() -> &'static str {
    "Local"
}
pub fn BRANCHES_REMOTE() -> &'static str {
    "Remote only"
}
pub fn BRANCHES_SESSIONS() -> &'static str {
    "Sessions and worktrees"
}
pub fn BRANCH_NAME_FIELD() -> &'static str {
    "New branch name"
}
pub fn SWITCH() -> &'static str {
    "Switch"
}
pub fn CREATE_BRANCH() -> &'static str {
    "Create and switch"
}
pub fn DELETE_BRANCH() -> &'static str {
    "Delete merged"
}
pub fn BRING_IN_PROTECTED() -> &'static str {
    "Bring in the protected branch"
}
/// The menu's note on a session or worktree branch: the cleanup view owns it.
pub fn SESSION_BRANCH_NOTE() -> &'static str {
    "managed in the cleanup view"
}

pub fn switch_to(name: &str) -> String {
    format!("Switch to {name}")
}

pub fn delete_named(name: &str) -> String {
    format!("Delete {name}")
}

pub fn MERGE_YES() -> &'static str {
    "Merge"
}

/// Merging an ended session (T11 done-when 17): the button, the box and the notes.
pub fn MERGE_SESSION() -> &'static str {
    "Merge"
}
pub fn CANCEL_MERGE() -> &'static str {
    "Cancel merge"
}
pub fn MERGE_MESSAGE() -> &'static str {
    "Merge message"
}
/// The merge box's action when the metrics ledger is the only uncommitted path; the person presses Merge afterwards.
pub fn COMMIT_LEDGER() -> &'static str {
    "Commit the ledger"
}
pub fn MERGE_BOX() -> &'static str {
    "Merge the session"
}
/// Why a merge could not find the session it was asked for.
pub fn MERGE_NO_SESSION() -> &'static str {
    "the session is not in this workspace"
}

pub fn merge_row_named(name: &str) -> String {
    format!("Merge {name}")
}

pub fn merge_now_named(name: &str) -> String {
    format!("Confirm merge of {name}")
}

pub fn commit_ledger_named(name: &str) -> String {
    format!("Commit the metrics ledger before merging {name}")
}

pub fn merge_box_named(name: &str) -> String {
    format!("Merge session {name}")
}

/// What the confirmation of a diverged bring in says.
pub fn merge_diverged(ahead: usize, behind: usize) -> String {
    format!(
        "The branch and its upstream diverged: {ahead} ahead and {behind} behind. Bringing it in makes a merge commit."
    )
}

fn git_action(action: Option<&GitAction>) -> &'static str {
    match action {
        Some(GitAction::Fetch) => FETCH(),
        Some(GitAction::BringIn | GitAction::MergeDiverged) => BRING_IN(),
        Some(GitAction::Push) => PUSH(),
        Some(GitAction::AbortMerge) => ABORT_MERGE(),
        Some(GitAction::Switch(_) | GitAction::SwitchRemote { .. }) => SWITCH(),
        Some(GitAction::CreateBranch(_)) => CREATE_BRANCH(),
        Some(GitAction::DeleteBranch(_)) => DELETE_BRANCH(),
        Some(GitAction::BringInProtected) => BRING_IN_PROTECTED(),
        Some(GitAction::UndoMerge) => UNDO_MERGE(),
        Some(GitAction::Check) => RUN_CHECK(),
        Some(GitAction::MergeSession { .. }) => MERGE_SESSION(),
        Some(GitAction::CommitLedger { .. }) => COMMIT_LEDGER(),
        None => "Trust",
    }
}

pub fn git_running(action: &GitAction) -> String {
    format!("{} running\u{2026}", git_action(Some(action)))
}

pub fn git_result(result: &GitResult) -> String {
    let name = git_action(result.action.as_ref());
    match &result.failure {
        None => format!("{name} done"),
        Some(why) => format!("{name} failed: {why}"),
    }
}

/// Why a git job failed, from the last lines it printed, hints apart.
pub fn job_failed(lines: &[String]) -> String {
    let mut said: Vec<&str> = lines
        .iter()
        .map(|line| line.trim())
        .filter(|line| !line.is_empty() && !line.starts_with("hint:"))
        .collect();
    let first = said.len().saturating_sub(4);
    said.drain(..first);
    if said.is_empty() {
        "git said nothing".to_owned()
    } else {
        said.join(" \u{b7} ")
    }
}

/// The header's button that opens the workspace's changes.
pub fn change_count(count: usize) -> String {
    match count {
        1 => "1 change".to_owned(),
        _ => format!("{count} changes"),
    }
}

/// The workspace Changes view's button back to the file view, and the region's name (T11 done-when 13).
pub fn CLOSE_CHANGES() -> &'static str {
    "Back to the file"
}
pub fn WORKSPACE_CHANGES() -> &'static str {
    "Workspace changes"
}

/// The Pull requests view (T12 B3a): the header's button, the view's name, the switch, the rows and their words.
pub fn PULLS_BUTTON() -> &'static str {
    "Pull requests"
}
/// The same, cut short where the header has no room (untrusted, merge in progress).
pub fn PULLS_BUTTON_SHORT() -> &'static str {
    "PRs"
}
/// The header's button when the branch has an open pull request.
pub fn pulls_button_branch(number: u64) -> String {
    format!("PR #{number}")
}
pub fn PULLS_VIEW() -> &'static str {
    "Pull requests"
}
pub fn PULLS_BACK() -> &'static str {
    "Back to the file"
}
pub fn PULLS_OPEN() -> &'static str {
    "Open"
}
pub fn PULLS_CLOSED() -> &'static str {
    "Closed"
}
pub fn PULLS_OPEN_NAME() -> &'static str {
    "Show the open pull requests"
}
pub fn PULLS_CLOSED_NAME() -> &'static str {
    "Show the closed and merged pull requests"
}
pub fn PULLS_REFRESH() -> &'static str {
    "Refresh"
}
pub fn PULLS_REFRESH_NAME() -> &'static str {
    "Refresh the pull requests"
}
pub fn PULLS_SELECT() -> &'static str {
    "Select a pull request"
}
pub fn PULLS_DETAIL() -> &'static str {
    "Pull request detail"
}
pub fn PULLS_READING() -> &'static str {
    "Reading pull requests\u{2026}"
}
pub fn PULLS_NONE_OPEN() -> &'static str {
    "No open pull requests"
}
pub fn PULLS_NONE_CLOSED() -> &'static str {
    "No closed or merged pull requests"
}
/// The row of the current branch's pull request.
pub fn PULLS_CURRENT() -> &'static str {
    "\u{25c6} current branch"
}
pub fn PULLS_DRAFT() -> &'static str {
    "draft"
}
pub fn PULLS_BROWSER() -> &'static str {
    "Open in browser"
}
/// The list's note when the last read failed and what is listed is the one before (or nothing).
pub fn pulls_read_failed(why: &str) -> String {
    format!("The last read failed: {why}")
}
pub fn pull_number(number: u64) -> String {
    format!("#{number}")
}
pub fn pull_by(author: &str) -> String {
    format!("by {author}")
}
pub fn pull_branches(head: &str, base: &str) -> String {
    format!("{head} \u{2192} {base}")
}
pub fn pull_state(state: gvade_core::github::pulls::PullState) -> &'static str {
    use gvade_core::github::pulls::PullState;
    match state {
        PullState::Open => "open",
        PullState::Closed => "closed",
        PullState::Merged => "merged",
    }
}
/// The checks of a pull request as glyph and words, never colour alone.
pub fn pull_checks(checks: &gvade_core::github::pulls::CheckSummary) -> String {
    if checks.total() == 0 {
        "\u{2013} no checks".to_owned()
    } else if checks.failed > 0 {
        format!("\u{2717} {} of {} failing", checks.failed, checks.total())
    } else if checks.pending > 0 {
        format!("\u{25cb} {} of {} pending", checks.pending, checks.total())
    } else {
        format!("\u{2713} {} passing", checks.passed + checks.skipped)
    }
}
/// The review decision as glyph and words.
pub fn pull_review(review: gvade_core::github::pulls::ReviewDecision) -> &'static str {
    use gvade_core::github::pulls::ReviewDecision;
    match review {
        ReviewDecision::Approved => "\u{2713} approved",
        ReviewDecision::ChangesRequested => "\u{2717} changes requested",
        ReviewDecision::ReviewRequired => "\u{25cb} review required",
        ReviewDecision::None => "\u{2013} no review decision",
    }
}
/// The spoken name of a row, which shows its detail.
pub fn pull_row_name(number: u64) -> String {
    format!("Show pull request #{number}")
}
pub fn PULLS_DETAIL_BACK() -> &'static str {
    "Back to the list"
}
pub fn PULLS_DETAIL_READING() -> &'static str {
    "Reading the pull request\u{2026}"
}
pub fn PULLS_NO_DESCRIPTION() -> &'static str {
    "No description"
}
pub fn PULLS_DESCRIPTION() -> &'static str {
    "Description"
}
pub fn PULLS_NO_CHECKS() -> &'static str {
    "No checks"
}
pub fn pull_checks_title(count: usize) -> String {
    format!("Checks ({count})")
}
pub fn pull_commits_title(count: usize) -> String {
    format!("Commits ({count})")
}
pub fn pull_files_title(count: usize) -> String {
    format!("Changed files ({count})")
}
/// One check: glyph, name, state in words and how long it took.
pub fn pull_check_line(check: &gvade_core::github::pulls::Check) -> String {
    use gvade_core::github::pulls::CheckState;
    let glyph = match check.state {
        CheckState::Passed => "\u{2713}",
        CheckState::Failed => "\u{2717}",
        CheckState::Pending => "\u{25cb}",
        CheckState::Skipped => "\u{2013}",
    };
    let took = check
        .seconds
        .map(|seconds| format!(", {}", pull_duration(seconds)))
        .unwrap_or_default();
    format!("{glyph} {}: {}{took}", check.name, check_state(check.state))
}
pub fn pull_duration(seconds: u64) -> String {
    if seconds >= 3600 {
        format!("{}h {}m", seconds / 3600, seconds % 3600 / 60)
    } else if seconds >= 60 {
        format!("{}m {}s", seconds / 60, seconds % 60)
    } else {
        format!("{seconds}s")
    }
}
pub fn pull_commit_line(commit: &gvade_core::github::pulls::Commit) -> String {
    let short: String = commit.sha.chars().take(7).collect();
    format!("{short} {}", commit.headline)
}
pub fn pull_file_line(file: &gvade_core::github::pulls::ChangedFile) -> String {
    format!(
        "{} +{} \u{2212}{}",
        file.path, file.additions, file.deletions
    )
}
/// Whether the pull request conflicts with its base, as glyph and words.
pub fn pull_mergeable(mergeable: gvade_core::github::pulls::Mergeable) -> &'static str {
    use gvade_core::github::pulls::Mergeable;
    match mergeable {
        Mergeable::Clean => "\u{2713} no conflicts with the base",
        Mergeable::Conflicting => "\u{2717} conflicts with the base",
        Mergeable::Unknown => "\u{25cb} conflicts not known yet",
    }
}
/// The detail's note when its last read failed and what is shown is the one before (or nothing), with its time.
pub fn pull_detail_failed(why: &str, last_read: Option<&str>) -> String {
    match last_read {
        Some(at) => format!("The last read failed: {why}. Shown as read at {at}."),
        None => format!("The last read failed: {why}"),
    }
}
/// The spoken name of a row's Open in browser button.
pub fn pull_browser_name(number: u64) -> String {
    format!("Open pull request #{number} in the browser")
}

/// The commits to push and to bring in.
pub fn ahead_behind(ahead: usize, behind: usize) -> String {
    format!("\u{2191}{ahead} \u{2193}{behind}")
}

/// [`ahead_behind`] in words, for assistive technology.
pub fn ahead_behind_spoken(upstream: &str, ahead: usize, behind: usize) -> String {
    format!("{ahead} ahead and {behind} behind {upstream}")
}

/// A workspace still being scanned.
pub fn LOADING() -> &'static str {
    "loading"
}
/// A workspace `git` could not check.
pub fn UNVERIFIED() -> &'static str {
    "not verified"
}

/// The name of the button that closes the workspace `name`.
pub fn close_workspace(name: &str) -> String {
    format!("Close {name}")
}

/// The mark of a recent repository that is gone.
pub fn MISSING() -> &'static str {
    "missing"
}
/// A recent list with nothing in it.
pub fn NO_RECENT() -> &'static str {
    "Nothing opened yet."
}
/// A repos folder still being listed.
pub fn READING() -> &'static str {
    "Reading the folder\u{2026}"
}
/// A repos folder with nothing to list.
pub fn NO_REPOS() -> &'static str {
    "No other repositories here."
}
/// A filter that leaves a section empty.
pub fn NO_MATCH() -> &'static str {
    "No name matches the filter."
}
/// A repository with no commits.
pub fn NO_COMMITS() -> &'static str {
    "no commits"
}

/// The header of the section of a repos folder.
pub fn repos_in(folder: &Path) -> String {
    format!("Repos in {}", folder.display())
}

/// The branch, or the short sha of a detached `HEAD`.
pub fn head(head: &Head) -> String {
    match head {
        Head::Branch(name) => name.clone(),
        Head::Detached(sha) => format!("detached at {sha}"),
    }
}

/// How long ago, with its unit.
pub fn ago(time: RelativeTime) -> String {
    let (one, many) = match time.unit {
        TimeUnit::Second => ("s", "s"),
        TimeUnit::Minute => ("min", "min"),
        TimeUnit::Hour => ("h", "h"),
        TimeUnit::Day => ("day", "days"),
        TimeUnit::Week => ("week", "weeks"),
        TimeUnit::Month => ("month", "months"),
        TimeUnit::Year => ("year", "years"),
    };
    let unit = if time.count == 1 { one } else { many };
    format!("{} {unit} ago", time.count)
}

// The tree and the file view.
pub fn FOLDER_OPEN_MARK() -> &'static str {
    "▾"
}
pub fn FOLDER_CLOSED_MARK() -> &'static str {
    "▸"
}
pub fn NO_FILES() -> &'static str {
    "No files"
}

/// The glyph beside a changed row's letter, so that the mark never rests on colour alone (T11 done-when 15).
pub fn mark_glyph(mark: Mark) -> &'static str {
    match mark {
        Mark::Modified => "●",
        Mark::Added => "+",
        Mark::Deleted => "−",
        Mark::Renamed => "→",
        Mark::Untracked => "◌",
        Mark::Conflicted => "!",
    }
}

/// What a screen reader says of a mark.
pub fn mark_word(mark: Mark) -> &'static str {
    match mark {
        Mark::Modified => "modified",
        Mark::Added => "added",
        Mark::Deleted => "deleted",
        Mark::Renamed => "renamed",
        Mark::Untracked => "untracked",
        Mark::Conflicted => "conflicted",
    }
}

/// The name of a tree row for assistive technology: a folder says what it holds, a file how it changed.
pub fn tree_row_name(name: &str, mark: Option<Mark>, folder: bool) -> String {
    match (mark, folder) {
        (None, _) => name.to_owned(),
        (Some(mark), false) => format!("{name}, {}", mark_word(mark)),
        (Some(mark), true) => format!("{name}, holds changes ({})", mark_word(mark)),
    }
}
pub fn NOTHING_OPEN() -> &'static str {
    "Choose a file in the tree to see it here."
}
pub fn TRUNCATED() -> &'static str {
    "This file is too large: only its beginning is shown."
}
pub fn LOSSY() -> &'static str {
    "This file is not valid UTF-8: some characters are replaced."
}
pub fn FILE_TEXT() -> &'static str {
    "File contents"
}
pub fn CLOSE() -> &'static str {
    "Close"
}
pub fn REMOVE_FROM_RECENT() -> &'static str {
    "Remove from recent"
}

/// What a binary file of `size` bytes shows.
pub fn binary_file(size: u64) -> String {
    let unit = if size == 1 { "byte" } else { "bytes" };
    format!("Binary file of {size} {unit}: its contents are not shown.")
}

// The workflow band (T5).
/// The workflow band, for assistive technology.
pub fn WORKFLOW_BAND() -> &'static str {
    "Workflow state"
}
/// The button that opens the band to every field.
pub fn BAND_OPEN() -> &'static str {
    "Show details"
}
/// The button that folds the band to one line.
pub fn BAND_FOLD() -> &'static str {
    "Hide details"
}
/// The band of a repository whose log has nothing to show on the line.
pub fn BAND_EMPTY() -> &'static str {
    "Workflow"
}
/// The part of the band that holds every field, with its own scroll.
pub fn BAND_DETAILS() -> &'static str {
    "Workflow details"
}
pub fn TASK() -> &'static str {
    "Task"
}
pub fn NEXT_STEP() -> &'static str {
    "Next step"
}
pub fn CHECK() -> &'static str {
    "Check"
}
pub fn LAST_STABLE_POINT() -> &'static str {
    "Last stable point"
}
pub fn BRANCHES() -> &'static str {
    "Branches"
}
pub fn OPEN_QUESTIONS() -> &'static str {
    "Open questions"
}
pub fn NOTICES() -> &'static str {
    "Notices"
}
pub fn PENDING() -> &'static str {
    "Pending"
}

/// "1 open question", "3 open questions".
pub fn open_questions(count: usize) -> String {
    let noun = if count == 1 { "question" } else { "questions" };
    format!("{count} open {noun}")
}

/// "4 pending".
pub fn pending(count: usize) -> String {
    format!("{count} pending")
}

/// The button that answers a question with `ok`.
pub fn ANSWER_OK() -> &'static str {
    "ok"
}
/// The button that answers a question with what its field holds.
pub fn ANSWER() -> &'static str {
    "Answer"
}
/// What the empty field of a question reads.
pub fn ANSWER_FIELD() -> &'static str {
    "Your answer"
}

/// The name, for assistive technology, of the `ok` button of the question `id`.
pub fn answer_ok(id: &str) -> String {
    format!("{} {id}", ANSWER_OK())
}

/// The name, for assistive technology, of the answer field of the question `id`.
pub fn answer_field(id: &str) -> String {
    format!("{} to {id}", ANSWER_FIELD())
}

/// The name, for assistive technology, of the `Answer` button of the question `id`.
pub fn answer_button(id: &str) -> String {
    format!("{} {id}", ANSWER())
}

/// The notice of a refused answer to the question `number` of the workspace `name`.
pub fn not_answered(name: &str, number: u64, error: &AnswerError) -> String {
    format!(
        "Q-{number} of {name} was not answered: {}.",
        answer_error(error)
    )
}

/// Why an answer was refused, as plain text on one line.
pub fn answer_error(error: &AnswerError) -> String {
    let file = |path: &str, problem: Problem| {
        let notice = Notice {
            source: Source::Questions,
            path: path.to_owned(),
            problem,
        };
        workflow_notice(&notice, &one_line(path))
    };
    match error {
        AnswerError::BadDate { date } => format!("{date:?} is not a date written YYYY-MM-DD"),
        AnswerError::EmptyAnswer => "the answer is empty".to_string(),
        AnswerError::Config(notice) => workflow_notice(notice, &one_line(&notice.path)),
        AnswerError::OutsideRoot { path } => file(path, Problem::OutsideRoot),
        AnswerError::Missing { path } => file(path, Problem::Missing),
        AnswerError::Unreadable { path, why } => file(path, Problem::Unreadable(why.clone())),
        AnswerError::NotUtf8 { path } => file(path, Problem::NotUtf8),
        AnswerError::TooLarge { path } => file(path, Problem::TooLarge),
        AnswerError::RepeatedId { id } => format!("{id} appears twice in the questions file"),
        AnswerError::BadStatus { id, status } => format!(
            "{id} has the status \"{}\", which is not open, answered or accepted-risk",
            one_line(status)
        ),
        AnswerError::UnknownQuestion { id } => format!("{id} does not exist"),
        AnswerError::NotOpen { id, status } => format!("{id} is already {status}"),
        AnswerError::Locked { seconds } => {
            format!("another writer held the questions lock for {seconds} s")
        }
        AnswerError::Write { path, why } => {
            format!("{} could not be written: {why}", one_line(path))
        }
    }
}

/// A text that is shown on one line: every control character, the line breaks and tabs among them, is a space.
pub(crate) fn one_line(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

/// A workflow source that gave nothing, as plain text: "Log docs/handoff.md: does not exist". `path` is the configured
/// path already made one line by the caller.
pub fn workflow_notice(notice: &Notice, path: &str) -> String {
    let source = match notice.source {
        Source::Config => "Workflow settings",
        Source::Log => "Log",
        Source::Questions => "Questions",
        Source::Pending => "Pending",
    };
    // The reasons come from the system or from serde, which quotes with backticks.
    let problem = match &notice.problem {
        Problem::Missing => "does not exist".to_string(),
        Problem::Unreadable(why) => format!("could not be read: {}", why.replace('`', "")),
        Problem::NotUtf8 => "is not UTF-8 text".to_string(),
        Problem::TooLarge => format!("is over the {SOURCE_LIMIT} byte limit"),
        Problem::OutsideRoot => "is outside the workspace and is not read".to_string(),
        Problem::Unparseable(why) => format!("cannot be used: {}", why.replace('`', "")),
        Problem::NoStateSection => {
            "has no state section (Current state, Estado actual or Status)".to_string()
        }
        Problem::NoStateTable => "has a state section but no table in it".to_string(),
    };
    format!("{source} {path}: {problem}")
}

/// The window's title: the app's name, and how many sessions wait for the person when some do.
pub fn window_title(app: &str, needing_input: usize) -> String {
    if needing_input == 0 {
        app.to_owned()
    } else {
        format!("({needing_input}) {app}")
    }
}

/// The accessible name of a session's state in the sidebar; the icon is never the only sign.
pub const fn session_state(shown: crate::sessions::Shown) -> &'static str {
    use crate::sessions::Shown;
    match shown {
        Shown::Working => "working",
        Shown::NeedsInput => "needs input",
        Shown::Idle => "idle",
        Shown::Ended => "ended",
        Shown::Failed => "failed",
    }
}

/// How many sessions of a workspace run.
pub fn running_sessions(count: usize) -> String {
    format!("{count} running")
}

/// The sidebar entry that opens the new-session dialog of a workspace.
pub fn new_session_in(workspace: &str) -> String {
    format!("New session in {workspace}")
}

pub fn CLEANUP_SIGN() -> &'static str {
    "Clean up sessions"
}
pub fn CLEANUP_DIALOG() -> &'static str {
    "Clean up sessions"
}
pub fn CLEANUP_LOADING() -> &'static str {
    "Reading the sessions\u{2026}"
}
pub fn CLEANUP_NONE() -> &'static str {
    "No ended sessions."
}
pub fn CLEANUP_UNRECORDED() -> &'static str {
    "Worktrees no session recorded"
}
pub fn CLEANUP_CLOSE() -> &'static str {
    "Close"
}
pub fn CLEANUP_REMOVE() -> &'static str {
    "Remove"
}
pub fn CLEANUP_CHANGES() -> &'static str {
    "View changes"
}
pub fn CLEANUP_FORCE() -> &'static str {
    "Remove anyway"
}
pub fn CLEANUP_FORGET() -> &'static str {
    "Forget"
}
pub fn CLEANUP_UNLOCK() -> &'static str {
    "Unlock"
}
pub fn CLEANUP_STALE() -> &'static str {
    "Locks left by a gvade that is no longer running"
}

/// The Forget button of one session whose worktree is gone, for assistive technology.
pub fn cleanup_forget_named(name: &str) -> String {
    format!("Forget {name}")
}

/// A Forget that did not happen: the worktree is there again, or cannot be told.
pub fn cleanup_not_forgotten(name: &str) -> String {
    format!("{name} was not forgotten: its worktree is there, or it cannot be told.")
}

/// A Forget refused because git's entry is locked; a stale `gvade` lock is unlocked first, from the list below.
pub fn cleanup_forget_locked(name: &str, reason: Option<&str>, stale: bool) -> String {
    let reason = reason.unwrap_or("no reason given");
    if stale {
        format!(
            "{name} was not forgotten: its worktree is locked ({reason}); unlock that stale lock first."
        )
    } else {
        format!("{name} was not forgotten: its worktree is locked ({reason}).")
    }
}

/// One stale lock: the worktree and the pid that is no longer running.
pub fn cleanup_stale(worktree: &std::path::Path, pid: u32) -> String {
    format!(
        "{} \u{2014} locked by gvade pid {pid}, which is not running",
        worktree.display()
    )
}

/// The Unlock button of one stale lock, for assistive technology.
pub fn cleanup_unlock_named(worktree: &std::path::Path) -> String {
    format!("Unlock {}", worktree.display())
}

/// An unlock that did not happen: the `gvade` the lock names is running again.
pub fn cleanup_holder_running(pid: u32) -> String {
    format!("Not unlocked: gvade pid {pid} is running again.")
}

/// An unlock that did not happen: the lock is not the one listed any more.
pub fn cleanup_unlock_refused(reason: Option<&str>) -> String {
    format!(
        "Not unlocked: the worktree is locked by another now ({}).",
        reason.unwrap_or("no reason given")
    )
}

/// The View changes button of one session, for assistive technology.
pub fn cleanup_changes_named(name: &str) -> String {
    format!("View changes of {name}")
}

/// The Remove button of one session, for assistive technology.
pub fn cleanup_remove_named(name: &str) -> String {
    format!("Remove {name}")
}

/// Why a session cannot be removed or forgotten while an action on its changes or a commit runs.
pub fn cleanup_busy(name: &str) -> String {
    format!("{name} cannot be removed until the work on its changes ends.")
}

/// One line under a session of the cleanup view whose terminal is running.
pub fn cleanup_terminal_ends(name: &str) -> String {
    format!("The terminal of {name} is running: it ends first.")
}

/// The disabled Remove button of a busy session, for assistive technology.
pub fn cleanup_remove_busy_named(name: &str) -> String {
    format!("Remove {name}: off until the work on its changes ends")
}

/// The disabled Remove anyway button of a busy session, for assistive technology.
pub fn cleanup_force_busy_named(name: &str) -> String {
    format!("Remove {name} anyway: off until the work on its changes ends")
}

/// The disabled Forget button of a busy session, for assistive technology.
pub fn cleanup_forget_busy_named(name: &str) -> String {
    format!("Forget {name}: off until the work on its changes ends")
}

fn refusals(reasons: &[gvade_core::session::cleanup::Refusal]) -> String {
    use gvade_core::session::cleanup::Refusal;
    let told: Vec<String> = reasons
        .iter()
        .map(|reason| match reason {
            Refusal::NotMerged => "commits that are not in its base".to_owned(),
            Refusal::BaseMissing => {
                "its base is gone, so its commits may be nowhere else".to_owned()
            }
            Refusal::Uncommitted { files } => format!("{files} uncommitted file(s)"),
            Refusal::Unreadable => "the worktree cannot be read".to_owned(),
            Refusal::Unpushed { commits } => format!("{commits} commit(s) not pushed"),
            Refusal::HeadOnNoBranch => "commits in the worktree that no branch has".to_owned(),
            Refusal::BranchNotInHead => {
                "a branch that is not in its upstream or the current commit".to_owned()
            }
            Refusal::Locked { reason } => format!(
                "the worktree is locked: {}",
                reason.as_deref().unwrap_or("no reason given")
            ),
            Refusal::OutsideWorktrees => "it is not under .claude/worktrees".to_owned(),
            Refusal::NotAGoneWorktree => "it is not a worktree whose gitdir is gone".to_owned(),
            Refusal::Recorded => "a session records it".to_owned(),
        })
        .collect();
    told.join("; ")
}

/// A removal that did not happen and cannot be forced.
pub fn cleanup_refused(name: &str, reasons: &[gvade_core::session::cleanup::Refusal]) -> String {
    format!("{name} was not removed: {}.", refusals(reasons))
}

/// The second confirmation: what would be lost, and where core keeps it (`refs/gvade/removed/`).
pub fn cleanup_confirm(name: &str, reasons: &[gvade_core::session::cleanup::Refusal]) -> String {
    format!(
        "Removing {name} would lose: {}. Before removing, git keeps them as refs/gvade/removed/{name} (the \
         branch), {name}-wip (uncommitted changes) and {name}-head (a detached HEAD); if that name is taken, \
         {name}-2, {name}-3 and so on.",
        refusals(reasons)
    )
}

/// The sidebar entry that opens the cleanup view of a workspace.
pub fn cleanup_in(workspace: &str) -> String {
    format!("Clean up sessions in {workspace}")
}

/// One ended session in the cleanup view: its branch, base and the three states.
pub fn cleanup_row(name: &str, branch: &str, base: &str, state: &str) -> String {
    format!("{name}: {branch} (base {base}) \u{2014} {state}")
}

/// [`cleanup_state`] of a branch that counts as merged through pull request `number` (T12 B5).
pub fn cleanup_state_pulled(
    status: &gvade_core::session::cleanup::CleanupStatus,
    number: u64,
) -> String {
    let plain = cleanup_state(status);
    match plain.strip_prefix("merged") {
        Some(rest) => format!("merged by PR #{number}{rest}"),
        None => plain,
    }
}

/// What the cleanup view says when the worktree went but `git branch -d` refused, so the branch stays.
pub fn cleanup_branch_kept(name: &str, reason: &str) -> String {
    format!(
        "{name}: the worktree was removed but the branch was kept, git refused to delete it: {reason}"
    )
}

/// The three states of an ended session, in words.
pub fn cleanup_state(status: &gvade_core::session::cleanup::CleanupStatus) -> String {
    use gvade_core::session::cleanup::{Merged, Uncommitted, Unpushed};
    let merged = match status.merged {
        Merged::Yes => "merged".to_owned(),
        Merged::No => "not merged".to_owned(),
        Merged::BranchMissing => "branch gone".to_owned(),
        Merged::BaseMissing => "base gone".to_owned(),
    };
    let uncommitted = match status.uncommitted {
        Uncommitted::Clean => "clean".to_owned(),
        Uncommitted::Dirty(n) => format!("{n} uncommitted"),
        Uncommitted::WorktreeMissing => "worktree gone".to_owned(),
        Uncommitted::Unreadable => "worktree unreadable".to_owned(),
    };
    let unpushed = match status.unpushed {
        Unpushed::Synced => "pushed".to_owned(),
        Unpushed::Commits(n) => format!("{n} not on upstream"),
        Unpushed::NoUpstream => "no upstream".to_owned(),
        Unpushed::BranchMissing => "branch gone".to_owned(),
    };
    format!("{merged}, {uncommitted}, {unpushed}")
}

/// One worktree no session recorded, marked foreign or orphan.
pub fn cleanup_unrecorded(item: &gvade_core::session::cleanup::Unrecorded) -> String {
    use gvade_core::session::cleanup::UnrecordedKind;
    let mark = match item.kind {
        UnrecordedKind::Foreign => "foreign",
        UnrecordedKind::Orphan => "orphan",
    };
    let branch = item.branch.as_deref().unwrap_or("no branch");
    let lock = if item.locked.is_some() {
        ", locked"
    } else {
        ""
    };
    format!("[{mark}] {} ({branch}){lock}", item.name)
}

pub fn NEW_SESSION_DIALOG() -> &'static str {
    "New session"
}
pub fn NEW_SESSION_SIGN() -> &'static str {
    "+ New session"
}
pub fn SESSION_NAME_FIELD() -> &'static str {
    "Session name"
}
pub fn SESSION_PROMPT_FIELD() -> &'static str {
    "First prompt (optional)"
}
pub fn CREATE_SESSION() -> &'static str {
    "Create"
}
pub fn CANCEL() -> &'static str {
    "Cancel"
}
pub fn STARTING_SESSION() -> &'static str {
    "Starting the session\u{2026}"
}
pub fn NO_AGENT() -> &'static str {
    "No agent is installed: none of the supported programs is on the PATH."
}

/// The base line of the dialog.
pub fn session_base(base: &str) -> String {
    format!("Base: {base}")
}

/// The agent chosen in the dialog.
pub fn session_agent(name: &str) -> String {
    format!("Agent: {name}")
}

/// The running cost of a session in the header, or that the agent did not say.
pub fn session_cost(cost: Option<(f64, &str)>) -> String {
    match cost {
        Some((amount, currency)) => format!("{amount:.2} {currency}"),
        None => COST_UNKNOWN().to_owned(),
    }
}

/// The pane's warning for an agent that reported a mode in which it approves edits or commands by itself.
pub fn auto_approve_mode(agent: &str, mode: &str) -> String {
    format!("{agent} is in `{mode}` mode, which approves edits or commands without asking")
}

pub fn SESSION_NOT_RUNNING() -> &'static str {
    "Not running; the transcript is not kept"
}
pub fn COST_UNKNOWN() -> &'static str {
    "unknown"
}
pub fn SESSION_PANE() -> &'static str {
    "Session"
}
pub fn THOUGHT() -> &'static str {
    "thinking"
}
pub fn PLAN() -> &'static str {
    "Plan"
}
/// The line that stands for the oldest entries of a long transcript, dropped to keep it bounded.
pub fn history_trimmed(count: usize) -> String {
    format!("{count} older entries dropped")
}

pub fn FOLLOW_END() -> &'static str {
    "Jump to the end"
}
/// The pane's input box, its Send button and its Stop button.
pub fn SESSION_INPUT() -> &'static str {
    "Message to the agent"
}
pub fn SEND() -> &'static str {
    "Send"
}
pub fn STOP() -> &'static str {
    "Stop"
}
/// The permission box: its name for assistive technology and the line saying what the agent asks.
pub fn PERMISSION_BOX() -> &'static str {
    "Permission request"
}

/// What the permission box says: the request and how many wait behind it.
pub fn permission_ask(title: &str, queued: usize) -> String {
    match queued {
        0 => format!("The agent asks: {title}"),
        more => format!("The agent asks: {title} ({more} more waiting)"),
    }
}

/// The transcript line of a request a rule or a guard allowed without the person (T8 done-when 11).
pub fn allowed_by(by: &crate::sessions::Resolver, title: &str) -> String {
    match by {
        crate::sessions::Resolver::Rule(rule) => format!("Allowed by `{rule}`: {title}"),
        crate::sessions::Resolver::Guard { name, .. } => {
            format!("Allowed by guard `{name}`: {title}")
        }
    }
}

/// The transcript line of a request a rule or a guard denied without the person (T8 done-when 11).
pub fn denied_by(by: &crate::sessions::Resolver, title: &str) -> String {
    match by {
        crate::sessions::Resolver::Rule(rule) => format!("Denied by `{rule}`: {title}"),
        crate::sessions::Resolver::Guard { name, message } => denied_by_guard(name, message, title),
    }
}

/// The transcript line of a request a guard denied (T8 done-when 4): its name, what it said and the request.
pub fn denied_by_guard(name: &str, message: &str, title: &str) -> String {
    format!("Denied by guard `{name}`: {message} ({title})")
}

/// Why the permission box asks the person, under the request.
pub fn ask_reason(reason: &crate::sessions::AskReason) -> String {
    use crate::sessions::AskReason;
    match reason {
        AskReason::NoRule => "No rule covers this request.".to_owned(),
        AskReason::AskRule(rule) => format!("The rule `{rule}` asks you."),
        AskReason::NoAllowOnce(rule) => {
            format!("The rule `{rule}` allows it, but the agent offers no allow-once option.")
        }
        AskReason::Unmapped => "No rule reads this kind of request.".to_owned(),
        AskReason::NotChecked => "Rules and guards not checked.".to_owned(),
        AskReason::GuardAsk { guard, message } => guard_asks(guard, message),
    }
}

/// Why the permission box asks the person when a guard asks (T8 done-when 4): its name and what it said.
pub fn guard_asks(name: &str, message: &str) -> String {
    format!("The guard `{name}` asks you: {message}")
}

/// The permission box's "Always" button (T8 done-when 12).
pub fn PERMISSION_ALWAYS() -> &'static str {
    "Always"
}

/// What the "Always" button does, for screen readers: the rule it adds.
pub fn permission_always(rule: &str) -> String {
    format!("Always: allow once and add `{rule}` to your own rules")
}

/// The notice when "Always" could not write its rule; the agent was still allowed once.
pub fn always_not_saved(rule: &str, error: &str) -> String {
    format!("`{rule}` was not saved to your rules ({error}); the request was allowed once")
}

/// A notice about the approval rules, such as a settings file that could not be read.
pub fn rules_notice(notice: &gvade_core::approval::Notice) -> String {
    format!("Approval rules: {notice}")
}

/// A notice about the guards (T8 done-when 4): a settings file not used, a bad hook entry, or a hook that gave no
/// answer; none of them blocks the request.
pub fn guard_notice(notice: &gvade_core::approval::GuardNotice) -> String {
    use gvade_core::approval::GuardNotice;
    match notice {
        GuardNotice::FileSkipped { path, reason } => {
            format!("Guards: {} skipped ({reason})", path.display())
        }
        GuardNotice::NotChecked { path } => format!(
            "Guards: {} changed since it was trusted; its guards do not run",
            path.display()
        ),
        GuardNotice::BadHook { matcher, reason } => {
            format!("Guards: a hook for `{matcher}` skipped ({reason})")
        }
        GuardNotice::TimedOut { guard, seconds } => {
            format!("Guard `{guard}` gave no answer within {seconds} s and was stopped")
        }
        GuardNotice::Failed {
            guard,
            code: Some(code),
            stderr,
        } => format!(
            "Guard `{guard}` failed with exit code {code}: {}",
            stderr.trim()
        ),
        GuardNotice::Failed {
            guard,
            code: None,
            stderr,
        } => format!("Guard `{guard}` ended by a signal: {}", stderr.trim()),
        GuardNotice::NotStarted { guard, error } => {
            format!("Guard `{guard}` could not start: {error}")
        }
    }
}

/// One option of the permission box, with the key that picks it.
/// Only options 1..9 have a key: the others show their name alone.
pub fn permission_option(number: usize, name: &str) -> String {
    if number <= 9 {
        format!("{number} {name}")
    } else {
        name.to_owned()
    }
}
pub fn TURN_RUNNING() -> &'static str {
    "Working; Send waits for the turn to end"
}

/// The neutral tag of a tool call's kind.
pub const fn tool_kind(kind: gvade_core::agent::acp::ToolKind) -> &'static str {
    use gvade_core::agent::acp::ToolKind;
    match kind {
        ToolKind::Read => "read",
        ToolKind::Edit => "edit",
        ToolKind::Delete => "delete",
        ToolKind::Move => "move",
        ToolKind::Search => "search",
        ToolKind::Execute => "run",
        ToolKind::Think => "think",
        ToolKind::Fetch => "fetch",
        ToolKind::SwitchMode => "mode",
        _ => "tool",
    }
}

/// The icon and the word of a tool call's state.
pub const fn tool_status(
    status: gvade_core::agent::acp::ToolCallStatus,
) -> (&'static str, &'static str) {
    use gvade_core::agent::acp::ToolCallStatus;
    match status {
        ToolCallStatus::Pending => ("\u{25cb}", "pending"),
        ToolCallStatus::InProgress => ("\u{25cf}", "running"),
        ToolCallStatus::Completed => ("\u{2713}", "done"),
        ToolCallStatus::Failed => ("\u{2717}", "failed"),
        _ => ("\u{25cb}", "pending"),
    }
}

/// The box of a plan item: done, or not yet.
pub const fn plan_box(status: &gvade_core::agent::acp::PlanEntryStatus) -> &'static str {
    use gvade_core::agent::acp::PlanEntryStatus;
    match status {
        PlanEntryStatus::Completed => "\u{2611}",
        _ => "\u{2610}",
    }
}

/// The header line of a session: agent, branch, base and running cost.
pub fn session_facts(agent: &str, branch: &str, base: &str, cost: &str) -> String {
    let facts = format!("{agent} \u{b7} {branch} \u{b7} base {base}");
    if cost.is_empty() {
        facts
    } else {
        format!("{facts} \u{b7} cost {cost}")
    }
}

/// The close confirmation: what is running and the two answers (T7 done-when 8 and 17).
pub fn close_confirm(name: &str, running: usize) -> String {
    let what = if running == 1 {
        "a session has a turn running or waits for an answer".to_owned()
    } else {
        format!("{running} sessions have a turn running or wait for an answer")
    };
    format!("Close {name}? {what}; closing ends it. Worktrees and branches stay.")
}
pub fn CLOSE_CONFIRM_DIALOG() -> &'static str {
    "Close workspace?"
}
pub fn CLOSE_YES() -> &'static str {
    "Yes, close"
}
pub fn CLOSE_NO() -> &'static str {
    "No, keep it"
}

/// The exit confirmation: the same ask as closing a workspace, over every open one.
pub fn exit_confirm(running: usize) -> String {
    let what = if running == 1 {
        "a session has a turn running or waits for an answer".to_owned()
    } else {
        format!("{running} sessions have a turn running or wait for an answer")
    };
    let it = if running == 1 { "it" } else { "them" };
    format!(
        "Exit {}? {what}; exiting ends {it}. Worktrees and branches stay.",
        gvade_core::app_name()
    )
}
pub fn EXIT_CONFIRM_DIALOG() -> &'static str {
    "Exit?"
}
pub fn EXIT_YES() -> &'static str {
    "Yes, exit"
}
pub fn EXIT_NO() -> &'static str {
    "No, stay"
}

// The trust dialog (T8 done-when 10).
pub fn TRUST_DIALOG() -> &'static str {
    "Trust this workspace?"
}
pub fn TRUST_NOT_TRUSTED() -> &'static str {
    "The agents read these files of the workspace and may run what they name. No session starts here until you trust them."
}
/// What the dialog says of git (Q-284): what runs with git operations and the check, and what the list cannot cover.
pub fn TRUST_GIT() -> &'static str {
    "Git operations and the check also run the repo's hooks and the check's commands (build scripts, tests); those commands cannot be hashed, so trusting the workspace trusts them too. No git operation other than status, branches and diffs runs here until you trust it."
}
pub fn TRUST_GATE_OFF() -> &'static str {
    "there is no trust gate, so no git operation runs here"
}
pub fn TRUST_CHANGED() -> &'static str {
    "These files changed since you trusted this workspace. No session starts here until you trust them again."
}
pub fn TRUST_NO_FILES() -> &'static str {
    "No agent file was found in the workspace."
}
pub fn TRUST_GONE() -> &'static str {
    "Gone since you trusted it"
}
pub fn TRUST_WORKTREE() -> &'static str {
    "In the session's worktree (checked out from HEAD, where the agent runs)"
}
pub fn TRUST_ACCEPT() -> &'static str {
    "Trust and start"
}
pub fn TRUST_CANCELLED() -> &'static str {
    "Not started: the workspace was not trusted."
}
pub fn TRUST_BUSY() -> &'static str {
    "Not started: another trust question is open."
}
pub fn TRUST_NO_CONFIG() -> &'static str {
    "Not started: there is no config folder to keep the trusted workspaces in."
}
pub fn TRUST_NO_HOME() -> &'static str {
    "Not started: the home folder, whose agent settings the trust check reads, is unknown."
}

/// The workspace the trust dialog is about.
pub fn trust_workspace(workspace: &std::path::Path) -> String {
    format!("Workspace: {}", workspace.display())
}

/// A file of the trust dialog, with its mark when it differs from the trusted list.
pub fn trust_line(path: &str, change: Option<gvade_core::trust::Change>) -> String {
    use gvade_core::trust::Change;
    match change {
        Some(Change::New) => format!("{path} (new)"),
        Some(Change::Changed) => format!("{path} (changed)"),
        Some(Change::Gone) => format!("{path} (gone)"),
        None => path.to_owned(),
    }
}

/// A trust check or record that failed: no session starts.
pub fn trust_error(error: &gvade_core::trust::TrustError) -> String {
    format!("Not started: the trust check failed: {error}")
}

/// A start the gate refused whose worktree git would not take back.
pub fn trust_worktree_kept(reason: &str, kept: &str) -> String {
    format!("{reason} Its worktree was not removed: {kept}")
}

/// The trust file could not be used, so it counted as empty: everything is asked again.
pub fn trust_file_unusable(error: &gvade_core::trust::TrustError) -> String {
    format!("The list of trusted workspaces counted as empty: {error}")
}

/// The session pane's tabs (T9 done-when 10): their names and how assistive technology hears the one shown.
pub fn TRANSCRIPT_TAB() -> &'static str {
    "Transcript"
}
pub fn CHANGES_TAB() -> &'static str {
    "Changes"
}
pub fn HISTORY_TAB() -> &'static str {
    "History"
}
pub fn HISTORY_BACK() -> &'static str {
    "Back to the history"
}
pub fn HISTORY_LOADING() -> &'static str {
    "Reading the stored sessions…"
}
pub fn HISTORY_EMPTY() -> &'static str {
    "No stored sessions yet"
}
pub fn HISTORY_NO_SPEND() -> &'static str {
    "—"
}
pub fn history_tokens(n: u64) -> String {
    format!("{n} tokens")
}
pub fn history_lines_skipped(count: usize) -> String {
    format!("{count} lines could not be read")
}
pub fn history_unreadable(reason: &str) -> String {
    format!("The stored sessions could not be read: {reason}")
}
pub fn history_open(id: &str) -> String {
    format!("Open stored session {id}")
}
/// The mark before the name of the tab shown, so it is not told by colour alone.
pub fn TAB_SHOWN() -> &'static str {
    "▸"
}
pub fn tab_name(name: &str, shown: bool) -> String {
    if shown {
        format!("{name} tab, shown")
    } else {
        format!("{name} tab")
    }
}

/// The Changes tab: its regions, its sections and what it says while it reads or when it cannot.
pub fn CHANGED_FILES() -> &'static str {
    "Changed files"
}
pub fn DIFF() -> &'static str {
    "Diff"
}
pub fn UNCOMMITTED_CHANGES() -> &'static str {
    "Uncommitted changes"
}
pub fn SESSION_COMMITS() -> &'static str {
    "Session commits"
}
pub fn NO_UNCOMMITTED() -> &'static str {
    "Nothing uncommitted"
}
pub fn NO_SESSION_COMMITS() -> &'static str {
    "No commits in this session yet"
}
pub fn CHANGES_LOADING() -> &'static str {
    "Reading the changes…"
}
pub fn NO_FILE_SELECTED() -> &'static str {
    "Pick a file to see its diff"
}
pub fn NO_TEXT_CHANGE() -> &'static str {
    "No change in the content"
}
pub fn SHOW_ANYWAY() -> &'static str {
    "Show anyway"
}
pub fn CONFLICTED() -> &'static str {
    "Conflicted: resolve the conflict to see its hunks"
}
pub fn NO_LONGER_CHANGED() -> &'static str {
    "This file is no longer changed; refresh the tab"
}
/// The glyph and the word of an accepted hunk (in the index), never told by colour alone.
pub fn HUNK_ACCEPTED() -> &'static str {
    "✓ accepted"
}
pub fn NO_NEWLINE() -> &'static str {
    "\\ No newline at end of file"
}

pub fn ACCEPT() -> &'static str {
    "Accept"
}
pub fn TAKE_BACK() -> &'static str {
    "Take back"
}
pub fn REJECT() -> &'static str {
    "Reject"
}
pub fn UNDO_REJECT() -> &'static str {
    "Undo reject"
}
pub fn CHANGES_REMOVING() -> &'static str {
    "Accept, reject, undo and commit wait: the session's worktree is being removed"
}
pub fn CHANGES_BLOCKED() -> &'static str {
    "Accept, reject, undo and commit wait: a turn is running (the agent works or needs your answer)"
}
pub fn CHANGES_BLOCKED_BY_JOB() -> &'static str {
    "Accept, reject, undo and commit wait: a git job is running in this workspace"
}
/// Why a git job is refused while an action on the workspace's changes runs in the same checkout.
pub fn GIT_WAITS_CHANGES() -> &'static str {
    "An accept, reject, undo or commit is running in this workspace; try again when it ends"
}

/// The commit box of the Changes tab (T9 done-when 13).
pub fn COMMIT_BOX() -> &'static str {
    "Commit box"
}
pub fn COMMIT_MESSAGE() -> &'static str {
    "Commit message"
}
pub fn COMMIT() -> &'static str {
    "Commit"
}
/// The Commit button for assistive technology.
pub fn COMMIT_NAME() -> &'static str {
    "Commit accepted files"
}
pub fn COMMITTING() -> &'static str {
    "Committing…"
}
pub fn COMMIT_NOTHING() -> &'static str {
    "Nothing accepted: accept a file or hunk to commit it"
}
pub fn COMMIT_BLANK() -> &'static str {
    "Write a message to commit"
}
pub fn COMMIT_OUTPUT() -> &'static str {
    "Why the commit failed"
}
/// What stands for the start of an output too long to show whole.
pub fn OUTPUT_CUT() -> &'static str {
    "(the start of the output is left out)\n"
}

pub fn accepted_files(count: usize) -> String {
    match count {
        1 => "1 file accepted".to_owned(),
        count => format!("{count} files accepted"),
    }
}

/// The name of a hunk for assistive technology.
pub fn hunk_name(accepted: bool, header: &str) -> String {
    let state = if accepted { "accepted" } else { "pending" };
    format!("{state} hunk {header}")
}

/// The name of a button of the file `path`.
pub fn file_action_name(verb: &str, path: &str) -> String {
    format!("{verb} {path}")
}

/// The name of a button of the hunk named `hunk` in `path`.
pub fn hunk_action_name(verb: &str, hunk: &str, path: &str) -> String {
    format!("{verb} {hunk} of {path}")
}

/// Why an action on the changes did nothing.
pub fn change_failed(error: &str) -> String {
    format!("Not done: {error}")
}

/// Why the changes could not be read.
pub fn changes_failed(error: &str) -> String {
    format!("Could not read the changes: {error}")
}

/// The letter of a file's status in the list.
pub fn change_letter(status: gvade_core::changes::Status) -> &'static str {
    use gvade_core::changes::Status;
    match status {
        Status::Added => "A",
        Status::Modified => "M",
        Status::Deleted => "D",
        Status::Renamed => "R",
        Status::Copied => "C",
        Status::TypeChanged => "T",
        Status::Untracked => "?",
        Status::Conflicted => "U",
    }
}

/// The word of a file's status, for assistive technology.
pub fn change_word(status: gvade_core::changes::Status) -> &'static str {
    use gvade_core::changes::Status;
    match status {
        Status::Added => "added",
        Status::Modified => "modified",
        Status::Deleted => "deleted",
        Status::Renamed => "renamed",
        Status::Copied => "copied",
        Status::TypeChanged => "type changed",
        Status::Untracked => "new, untracked",
        Status::Conflicted => "conflicted",
    }
}

/// The counts of a file in the list.
pub fn change_counts(added: u64, removed: u64) -> String {
    format!("+{added} -{removed}")
}

/// A binary file's one line.
pub fn binary_change(kib: u64) -> String {
    format!("binary file, {kib} KiB")
}

/// A file past the limits: its counts only, until "Show anyway".
pub fn too_large(added: u64, removed: u64, lines: u64, bytes: u64) -> String {
    format!(
        "Too large to show ({lines} lines, {} KiB): +{added} -{removed}",
        bytes.div_ceil(1024)
    )
}

/// A mode change, as one line.
pub fn mode_change(old: u32, new: u32) -> String {
    format!("mode {old:o} → {new:o}")
}

/// A symlink change, as one line.
pub fn symlink_change(old: Option<&str>, new: Option<&str>) -> String {
    match (old, new) {
        (None, Some(new)) => format!("symlink to {new}"),
        (Some(old), None) => format!("symlink to {old} removed"),
        (Some(old), Some(new)) => format!("symlink {old} → {new}"),
        (None, None) => "symlink changed".to_owned(),
    }
}

/// The old path of a renamed or copied file.
pub fn renamed_from(path: &str) -> String {
    format!("from {path}")
}

/// A session commit's row: the mark of whether it is unfolded, short sha and subject.
pub fn commit_row(sha: &str, subject: &str, open: bool) -> String {
    let mark = if open { "▾" } else { "▸" };
    let short = sha.get(..7).unwrap_or(sha);
    format!("{mark} {short} {subject}")
}

/// Said above the commits when they are listed from a merge base, not the session base.
pub fn commits_from_merge_base(gone: bool) -> &'static str {
    if gone {
        "The session base is gone: commits listed from the merge base with its branch"
    } else {
        "The session base is not an ancestor of HEAD: commits listed from the merge base"
    }
}

// The create form of the Pull requests view (T12 B4).
pub fn PULL_NEW() -> &'static str {
    "New pull request"
}
pub fn PULL_NEW_NAME() -> &'static str {
    "Open the form for a new pull request"
}
pub fn PULL_FORM() -> &'static str {
    "New pull request form"
}
pub fn PULL_FORM_TITLE() -> &'static str {
    "Title"
}
pub fn PULL_FORM_BODY() -> &'static str {
    "Description"
}
pub fn PULL_FORM_BASE() -> &'static str {
    "Base branch"
}
pub fn PULL_FORM_DRAFT() -> &'static str {
    "Draft pull request"
}
pub fn PULL_FORM_BACK() -> &'static str {
    "Back"
}
pub fn PULL_FORM_CREATE() -> &'static str {
    "Create"
}
pub fn PULL_FORM_CREATE_NAME() -> &'static str {
    "Create the pull request"
}
pub fn PULL_FORM_PUSH_NAME() -> &'static str {
    "Push the branch"
}
pub fn PULL_FORM_TRUST_NAME() -> &'static str {
    "Trust the workspace"
}
pub fn PULL_FORM_CREATING() -> &'static str {
    "Creating the pull request\u{2026}"
}
pub fn PULL_FORM_PREFILLING() -> &'static str {
    "Reading the branch\u{2026}"
}
pub fn PULL_FORM_CONFIRM() -> &'static str {
    "Confirm and create"
}
pub fn PULL_FORM_CANCEL_CONFIRM() -> &'static str {
    "Do not create"
}
pub fn PULL_FORM_TRUST() -> &'static str {
    "Trust this workspace\u{2026}"
}
pub fn PULL_FORM_PUSH() -> &'static str {
    "Push"
}
pub fn PULL_FORM_UNTRUSTED() -> &'static str {
    "The workspace is not trusted: trust it before a pull request is created"
}

/// The button of the draft box, ticked or not.
pub fn pull_form_draft(on: bool) -> String {
    format!(
        "{} {}",
        if on { "\u{2611}" } else { "\u{2610}" },
        PULL_FORM_DRAFT()
    )
}

/// Why Create is disabled while commits are not on `origin`.
pub fn pull_form_unpushed(count: usize) -> String {
    match count {
        1 => "1 commit is not pushed: push it before creating the pull request".to_owned(),
        n => format!("{n} commits are not pushed: push them before creating the pull request"),
    }
}

/// Why Create is disabled while the branch has no upstream of its own on `origin`.
pub fn PULL_FORM_NOT_PUSHED() -> &'static str {
    "The branch is not on origin: push it before creating the pull request"
}

/// What a refusal or a failure of the creation says; nothing was created.
pub fn pull_form_failed(why: &str) -> String {
    format!("No pull request was created: {why}")
}

/// What a guard that asks wants the person to confirm.
pub fn pull_form_guard_ask(guard: &str, message: &str) -> String {
    format!("The guard `{guard}` asks before this runs: {message}")
}

/// The command the guards saw, shown before it is confirmed.
pub fn pull_form_command(command: &str) -> String {
    format!("Command: {command}")
}

/// Said in the form when the checkout has no branch.
pub fn PULL_FORM_DETACHED() -> &'static str {
    "No branch is checked out: switch to a branch to create a pull request"
}
