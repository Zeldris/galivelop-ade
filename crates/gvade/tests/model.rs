//! The application model behind the views, over real `git` in temporary folders.
#![cfg_attr(not(unix), allow(dead_code, unused_imports))]

// The same repositories as the core's tests.
#[path = "../../gvade-core/tests/common/mod.rs"]
mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use common::*;
use gvade::model::{FolderReport, Job, Model, Outcome, Screen, SharedGit, Status};
use gvade::strings;
use gvade_core::content::Content;
use gvade_core::git::{GitCli, Head};
use gvade_core::state::{AppState, StateFile};
use gvade_core::tree::Move;
use gvade_core::workspace::Workspace;

fn git_cli() -> SharedGit {
    Arc::new(GitCli::default())
}

fn state_file(dir: &Path) -> StateFile {
    StateFile::at(dir.join("config").join("recent.json"))
}

/// Runs every queued job, and those they queue, each on a thread of its own as the interface does.
fn settle(model: &mut Model) {
    loop {
        let jobs = model.take_jobs();
        if jobs.is_empty() {
            return;
        }
        for job in jobs {
            let outcome = std::thread::spawn(move || job.run())
                .join()
                .expect("the job");
            model.apply(outcome);
        }
    }
}

fn start(dir: &Path) -> Model {
    let mut model = Model::load(git_cli(), Some(state_file(dir)));
    settle(&mut model);
    model
}

fn root_of(path: &Path) -> PathBuf {
    Workspace::open(&GitCli::default(), path)
        .expect("opens")
        .root
}

/// A repository with `src/main.rs` and `readme.txt`.
fn project(parent: &Path, name: &str) -> PathBuf {
    let root = repo(parent, name);
    write(&root, "src/main.rs", "fn main() {}\n");
    root_of(&root)
}

fn open(model: &mut Model, path: &Path) {
    model.open(path).expect("opens");
    settle(model);
}

fn saved(dir: &Path) -> AppState {
    state_file(dir).load().expect("loads").state
}

fn names(model: &Model) -> Vec<String> {
    model.workspaces().map(|one| one.name.clone()).collect()
}

fn active_name(model: &Model) -> Option<&str> {
    model.active().map(|one| one.name.as_str())
}

fn rows(model: &Model) -> Vec<String> {
    let active = model.active().expect("an active workspace");
    active
        .tree
        .rows()
        .iter()
        .map(|row| row.name.clone())
        .collect()
}

fn lines(model: &Model) -> Vec<String> {
    let file = model.active().and_then(|one| one.file.as_ref());
    match &file.expect("an open file").content {
        Ok(Content::Text(text)) => text.lines.clone(),
        other => panic!("not text: {other:?}"),
    }
}

#[test]
fn a_first_start_shows_the_welcome_screen_without_notices() {
    let scratch = scratch();
    let model = start(scratch.path());
    assert_eq!(model.screen(), Screen::Welcome);
    assert!(model.active().is_none());
    assert!(model.notices().is_empty(), "{:?}", model.notices());
}

#[test]
fn opening_shows_the_workspace_with_its_tree_and_saves_the_state() {
    let scratch = scratch();
    let root = project(scratch.path(), "alpha");
    let mut model = start(scratch.path());
    open(&mut model, &root.join("src"));

    assert_eq!(model.screen(), Screen::Workspace);
    let active = model.active().expect("active");
    assert_eq!(active.root, root);
    assert!(!active.loading);
    assert!(
        matches!(&active.status, Status::Ready(ws) if ws.head == Head::Branch("main".into())),
        "{:?}",
        active.status
    );
    assert_eq!(rows(&model), ["src", "readme.txt"]);
    let state = saved(scratch.path());
    assert_eq!(state.active_workspace(), Some(root.as_path()));
    assert_eq!(state.recent()[0].path, root);
}

#[test]
fn a_path_that_cannot_be_opened_gives_its_message_and_changes_nothing() {
    let scratch = scratch();
    let plain = scratch.path().join("plain");
    fs::create_dir(&plain).expect("a folder");
    let bare = bare(scratch.path(), "bare.git");
    let gone = scratch.path().join("gone");
    let mut model = start(scratch.path());

    assert_eq!(model.open(&gone), Err(strings::path_not_found(&gone)));
    assert_eq!(model.open(&plain), Err(strings::not_a_repository(&plain)));
    assert_eq!(model.open(&bare), Err(strings::bare_repository(&bare)));
    assert_eq!(model.screen(), Screen::Welcome);
    assert_eq!(model.workspaces().count(), 0);
    assert!(!state_file(scratch.path()).path().exists());
}

#[test]
fn a_missing_git_binary_is_said_when_opening() {
    let scratch = scratch();
    let root = project(scratch.path(), "alpha");
    let program = scratch.path().join("no-git-here");
    let git: SharedGit = Arc::new(GitCli::with_program(&program));
    let mut model = Model::load(git, Some(state_file(scratch.path())));
    assert_eq!(model.open(&root), Err(strings::git_missing(&program)));
}

#[test]
fn a_restart_restores_the_open_workspaces_and_the_active_one_with_the_missing_ones() {
    let scratch = scratch();
    let first = project(scratch.path(), "first");
    let gone = project(scratch.path(), "gone");
    let last = project(scratch.path(), "last");
    let mut model = start(scratch.path());
    for root in [&first, &gone, &last] {
        open(&mut model, root);
    }
    model.switch(&gone);
    fs::remove_dir_all(&gone).expect("gone");

    let mut model = Model::load(git_cli(), Some(state_file(scratch.path())));
    // Before any job has run, what to show is already known.
    assert_eq!(model.screen(), Screen::Workspace);
    assert_eq!(names(&model), ["first", "gone", "last"]);
    assert_eq!(active_name(&model), Some("gone"));
    assert!(model.workspaces().all(|one| one.status == Status::Loading));
    settle(&mut model);

    let ready: Vec<bool> = model
        .workspaces()
        .map(|one| matches!(one.status, Status::Ready(_)))
        .collect();
    assert_eq!(ready, [true, false, true]);
    assert_eq!(model.active().expect("active").status, Status::Missing);
    assert_eq!(saved(scratch.path()).open_workspaces().len(), 3);
    model.switch(&last);
    assert_eq!(rows(&model), ["src", "readme.txt"]);
}

#[test]
fn switching_keeps_each_workspace_expanded_folders_selection_and_open_file() {
    let scratch = scratch();
    let alpha = project(scratch.path(), "alpha");
    let beta = project(scratch.path(), "beta");
    let mut model = start(scratch.path());
    open(&mut model, &alpha);
    model.activate_row(Path::new("src"));
    model.activate_row(Path::new("src/main.rs"));
    assert_eq!(lines(&model), ["fn main() {}"]);

    open(&mut model, &beta);
    assert_eq!(rows(&model), ["src", "readme.txt"]);
    assert!(model.active().expect("active").file.is_none());
    model.tree_move(Move::Up);
    model.tree_move(Move::Enter);
    assert_eq!(lines(&model), ["hello"]);

    model.activate_next();
    assert_eq!(active_name(&model), Some("alpha"));
    assert_eq!(rows(&model), ["src", "main.rs", "readme.txt"]);
    let active = model.active().expect("active");
    assert_eq!(active.tree.selected(), Some(Path::new("src/main.rs")));
    assert_eq!(lines(&model), ["fn main() {}"]);
    model.activate_previous();
    assert_eq!(lines(&model), ["hello"]);
    assert_eq!(
        saved(scratch.path()).active_workspace(),
        Some(beta.as_path())
    );

    // Opening an open one again keeps its state too.
    open(&mut model, &alpha);
    assert_eq!(names(&model), ["alpha", "beta"]);
    assert_eq!(lines(&model), ["fn main() {}"]);
}

#[test]
fn a_click_on_a_folder_opens_and_closes_it() {
    let scratch = scratch();
    let alpha = project(scratch.path(), "alpha");
    let mut model = start(scratch.path());
    open(&mut model, &alpha);
    model.activate_row(Path::new("src"));
    assert_eq!(rows(&model), ["src", "main.rs", "readme.txt"]);
    model.activate_row(Path::new("src"));
    assert_eq!(rows(&model), ["src", "readme.txt"]);
    assert!(model.active().expect("active").file.is_none());
}

#[test]
fn a_file_that_cannot_be_read_shows_why() {
    let scratch = scratch();
    let alpha = project(scratch.path(), "alpha");
    let mut model = start(scratch.path());
    open(&mut model, &alpha);
    fs::remove_file(alpha.join("readme.txt")).expect("removed");
    model.activate_row(Path::new("readme.txt"));
    let file = model.active().and_then(|one| one.file.as_ref());
    assert_eq!(
        file.expect("open").content,
        Err(strings::file_not_found(&alpha.join("readme.txt")))
    );
}

#[test]
fn refresh_reads_the_tree_the_open_file_and_the_branch_again() {
    let scratch = scratch();
    let alpha = project(scratch.path(), "alpha");
    let mut model = start(scratch.path());
    open(&mut model, &alpha);
    model.activate_row(Path::new("src"));
    model.activate_row(Path::new("readme.txt"));
    write(&alpha, "readme.txt", "changed\n");
    write(&alpha, "src/added.rs", "");
    git(&alpha, &["checkout", "--quiet", "-b", "topic"]);

    model.refresh();
    assert!(model.active().expect("active").loading);
    settle(&mut model);

    assert_eq!(rows(&model), ["src", "added.rs", "main.rs", "readme.txt"]);
    assert_eq!(lines(&model), ["changed"]);
    let status = &model.active().expect("active").status;
    assert!(
        matches!(status, Status::Ready(ws) if ws.head == Head::Branch("topic".into())),
        "{status:?}"
    );

    fs::remove_dir_all(alpha.join(".git")).expect("no more git");
    model.refresh();
    settle(&mut model);
    assert_eq!(model.active().expect("active").status, Status::Missing);
    assert_eq!(names(&model), ["alpha"]);
}

#[test]
fn a_late_answer_does_not_undo_a_newer_one() {
    let scratch = scratch();
    let alpha = project(scratch.path(), "alpha");
    let mut model = start(scratch.path());
    open(&mut model, &alpha);
    model.refresh();
    let older = model.take_jobs().pop().expect("a job").run();
    write(&alpha, "newer.txt", "");
    // Opening it again asks anew, whatever is on its way.
    model.open(&alpha).expect("opens");
    settle(&mut model);
    model.apply(older);
    assert_eq!(rows(&model), ["src", "newer.txt", "readme.txt"]);
}

#[test]
fn refreshes_asked_while_one_is_on_its_way_become_a_single_one_after_it() {
    let scratch = scratch();
    let alpha = project(scratch.path(), "alpha");
    let mut model = start(scratch.path());
    open(&mut model, &alpha);
    model.refresh();
    let first = model.take_jobs().pop().expect("a job").run();
    write(&alpha, "later.txt", "");
    model.refresh();
    model.refresh();
    model.refresh();
    assert!(!model.has_jobs(), "nothing piles up");

    model.apply(first);
    let mut jobs = model.take_jobs();
    // The scan's end also starts the GitHub read; it is not a scan.
    jobs.retain(|job| !job.is_github());
    assert_eq!(jobs.len(), 1);
    assert!(model.active().expect("active").loading);
    model.apply(jobs.pop().expect("a job").run());
    let mut rest = model.take_jobs();
    rest.retain(|job| !job.is_github());
    assert!(rest.is_empty());
    assert!(rows(&model).contains(&"later.txt".to_string()));
}

#[test]
fn closing_keeps_the_repo_in_recent_and_the_last_one_closed_shows_the_welcome_screen() {
    let scratch = scratch();
    let alpha = project(scratch.path(), "alpha");
    let beta = project(scratch.path(), "beta");
    let mut model = start(scratch.path());
    open(&mut model, &alpha);
    open(&mut model, &beta);

    model.close(&beta);
    assert_eq!(model.screen(), Screen::Workspace);
    assert_eq!(active_name(&model), Some("alpha"));
    model.close(&alpha);
    assert_eq!(model.screen(), Screen::Welcome);
    let state = saved(scratch.path());
    assert!(state.open_workspaces().is_empty());
    assert_eq!(state.recent().len(), 2);
    assert!(alpha.join("readme.txt").exists());

    assert_eq!(start(scratch.path()).screen(), Screen::Welcome);
}

#[test]
fn the_welcome_screen_can_be_asked_for_and_left_by_switching() {
    let scratch = scratch();
    let alpha = project(scratch.path(), "alpha");
    let mut model = start(scratch.path());
    open(&mut model, &alpha);
    model.show_welcome();
    assert_eq!(model.screen(), Screen::Welcome);
    assert_eq!(names(&model), ["alpha"]);
    model.switch(&alpha);
    assert_eq!(model.screen(), Screen::Workspace);
}

#[test]
fn the_welcome_screen_lists_the_repos_folders_and_marks_what_is_missing() {
    let scratch = scratch();
    let repos = scratch.path().join("repos");
    let listed = project(&repos, "listed");
    let gone = project(scratch.path(), "gone");
    let mut model = start(scratch.path());
    open(&mut model, &gone);
    model.close(&gone);
    fs::remove_dir_all(&gone).expect("gone");
    settle(&mut model);

    model.add_repos_folder(repos.clone());
    assert!(matches!(model.folder_report(&repos), FolderReport::Reading));
    model.show_welcome();
    settle(&mut model);

    let welcome = model.welcome();
    assert!(welcome.recent[0].missing);
    assert_eq!(welcome.folders[0].repos[0].path, listed);
    assert!(matches!(
        model.folder_report(&repos),
        FolderReport::Read { broken: [] }
    ));
    assert_eq!(
        saved(scratch.path()).repos_folders(),
        std::slice::from_ref(&repos)
    );

    model.remove_recent(&gone);
    assert!(model.welcome().recent.is_empty());
    assert!(saved(scratch.path()).recent().is_empty());
    model.remove_repos_folder(&repos);
    assert!(model.welcome().folders.is_empty());
    assert!(saved(scratch.path()).repos_folders().is_empty());
}

#[test]
fn each_showing_of_the_welcome_screen_reads_the_repos_folders_again() {
    let scratch = scratch();
    let repos = scratch.path().join("repos");
    fs::create_dir(&repos).expect("a folder");
    let mut model = start(scratch.path());
    model.add_repos_folder(repos.clone());
    settle(&mut model);
    assert!(model.welcome().folders[0].repos.is_empty());
    project(&repos, "later");
    model.show_welcome();
    settle(&mut model);
    assert_eq!(model.welcome().folders[0].repos.len(), 1);

    fs::remove_dir_all(&repos).expect("gone");
    model.show_welcome();
    settle(&mut model);
    assert!(model.welcome().folders[0].repos.is_empty());
    assert!(
        matches!(model.folder_report(&repos), FolderReport::Failed(why)
            if why.starts_with(&strings::folder_unreadable(&repos, ""))),
        "{:?}",
        model.folder_report(&repos)
    );
}

#[test]
fn a_bad_state_file_is_kept_aside_and_reported() {
    let scratch = scratch();
    let file = state_file(scratch.path());
    write(scratch.path(), "config/recent.json", "not json");
    let mut model = start(scratch.path());
    assert_eq!(model.screen(), Screen::Welcome);
    let kept = file.path().with_file_name("recent.json.bad");
    assert_eq!(fs::read_to_string(&kept).expect("kept"), "not json");
    assert_eq!(model.notices().len(), 1);
    let notice = &model.notices()[0];
    assert!(notice.contains(&kept.display().to_string()), "{notice}");
    assert!(notice.starts_with(strings::STATE_SET_ASIDE()), "{notice}");
    model.dismiss_notice(0);
    assert!(model.notices().is_empty());
}

/// A file where the state's folder should be: reading fails and nothing can be renamed. Windows calls this path
/// "not found" instead.
#[cfg(unix)]
#[test]
fn a_state_file_that_cannot_be_loaded_is_reported() {
    let scratch = scratch();
    write(scratch.path(), "config", "in the way");
    let model = start(scratch.path());
    assert_eq!(model.screen(), Screen::Welcome);
    let notice = &model.notices()[0];
    assert!(notice.starts_with(strings::STATE_NOT_LOADED()), "{notice}");
}

#[test]
fn a_folder_that_is_not_a_repository_but_holds_some_is_added_as_a_repos_folder() {
    let scratch = scratch();
    let repos = scratch.path().join("repos");
    project(&repos, "alpha");
    project(&repos, "beta");
    let empty = scratch.path().join("empty");
    fs::create_dir(&empty).expect("a folder");
    let mut model = start(scratch.path());

    // Neither a repository nor a holder of them: the message stays the one of `open`.
    assert_eq!(
        model.open_or_add_folder(&empty),
        Err(strings::not_a_repository(&empty))
    );
    assert!(saved_folders(scratch.path()).is_empty());

    model.open_or_add_folder(&repos).expect("added");
    settle(&mut model);
    assert_eq!(model.screen(), Screen::Welcome);
    assert_eq!(saved_folders(scratch.path()), std::slice::from_ref(&repos));
    assert_eq!(model.notices(), [strings::folder_added(&repos)]);
    let FolderReport::Read { .. } = model.folder_report(&repos) else {
        panic!("the folder was not read");
    };
    assert_eq!(model.welcome().folders[0].repos.len(), 2);
}

fn saved_folders(dir: &Path) -> Vec<PathBuf> {
    saved(dir).repos_folders().to_vec()
}

#[test]
fn a_failed_save_is_reported_and_made_again_with_the_next_change() {
    let scratch = scratch();
    let alpha = project(scratch.path(), "alpha");
    let mut model = start(scratch.path());
    write(scratch.path(), "config", "in the way");
    open(&mut model, &alpha);
    assert_eq!(model.screen(), Screen::Workspace);
    assert_eq!(model.notices().len(), 1);
    let notice = &model.notices()[0];
    assert!(notice.starts_with(strings::STATE_NOT_SAVED()), "{notice}");

    fs::remove_file(scratch.path().join("config")).expect("out of the way");
    model.add_repos_folder(scratch.path().to_path_buf());
    let state = saved(scratch.path());
    assert_eq!(state.open_workspaces(), [alpha]);
}

#[test]
fn with_no_config_folder_it_says_that_nothing_will_be_remembered() {
    let model = Model::load(git_cli(), None);
    assert_eq!(model.notices(), [strings::NO_CONFIG_FOLDER()]);
}

#[test]
fn a_known_repository_that_lost_its_git_folder_does_not_open_its_parent() {
    let scratch = scratch();
    let parent = project(scratch.path(), "parent");
    let child = project(&parent, "child");
    let mut model = start(scratch.path());
    model.open_known(&child).expect("opens while it is there");
    settle(&mut model);
    model.close(&child);
    fs::remove_dir_all(child.join(".git")).expect("the .git folder");
    let before = saved(scratch.path());

    assert_eq!(
        model.open_known(&child),
        Err(strings::repository_missing(&child))
    );
    assert_eq!(model.workspaces().count(), 0);
    assert_eq!(model.state(), &before);
    assert_eq!(saved(scratch.path()), before);
}

#[test]
fn a_known_repository_that_cannot_be_checked_says_why() {
    let scratch = scratch();
    let root = project(scratch.path(), "project");
    let missing = scratch.path().join("no-git");
    let git: SharedGit = Arc::new(GitCli::with_program(&missing));
    let mut model = Model::load(git, Some(state_file(scratch.path())));

    let why = model.open_known(&root).expect_err("no git");
    assert!(
        why.starts_with(&strings::repository_unverified(&root, "")),
        "{why}"
    );
    assert_eq!(model.workspaces().count(), 0);
}

/// Runs the queued jobs without applying their answers.
fn answers(model: &mut Model) -> Vec<Outcome> {
    model.take_jobs().into_iter().map(Job::run).collect()
}

#[test]
fn a_new_listing_of_a_repos_folder_replaces_its_old_error() {
    let scratch = scratch();
    let repos = scratch.path().join("repos");
    let mut model = start(scratch.path());
    model.add_repos_folder(repos.clone());
    let failed = answers(&mut model);
    project(&repos, "listed");
    model.remove_repos_folder(&repos);
    model.add_repos_folder(repos.clone());
    let read = answers(&mut model);

    for outcome in failed.into_iter().chain(read) {
        model.apply(outcome);
    }
    assert!(
        matches!(
            model.folder_report(&repos),
            FolderReport::Read { broken: [] }
        ),
        "{:?}",
        model.folder_report(&repos)
    );
}

#[test]
fn a_new_error_of_a_repos_folder_replaces_its_old_listing() {
    let scratch = scratch();
    let repos = scratch.path().join("repos");
    project(&repos, "listed");
    let mut model = start(scratch.path());
    model.add_repos_folder(repos.clone());
    let read = answers(&mut model);
    fs::remove_dir_all(&repos).expect("gone");
    model.remove_repos_folder(&repos);
    model.add_repos_folder(repos.clone());
    let failed = answers(&mut model);

    for outcome in read.into_iter().chain(failed) {
        model.apply(outcome);
    }
    assert!(model.welcome().folders[0].repos.is_empty());
}

const LOG: &str = "# Log\n\n## Current state\n\n| Item | Value |\n|---|---|\n| **Phase / task** | T5 band |\n| **Next step** | Read the card |\n\n## Other\n";
const QUESTIONS: &str =
    "## Q-1\n\n- Status: open\n- Question: Which?\n- Recommendation: This one\n";

/// A workflow repository with a log, a questions file and a pending file.
fn flow(parent: &Path) -> PathBuf {
    let root = repo(parent, "flow");
    write(&root, ".claude/gw.json", "{}\n");
    write(&root, "docs/handoff.md", LOG);
    write(&root, "docs/questions.md", QUESTIONS);
    write(&root, "docs/records/pending.md", "- one\n- two\n");
    root_of(&root)
}

#[test]
fn a_scan_reads_the_workflow_card_of_a_workflow_workspace() {
    let dir = scratch();
    let root = flow(dir.path());
    let mut model = start(dir.path());
    open(&mut model, &root);
    let card = model
        .active()
        .and_then(|one| one.card.as_ref())
        .expect("a card");
    assert_eq!(card.task.as_deref(), Some("T5 band"));
    assert_eq!(card.next_step.as_deref(), Some("Read the card"));
    assert_eq!(card.open_questions.len(), 1);
    assert_eq!(card.pending, Some(2));
}

#[test]
fn a_workspace_without_workflow_settings_has_no_card() {
    let dir = scratch();
    let root = project(dir.path(), "plain");
    write(&root, "docs/handoff.md", LOG);
    let mut model = start(dir.path());
    open(&mut model, &root);
    assert!(model.active().expect("active").card.is_none());
}

#[test]
fn a_refresh_reads_the_card_again() {
    let dir = scratch();
    let root = flow(dir.path());
    let mut model = start(dir.path());
    open(&mut model, &root);
    write(&root, "docs/records/pending.md", "- one\n");
    write(&root, "docs/handoff.md", &LOG.replace("T5 band", "T6"));
    model.refresh();
    settle(&mut model);
    let card = model
        .active()
        .and_then(|one| one.card.as_ref())
        .expect("card");
    assert_eq!(card.pending, Some(1));
    assert_eq!(card.task.as_deref(), Some("T6"));
}

#[test]
fn the_band_is_folded_by_default_and_open_or_folded_per_workspace() {
    let dir = scratch();
    let first = flow(dir.path());
    let second = project(dir.path(), "second");
    let mut model = start(dir.path());
    open(&mut model, &first);
    open(&mut model, &second);
    model.activate_next();
    assert!(model.workspaces().all(|one| !one.band_open));
    let active = model.active().expect("active").root.clone();
    model.toggle_band();
    assert!(model.active().expect("active").band_open);
    assert_eq!(
        model.workspaces().filter(|one| one.band_open).count(),
        1,
        "only the active workspace"
    );
    model.activate_next();
    assert!(!model.active().expect("active").band_open);
    model.activate_next();
    assert_eq!(model.active().expect("active").root, active);
    assert!(model.active().expect("active").band_open);
    model.toggle_band();
    assert!(!model.active().expect("active").band_open);
}

// Answering a question (T37).

fn questions_text(root: &Path) -> String {
    fs::read_to_string(root.join("docs/questions.md")).expect("the questions file")
}

const TWO_QUESTIONS: &str =
    "## Q-1\n\n- Status: open\n- Question: Which?\n\n## Q-2\n\n- Status: open\n- Question: Why?\n";

/// A committed workflow repository called `name` with two open questions.
fn asking(parent: &Path, name: &str) -> PathBuf {
    let root = repo(parent, name);
    write(&root, ".claude/gw.json", "{}\n");
    write(&root, "docs/handoff.md", LOG);
    write(&root, "docs/questions.md", TWO_QUESTIONS);
    commit(&root, "questions");
    root_of(&root)
}

fn open_ids(model: &Model, root: &Path) -> Vec<String> {
    let one = model.workspaces().find(|one| one.root == root);
    let card = one.and_then(|one| one.card.as_ref()).expect("a card");
    card.open_questions.iter().map(|q| q.id.clone()).collect()
}

fn answering(model: &Model, root: &Path, number: u64) -> bool {
    let one = model.workspaces().find(|one| one.root == root);
    one.expect("open").is_answering(number)
}

fn apply_all(model: &mut Model, outcomes: Vec<Outcome>) {
    for outcome in outcomes {
        model.apply(outcome);
    }
}

#[test]
fn an_answer_is_written_by_a_job_and_the_card_is_read_again() {
    let dir = scratch();
    let root = asking(dir.path(), "flow");
    let mut model = start(dir.path());
    open(&mut model, &root);
    model.activate_row(Path::new("readme.txt"));
    model.toggle_band();
    let before = (rows(&model), lines(&model));
    let head = git(&root, &["rev-parse", "HEAD"]);

    model.answer(&root, 1, "ok");
    assert!(answering(&model, &root, 1));
    assert!(!answering(&model, &root, 2));
    assert_eq!(questions_text(&root), TWO_QUESTIONS, "only the job writes");
    let written = answers(&mut model);
    assert_eq!(written.len(), 1);
    apply_all(&mut model, written);
    assert!(answering(&model, &root, 1), "until the card is read again");
    settle(&mut model);

    assert!(!answering(&model, &root, 1));
    assert_eq!(open_ids(&model, &root), ["Q-2"]);
    let text = questions_text(&root).replace("\r\n", "\n");
    assert!(
        text.contains("- Status: answered\n- Question: Which?\n- Answer: ok\n- Answered: "),
        "{text}"
    );
    assert!(model.notices().is_empty(), "{:?}", model.notices());
    assert_eq!((rows(&model), lines(&model)), before);
    assert!(model.active().expect("active").band_open);
    // Left modified, not committed (Q-134).
    assert_eq!(git(&root, &["rev-parse", "HEAD"]), head);
    let status = git(&root, &["status", "--porcelain"]);
    assert_eq!(status.trim(), "M docs/questions.md");
}

#[test]
fn a_refused_answer_is_told_with_its_reason_and_the_card_is_read_again() {
    let dir = scratch();
    let root = asking(dir.path(), "flow");
    let mut model = start(dir.path());
    open(&mut model, &root);
    let changed = TWO_QUESTIONS.replacen("Status: open", "Status: answered", 1);
    write(&root, "docs/questions.md", &changed);

    model.answer(&root, 1, "ok");
    settle(&mut model);

    assert_eq!(
        model.notices(),
        ["Q-1 of flow was not answered: Q-1 is already answered."]
    );
    assert_eq!(open_ids(&model, &root), ["Q-2"]);
    assert!(!answering(&model, &root, 1));
    assert_eq!(questions_text(&root), changed);
}

#[test]
fn an_empty_answer_is_refused_with_its_reason() {
    let dir = scratch();
    let root = asking(dir.path(), "flow");
    let mut model = start(dir.path());
    open(&mut model, &root);
    model.answer(&root, 2, "  ,; ");
    settle(&mut model);
    assert_eq!(
        model.notices(),
        ["Q-2 of flow was not answered: the answer is empty."]
    );
    assert!(!answering(&model, &root, 2));
    assert_eq!(questions_text(&root), TWO_QUESTIONS);
}

#[test]
fn a_question_being_written_takes_no_second_answer() {
    let dir = scratch();
    let root = asking(dir.path(), "flow");
    let mut model = start(dir.path());
    open(&mut model, &root);
    model.answer(&root, 1, "first");
    model.answer(&root, 1, "second");
    assert_eq!(answers(&mut model).len(), 1);
}

#[test]
fn a_write_that_ends_after_a_switch_applies_to_its_own_workspace() {
    let dir = scratch();
    let first = asking(dir.path(), "first");
    let second = asking(dir.path(), "second");
    let mut model = start(dir.path());
    open(&mut model, &first);
    open(&mut model, &second);
    model.switch(&first);
    model.answer(&first, 1, "ok");
    model.switch(&second);
    assert!(!answering(&model, &second, 1));
    settle(&mut model);
    assert_eq!(open_ids(&model, &first), ["Q-2"]);
    assert_eq!(open_ids(&model, &second), ["Q-1", "Q-2"]);
    assert!(!answering(&model, &first, 1));
    assert_eq!(questions_text(&second), TWO_QUESTIONS);
}

#[test]
fn a_scan_that_read_the_card_before_the_write_does_not_bring_it_back() {
    let dir = scratch();
    let root = asking(dir.path(), "flow");
    let mut model = start(dir.path());
    open(&mut model, &root);
    model.refresh();
    // The scan has read the file, but its answer comes late.
    let scanned = answers(&mut model);
    model.answer(&root, 1, "ok");
    let written = answers(&mut model);
    apply_all(&mut model, written);
    apply_all(&mut model, scanned);
    assert!(answering(&model, &root, 1), "that card is older");
    settle(&mut model);
    assert_eq!(open_ids(&model, &root), ["Q-2"]);
    assert!(!answering(&model, &root, 1));
}

#[test]
fn of_two_answers_the_card_read_last_stays() {
    let dir = scratch();
    let root = asking(dir.path(), "flow");
    let mut model = start(dir.path());
    open(&mut model, &root);
    model.answer(&root, 1, "ok");
    let first = answers(&mut model);
    apply_all(&mut model, first);
    // The card read after the first write only, answering late.
    let early = answers(&mut model);
    model.answer(&root, 2, "ok");
    let second = answers(&mut model);
    apply_all(&mut model, second);
    settle(&mut model);
    apply_all(&mut model, early);
    assert!(open_ids(&model, &root).is_empty());
    assert!(!answering(&model, &root, 1) && !answering(&model, &root, 2));
}

#[test]
fn a_reading_that_fails_after_a_write_leaves_no_question_waiting() {
    let dir = scratch();
    let root = asking(dir.path(), "flow");
    let mut model = start(dir.path());
    open(&mut model, &root);
    model.answer(&root, 1, "ok");
    let written = answers(&mut model);
    apply_all(&mut model, written);
    // This scan takes over from the reading of the card, and finds no folder.
    model.refresh();
    fs::remove_dir_all(&root).expect("gone");
    settle(&mut model);
    assert!(!answering(&model, &root, 1));
}

#[test]
fn a_refusal_that_ends_after_its_workspace_closed_is_still_told() {
    let dir = scratch();
    let root = asking(dir.path(), "flow");
    let mut model = start(dir.path());
    open(&mut model, &root);
    model.answer(&root, 9, "ok");
    model.close(&root);
    settle(&mut model);
    assert_eq!(
        model.notices(),
        ["Q-9 of flow was not answered: Q-9 does not exist."]
    );
}
