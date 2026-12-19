//! Every interface string, in English, in this module alone (Q-89), ready for translation. What git, the system or
//! the core's state file say about a failure goes through as they say it.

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
pub const STATE_SET_ASIDE: &str = "The saved state could not be used";
/// Start of the notice of a state file that could not be loaded nor renamed.
pub const STATE_NOT_LOADED: &str = "The saved state could not be loaded";
/// Start of the notice of a failed save.
pub const STATE_NOT_SAVED: &str = "Your changes could not be saved";
/// The system names no folder for the state file.
pub const NO_CONFIG_FOLDER: &str =
    "No config folder was found: what you open will not be remembered.";

/// The notice of a state file that was renamed.
pub fn state_set_aside(report: &SetAside) -> String {
    format!(
        "{STATE_SET_ASIDE} ({}). The file was kept as {}.",
        report.reason,
        report.moved_to.display()
    )
}

/// The notice of a state file that could not be loaded.
pub fn state_not_loaded(error: &StateError) -> String {
    format!("{STATE_NOT_LOADED}: {}", state_error(error))
}

/// The notice of a failed save.
pub fn state_not_saved(error: &StateError) -> String {
    format!("{STATE_NOT_SAVED}: {}", state_error(error))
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
pub const SIDEBAR: &str = "Workspaces";
/// The workspace header.
pub const HEADER: &str = "Workspace";
/// The tree pane.
pub const TREE: &str = "Files";
/// The file view.
pub const FILE_VIEW: &str = "File";
/// The handle that resizes the tree pane.
pub const RESIZE_TREE: &str = "Resize the file tree";
/// The terminal panel's button and title.
pub const TERMINAL: &str = "Terminal";
/// The terminal panel.
pub const TERMINAL_PANEL: &str = "Terminal panel";
/// The title of the panel with no workspace to start a terminal in.
pub const NO_TERMINAL_PLACE: &str = "No workspace open";
/// Before the reason why a terminal did not start.
pub const TERMINAL_FAILED: &str = "The terminal did not start:";
/// The line under the last screen of a shell that ended.
pub const SHELL_ENDED: &str = "The shell ended";
/// The action that starts the shell of a place again.
pub const RESTART: &str = "Restart";
/// The handle that resizes the terminal panel.
pub const RESIZE_TERMINAL: &str = "Resize the terminal panel";

/// The section of what was opened before.
pub const RECENT: &str = "Recent";
/// The button that asks for a folder to open.
pub const OPEN_FOLDER: &str = "Open folder";
/// The title of the folder dialog.
pub const DIALOG_TITLE: &str = "Choose a folder";
/// The path field.
pub const PATH_FIELD: &str = "Path of a repository";
/// The button that opens the typed path.
pub const OPEN: &str = "Open";
/// The filter over the lists.
pub const FILTER_FIELD: &str = "Filter by name";
/// The button that adds a repos folder.
pub const ADD_REPOS_FOLDER: &str = "Add a repos folder";
/// The notice for a folder that was added as a repos folder because it holds repositories (T46).
pub fn folder_added(folder: &std::path::Path) -> String {
    format!(
        "`{}` is not a repository but holds some: added as a repos folder.",
        folder.display()
    )
}
/// The button that takes a repos folder out.
pub const REMOVE_REPOS_FOLDER: &str = "Remove folder";
/// The button that takes a missing repository out of the recent list.
pub const REMOVE: &str = "Remove";
/// The button that closes a notice.
pub const DISMISS: &str = "Dismiss";
/// The mark of a repository that uses Galivelop-workflow (Q-88).
pub const WORKFLOW: &str = "workflow";
/// The name, for assistive technology, of the bar that marks the active workspace.
pub const ACTIVE_WORKSPACE: &str = "Active workspace";
/// The name, for assistive technology, of the sidebar's entry that reads [`OPEN`].
pub const OPEN_ENTRY: &str = "Open a workspace";
/// The item of a workspace's context menu.
pub const CLOSE_WORKSPACE: &str = "Close workspace";
/// The sign on the close button of a workspace.
pub const CLOSE_SIGN: &str = "\u{d7}";
/// The button of the workspace header that scans it again.
pub const REFRESH: &str = "Refresh";
/// The header's note of a merge waiting to be committed or aborted.
pub const MERGE_IN_PROGRESS: &str = "merge in progress";

/// The header's button that reads GitHub again (pull requests and CI).
pub const REFRESH_GITHUB: &str = "Refresh GitHub";
/// The same button while a read runs: it ends it.
pub const CANCEL_GITHUB: &str = "Cancel GitHub read";
/// What the refresh button shows, short because the header is tight; the long text is its name.
pub const REFRESH_GITHUB_SHORT: &str = "GitHub";
/// What the cancel button shows.
pub const CANCEL_GITHUB_SHORT: &str = "Stop";
/// The name of the list of the CI's checks.
pub const CI_LIST: &str = "CI checks";
/// A check of the list that `ciIgnore` leaves out of the verdict.
pub const CI_IGNORED: &str = "ignored";
/// The CI list's note when the commit has no check.
pub const CI_NO_CHECKS: &str = "No checks";
/// The CI list's note when nothing was read yet.
pub const CI_NOT_READ: &str = "Not read yet";
/// The CI list's note when it has no check to list: why, when it is not known.
pub fn ci_list_empty(shown: &crate::github::CiShown) -> String {
    use crate::github::CiShown;
    match shown {
        CiShown::NotRead => CI_NOT_READ.to_owned(),
        CiShown::Unknown(why) => format!("CI unknown: {why}"),
        _ => CI_NO_CHECKS.to_owned(),
    }
}
/// The CI list's note when the last read failed and what is listed is the one before.
pub fn ci_read_failed(why: &str) -> String {
    format!("The last read failed: {why}")
}
/// The button of a check's link.
pub const CI_OPEN_LINK: &str = "Open";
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
pub const GITHUB_DIALOG: &str = "GitHub";
/// The header's short label when `gh` is not installed; the long text is its name.
pub const GH_CHIP_MISSING: &str = "No gh";
pub const GH_CHIP_MISSING_NAME: &str = "GitHub CLI not installed: show how to get it";
/// The header's short label when nobody is signed in.
pub const GH_CHIP_SIGNED_OUT: &str = "Sign in";
pub const GH_CHIP_SIGNED_OUT_NAME: &str = "Not signed in to GitHub: sign in";
/// The header's short label when the workspace has no repo on github.com.
pub const GH_CHIP_NO_REPO: &str = "No GitHub";
pub const GH_CHIP_NO_REPO_NAME: &str = "This workspace has no repo on github.com: why";
/// `gh` is missing: what it is and the next step.
pub const GH_MISSING_TEXT: &str = "GitHub features use the GitHub CLI (`gh`), which is not installed. Install it, sign in once with it, and press Refresh.";
pub const GH_INSTALL: &str = "Open the install page";
/// Not signed in: what it is and the next step.
pub const GH_SIGNED_OUT_TEXT: &str =
    "You are not signed in to github.com. Sign in to see pull requests and CI for this repo.";
pub const GH_SIGN_IN: &str = "Sign in";
/// No repo on github.com: what it is and the next step; the reason follows.
pub const GH_NO_REPO_TEXT: &str = "This workspace has no repo on github.com, so there is nothing to read from GitHub. To use it, give the repo an `origin` remote on github.com.";
/// The workspace is not trusted: the workflow's own CI verdict is not used.
pub const GH_UNTRUSTED_NOTE: &str = "This workspace is not trusted: the CI shown comes from GitHub's checks, not from the repo's own script. Trust the workspace to use the script.";
/// Signed in: who and where the token is kept.
pub fn gh_signed_in(login: &str) -> String {
    format!("Signed in to github.com as {login}.")
}
/// A read of GitHub failed: the reason follows.
pub const GH_READ_FAILED: &str = "GitHub could not be read:";
/// The one-time code's label and the steps around it.
pub const LOGIN_CODE: &str = "One-time code";
pub const LOGIN_WAITING: &str = "Starting the sign-in\u{2026}";
pub const LOGIN_STEPS: &str =
    "Copy the code, open GitHub, type it there and approve. This window waits up to 10 minutes.";
pub const LOGIN_COPY: &str = "Copy code";
pub const LOGIN_OPEN_BROWSER: &str = "Open browser";
pub const LOGIN_GIT_ON: &str = "\u{2611} Use this login for git push and fetch too";
pub const LOGIN_GIT_OFF: &str = "\u{2610} Use this login for git push and fetch too";
pub const LOGIN_GIT_NAME_ON: &str = "Use this login for git push and fetch too, ticked";
pub const LOGIN_GIT_NAME_OFF: &str = "Use this login for git push and fetch too, not ticked";
pub const LOGIN_SIGNED: &str = "Signed in.";
pub const LOGIN_PLAIN_FILE: &str =
    "Warning: gh kept the token in a plain file (hosts.yml), not in the system keyring.";
pub const LOGIN_NO_GIT: &str = "Signed in, but git was not set up with this login:";
pub fn login_failed(why: &str) -> String {
    format!("Sign-in failed: {why}")
}

pub const FETCH: &str = "Fetch";
pub const BRING_IN: &str = "Bring in";
pub const PUSH: &str = "Push";
pub const ABORT_MERGE: &str = "Abort merge";
/// The header's button that holds Fetch, Bring in and Push when the window is narrow, and the menu's own name.
pub const GIT_MENU: &str = "Git";
pub const GIT_MENU_DIALOG: &str = "Git menu";
/// Why the git buttons of an untrusted workspace take nothing.
pub const TRUST_FIRST: &str = "trust this repo first";
/// The header's button that opens the trust dialog.
pub const TRUST_REPO: &str = "Trust\u{2026}";
/// The trust dialog's yes when no session waits for it.
pub const TRUST_ONLY: &str = "Trust";
/// The workflow band's button that runs the repo's check as a job.
pub const RUN_CHECK: &str = "Run check";
/// Why the band's Run check takes nothing while a git job runs.
pub const GIT_JOB_RUNNING: &str = "another git job is running";
/// The band's line for the last check that ran: its commit and its closing line.
pub fn last_check(commit: &str, line: &str) -> String {
    format!("Last check on {commit}: {line}")
}
pub const UNDO_MERGE: &str = "Undo merge";
pub const JOB_CANCELLED: &str = "cancelled";
pub const JOB_STRIP: &str = "Git job";
pub const JOB_OUTPUT: &str = "Git job output";
pub const SHOW_OUTPUT: &str = "Show output";
pub const HIDE_OUTPUT: &str = "Hide output";
pub const CANCEL_JOB: &str = "Cancel job";
pub const NO_OUTPUT: &str = "No output yet.";
pub const MERGE_DIALOG: &str = "Merge the upstream?";
/// The header's branch menu: the group titles, the items and the field.
pub const BRANCH_MENU: &str = "Branches";
/// The menu's own name, apart from the header button that opens it.
pub const BRANCH_MENU_DIALOG: &str = "Branch menu";
pub const BRANCHES_LOCAL: &str = "Local";
pub const BRANCHES_REMOTE: &str = "Remote only";
pub const BRANCHES_SESSIONS: &str = "Sessions and worktrees";
pub const BRANCH_NAME_FIELD: &str = "New branch name";
pub const SWITCH: &str = "Switch";
pub const CREATE_BRANCH: &str = "Create and switch";
pub const DELETE_BRANCH: &str = "Delete merged";
pub const BRING_IN_PROTECTED: &str = "Bring in the protected branch";
/// The menu's note on a session or worktree branch: the cleanup view owns it.
pub const SESSION_BRANCH_NOTE: &str = "managed in the cleanup view";

pub fn switch_to(name: &str) -> String {
    format!("Switch to {name}")
}

pub fn delete_named(name: &str) -> String {
    format!("Delete {name}")
}

pub const MERGE_YES: &str = "Merge";

/// Merging an ended session (T11 done-when 17): the button, the box and the notes.
pub const MERGE_SESSION: &str = "Merge";
pub const CANCEL_MERGE: &str = "Cancel merge";
pub const MERGE_MESSAGE: &str = "Merge message";
/// The merge box's action when the metrics ledger is the only uncommitted path; the person presses Merge afterwards.
pub const COMMIT_LEDGER: &str = "Commit the ledger";
pub const MERGE_BOX: &str = "Merge the session";
/// Why a merge could not find the session it was asked for.
pub const MERGE_NO_SESSION: &str = "the session is not in this workspace";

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
        Some(GitAction::Fetch) => FETCH,
        Some(GitAction::BringIn | GitAction::MergeDiverged) => BRING_IN,
        Some(GitAction::Push) => PUSH,
        Some(GitAction::AbortMerge) => ABORT_MERGE,
        Some(GitAction::Switch(_) | GitAction::SwitchRemote { .. }) => SWITCH,
        Some(GitAction::CreateBranch(_)) => CREATE_BRANCH,
        Some(GitAction::DeleteBranch(_)) => DELETE_BRANCH,
        Some(GitAction::BringInProtected) => BRING_IN_PROTECTED,
        Some(GitAction::UndoMerge) => UNDO_MERGE,
        Some(GitAction::Check) => RUN_CHECK,
        Some(GitAction::MergeSession { .. }) => MERGE_SESSION,
        Some(GitAction::CommitLedger { .. }) => COMMIT_LEDGER,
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
pub const CLOSE_CHANGES: &str = "Back to the file";
pub const WORKSPACE_CHANGES: &str = "Workspace changes";

/// The Pull requests view (T12 B3a): the header's button, the view's name, the switch, the rows and their words.
pub const PULLS_BUTTON: &str = "Pull requests";
/// The same, cut short where the header has no room (untrusted, merge in progress).
pub const PULLS_BUTTON_SHORT: &str = "PRs";
/// The header's button when the branch has an open pull request.
pub fn pulls_button_branch(number: u64) -> String {
    format!("PR #{number}")
}
pub const PULLS_VIEW: &str = "Pull requests";
pub const PULLS_BACK: &str = "Back to the file";
pub const PULLS_OPEN: &str = "Open";
pub const PULLS_CLOSED: &str = "Closed";
pub const PULLS_OPEN_NAME: &str = "Show the open pull requests";
pub const PULLS_CLOSED_NAME: &str = "Show the closed and merged pull requests";
pub const PULLS_REFRESH: &str = "Refresh";
pub const PULLS_REFRESH_NAME: &str = "Refresh the pull requests";
pub const PULLS_SELECT: &str = "Select a pull request";
pub const PULLS_DETAIL: &str = "Pull request detail";
pub const PULLS_READING: &str = "Reading pull requests\u{2026}";
pub const PULLS_NONE_OPEN: &str = "No open pull requests";
pub const PULLS_NONE_CLOSED: &str = "No closed or merged pull requests";
/// The row of the current branch's pull request.
pub const PULLS_CURRENT: &str = "\u{25c6} current branch";
pub const PULLS_DRAFT: &str = "draft";
pub const PULLS_BROWSER: &str = "Open in browser";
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
pub const PULLS_DETAIL_BACK: &str = "Back to the list";
pub const PULLS_DETAIL_READING: &str = "Reading the pull request\u{2026}";
pub const PULLS_NO_DESCRIPTION: &str = "No description";
pub const PULLS_DESCRIPTION: &str = "Description";
pub const PULLS_NO_CHECKS: &str = "No checks";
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
pub const LOADING: &str = "loading";
/// A workspace `git` could not check.
pub const UNVERIFIED: &str = "not verified";

/// The name of the button that closes the workspace `name`.
pub fn close_workspace(name: &str) -> String {
    format!("Close {name}")
}

/// The mark of a recent repository that is gone.
pub const MISSING: &str = "missing";
/// A recent list with nothing in it.
pub const NO_RECENT: &str = "Nothing opened yet.";
/// A repos folder still being listed.
pub const READING: &str = "Reading the folder\u{2026}";
/// A repos folder with nothing to list.
pub const NO_REPOS: &str = "No other repositories here.";
/// A filter that leaves a section empty.
pub const NO_MATCH: &str = "No name matches the filter.";
/// A repository with no commits.
pub const NO_COMMITS: &str = "no commits";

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
pub const FOLDER_OPEN_MARK: &str = "▾";
pub const FOLDER_CLOSED_MARK: &str = "▸";
pub const NO_FILES: &str = "No files";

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
pub const NOTHING_OPEN: &str = "Choose a file in the tree to see it here.";
pub const TRUNCATED: &str = "This file is too large: only its beginning is shown.";
pub const LOSSY: &str = "This file is not valid UTF-8: some characters are replaced.";
pub const FILE_TEXT: &str = "File contents";
pub const CLOSE: &str = "Close";
pub const REMOVE_FROM_RECENT: &str = "Remove from recent";

/// What a binary file of `size` bytes shows.
pub fn binary_file(size: u64) -> String {
    let unit = if size == 1 { "byte" } else { "bytes" };
    format!("Binary file of {size} {unit}: its contents are not shown.")
}

// The workflow band (T5).
/// The workflow band, for assistive technology.
pub const WORKFLOW_BAND: &str = "Workflow state";
/// The button that opens the band to every field.
pub const BAND_OPEN: &str = "Show details";
/// The button that folds the band to one line.
pub const BAND_FOLD: &str = "Hide details";
/// The band of a repository whose log has nothing to show on the line.
pub const BAND_EMPTY: &str = "Workflow";
/// The part of the band that holds every field, with its own scroll.
pub const BAND_DETAILS: &str = "Workflow details";
pub const TASK: &str = "Task";
pub const NEXT_STEP: &str = "Next step";
pub const CHECK: &str = "Check";
pub const LAST_STABLE_POINT: &str = "Last stable point";
pub const BRANCHES: &str = "Branches";
pub const OPEN_QUESTIONS: &str = "Open questions";
pub const NOTICES: &str = "Notices";
pub const PENDING: &str = "Pending";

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
pub const ANSWER_OK: &str = "ok";
/// The button that answers a question with what its field holds.
pub const ANSWER: &str = "Answer";
/// What the empty field of a question reads.
pub const ANSWER_FIELD: &str = "Your answer";

/// The name, for assistive technology, of the `ok` button of the question `id`.
pub fn answer_ok(id: &str) -> String {
    format!("{ANSWER_OK} {id}")
}

/// The name, for assistive technology, of the answer field of the question `id`.
pub fn answer_field(id: &str) -> String {
    format!("{ANSWER_FIELD} to {id}")
}

/// The name, for assistive technology, of the `Answer` button of the question `id`.
pub fn answer_button(id: &str) -> String {
    format!("{ANSWER} {id}")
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

pub const CLEANUP_SIGN: &str = "Clean up sessions";
pub const CLEANUP_DIALOG: &str = "Clean up sessions";
pub const CLEANUP_LOADING: &str = "Reading the sessions\u{2026}";
pub const CLEANUP_NONE: &str = "No ended sessions.";
pub const CLEANUP_UNRECORDED: &str = "Worktrees no session recorded";
pub const CLEANUP_CLOSE: &str = "Close";
pub const CLEANUP_REMOVE: &str = "Remove";
pub const CLEANUP_CHANGES: &str = "View changes";
pub const CLEANUP_FORCE: &str = "Remove anyway";
pub const CLEANUP_FORGET: &str = "Forget";
pub const CLEANUP_UNLOCK: &str = "Unlock";
pub const CLEANUP_STALE: &str = "Locks left by a gvade that is no longer running";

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

pub const NEW_SESSION_DIALOG: &str = "New session";
pub const NEW_SESSION_SIGN: &str = "+ New session";
pub const SESSION_NAME_FIELD: &str = "Session name";
pub const SESSION_PROMPT_FIELD: &str = "First prompt (optional)";
pub const CREATE_SESSION: &str = "Create";
pub const CANCEL: &str = "Cancel";
pub const STARTING_SESSION: &str = "Starting the session\u{2026}";
pub const NO_AGENT: &str = "No agent is installed: none of the supported programs is on the PATH.";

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
        None => COST_UNKNOWN.to_owned(),
    }
}

/// The pane's warning for an agent that reported a mode in which it approves edits or commands by itself.
pub fn auto_approve_mode(agent: &str, mode: &str) -> String {
    format!("{agent} is in `{mode}` mode, which approves edits or commands without asking")
}

pub const SESSION_NOT_RUNNING: &str = "Not running; the transcript is not kept";
pub const COST_UNKNOWN: &str = "unknown";
pub const SESSION_PANE: &str = "Session";
pub const THOUGHT: &str = "thinking";
pub const PLAN: &str = "Plan";
/// The line that stands for the oldest entries of a long transcript, dropped to keep it bounded.
pub fn history_trimmed(count: usize) -> String {
    format!("{count} older entries dropped")
}

pub const FOLLOW_END: &str = "Jump to the end";
/// The pane's input box, its Send button and its Stop button.
pub const SESSION_INPUT: &str = "Message to the agent";
pub const SEND: &str = "Send";
pub const STOP: &str = "Stop";
/// The permission box: its name for assistive technology and the line saying what the agent asks.
pub const PERMISSION_BOX: &str = "Permission request";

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
pub const PERMISSION_ALWAYS: &str = "Always";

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
pub const TURN_RUNNING: &str = "Working; Send waits for the turn to end";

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
pub const CLOSE_CONFIRM_DIALOG: &str = "Close workspace?";
pub const CLOSE_YES: &str = "Yes, close";
pub const CLOSE_NO: &str = "No, keep it";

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
pub const EXIT_CONFIRM_DIALOG: &str = "Exit?";
pub const EXIT_YES: &str = "Yes, exit";
pub const EXIT_NO: &str = "No, stay";

// The trust dialog (T8 done-when 10).
pub const TRUST_DIALOG: &str = "Trust this workspace?";
pub const TRUST_NOT_TRUSTED: &str = "The agents read these files of the workspace and may run what they name. No session starts here until you trust them.";
/// What the dialog says of git (Q-284): what runs with git operations and the check, and what the list cannot cover.
pub const TRUST_GIT: &str = "Git operations and the check also run the repo's hooks and the check's commands (build scripts, tests); those commands cannot be hashed, so trusting the workspace trusts them too. No git operation other than status, branches and diffs runs here until you trust it.";
pub const TRUST_GATE_OFF: &str = "there is no trust gate, so no git operation runs here";
pub const TRUST_CHANGED: &str = "These files changed since you trusted this workspace. No session starts here until you trust them again.";
pub const TRUST_NO_FILES: &str = "No agent file was found in the workspace.";
pub const TRUST_GONE: &str = "Gone since you trusted it";
pub const TRUST_WORKTREE: &str =
    "In the session's worktree (checked out from HEAD, where the agent runs)";
pub const TRUST_ACCEPT: &str = "Trust and start";
pub const TRUST_CANCELLED: &str = "Not started: the workspace was not trusted.";
pub const TRUST_BUSY: &str = "Not started: another trust question is open.";
pub const TRUST_NO_CONFIG: &str =
    "Not started: there is no config folder to keep the trusted workspaces in.";
pub const TRUST_NO_HOME: &str =
    "Not started: the home folder, whose agent settings the trust check reads, is unknown.";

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
pub const TRANSCRIPT_TAB: &str = "Transcript";
pub const CHANGES_TAB: &str = "Changes";
pub const HISTORY_TAB: &str = "History";
pub const HISTORY_BACK: &str = "Back to the history";
pub const HISTORY_LOADING: &str = "Reading the stored sessions…";
pub const HISTORY_EMPTY: &str = "No stored sessions yet";
pub const HISTORY_NO_SPEND: &str = "—";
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
pub const TAB_SHOWN: &str = "▸";
pub fn tab_name(name: &str, shown: bool) -> String {
    if shown {
        format!("{name} tab, shown")
    } else {
        format!("{name} tab")
    }
}

/// The Changes tab: its regions, its sections and what it says while it reads or when it cannot.
pub const CHANGED_FILES: &str = "Changed files";
pub const DIFF: &str = "Diff";
pub const UNCOMMITTED_CHANGES: &str = "Uncommitted changes";
pub const SESSION_COMMITS: &str = "Session commits";
pub const NO_UNCOMMITTED: &str = "Nothing uncommitted";
pub const NO_SESSION_COMMITS: &str = "No commits in this session yet";
pub const CHANGES_LOADING: &str = "Reading the changes…";
pub const NO_FILE_SELECTED: &str = "Pick a file to see its diff";
pub const NO_TEXT_CHANGE: &str = "No change in the content";
pub const SHOW_ANYWAY: &str = "Show anyway";
pub const CONFLICTED: &str = "Conflicted: resolve the conflict to see its hunks";
pub const NO_LONGER_CHANGED: &str = "This file is no longer changed; refresh the tab";
/// The glyph and the word of an accepted hunk (in the index), never told by colour alone.
pub const HUNK_ACCEPTED: &str = "✓ accepted";
pub const NO_NEWLINE: &str = "\\ No newline at end of file";

pub const ACCEPT: &str = "Accept";
pub const TAKE_BACK: &str = "Take back";
pub const REJECT: &str = "Reject";
pub const UNDO_REJECT: &str = "Undo reject";
pub const CHANGES_REMOVING: &str =
    "Accept, reject, undo and commit wait: the session's worktree is being removed";
pub const CHANGES_BLOCKED: &str = "Accept, reject, undo and commit wait: a turn is running (the agent works or needs your answer)";
pub const CHANGES_BLOCKED_BY_JOB: &str =
    "Accept, reject, undo and commit wait: a git job is running in this workspace";
/// Why a git job is refused while an action on the workspace's changes runs in the same checkout.
pub const GIT_WAITS_CHANGES: &str =
    "An accept, reject, undo or commit is running in this workspace; try again when it ends";

/// The commit box of the Changes tab (T9 done-when 13).
pub const COMMIT_BOX: &str = "Commit box";
pub const COMMIT_MESSAGE: &str = "Commit message";
pub const COMMIT: &str = "Commit";
/// The Commit button for assistive technology.
pub const COMMIT_NAME: &str = "Commit accepted files";
pub const COMMITTING: &str = "Committing…";
pub const COMMIT_NOTHING: &str = "Nothing accepted: accept a file or hunk to commit it";
pub const COMMIT_BLANK: &str = "Write a message to commit";
pub const COMMIT_OUTPUT: &str = "Why the commit failed";
/// What stands for the start of an output too long to show whole.
pub const OUTPUT_CUT: &str = "(the start of the output is left out)\n";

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
pub const PULL_NEW: &str = "New pull request";
pub const PULL_NEW_NAME: &str = "Open the form for a new pull request";
pub const PULL_FORM: &str = "New pull request form";
pub const PULL_FORM_TITLE: &str = "Title";
pub const PULL_FORM_BODY: &str = "Description";
pub const PULL_FORM_BASE: &str = "Base branch";
pub const PULL_FORM_DRAFT: &str = "Draft pull request";
pub const PULL_FORM_BACK: &str = "Back";
pub const PULL_FORM_CREATE: &str = "Create";
pub const PULL_FORM_CREATE_NAME: &str = "Create the pull request";
pub const PULL_FORM_PUSH_NAME: &str = "Push the branch";
pub const PULL_FORM_TRUST_NAME: &str = "Trust the workspace";
pub const PULL_FORM_CREATING: &str = "Creating the pull request\u{2026}";
pub const PULL_FORM_PREFILLING: &str = "Reading the branch\u{2026}";
pub const PULL_FORM_CONFIRM: &str = "Confirm and create";
pub const PULL_FORM_CANCEL_CONFIRM: &str = "Do not create";
pub const PULL_FORM_TRUST: &str = "Trust this workspace\u{2026}";
pub const PULL_FORM_PUSH: &str = "Push";
pub const PULL_FORM_UNTRUSTED: &str =
    "The workspace is not trusted: trust it before a pull request is created";

/// The button of the draft box, ticked or not.
pub fn pull_form_draft(on: bool) -> String {
    format!(
        "{} {PULL_FORM_DRAFT}",
        if on { "\u{2611}" } else { "\u{2610}" }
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
pub const PULL_FORM_NOT_PUSHED: &str =
    "The branch is not on origin: push it before creating the pull request";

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
pub const PULL_FORM_DETACHED: &str =
    "No branch is checked out: switch to a branch to create a pull request";
