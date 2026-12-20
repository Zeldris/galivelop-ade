//! The Pull requests view, list part (T12 B3a), headless, against a fake `gh`: this binary run again. `FAKE_OPEN`,
//! `FAKE_CLOSED`, `FAKE_MERGED` and `FAKE_HEAD` are what `pr list` prints for `--state open`, `closed`, `merged` and
//! `--head`; `FAKE_EXIT` and `FAKE_ERR` make every call fail.

#[allow(dead_code)]
mod harness;

use std::cell::RefCell;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{self, Command};
use std::rc::Rc;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant, SystemTime};

use freya::prelude::*;
use freya_testing::prelude::*;
use gvade::github::Key;
use gvade::github_pulls::{PullsModel, PullsShown, browser_url, ordered, pull_page};
use gvade::model::Model;
use gvade::sessions::TrustGate;
use gvade::strings;
use gvade::views::git_actions::GitMenu;
use gvade::views::workspace::Workspace;
use gvade_core::git::GitCli;
use gvade_core::github::Gh;
use gvade_core::state::StateFile;
use gvade_core::trust::{GitGate, TrustStore};

const AUTH: &str = r#"{"hosts":{"github.com":[{"state":"success","active":true,"login":"ana","tokenSource":"keyring"}]}}"#;

fn fake(mode: &str) {
    let var = |name: &str| env::var(name).unwrap_or_default();
    assert_eq!(mode, "gh");
    let joined = env::args().skip(1).collect::<Vec<_>>().join(" ");
    let code: i32 = var("FAKE_EXIT").parse().unwrap_or(0);
    if code != 0 {
        eprint!("{}", var("FAKE_ERR"));
        process::exit(code);
    }
    let out = if joined.starts_with("auth status") {
        AUTH.to_owned()
    } else if joined.starts_with("pr view") {
        let number = env::args().nth(3).unwrap_or_default();
        var(&format!("FAKE_VIEW_{number}"))
    } else if joined.starts_with("pr list") {
        if joined.contains("--head") {
            var("FAKE_HEAD")
        } else if joined.contains("--state open") {
            var("FAKE_OPEN")
        } else if joined.contains("--state closed") {
            var("FAKE_CLOSED")
        } else {
            var("FAKE_MERGED")
        }
    } else if joined.contains("/check-runs") {
        r#"{"total_count":0,"check_runs":[]}"#.to_owned()
    } else {
        r#"{"statuses":[]}"#.to_owned()
    };
    print!("{out}");
}

fn git(root: &Path, args: &[&str]) {
    let out = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}");
}

fn scratch() -> &'static Path {
    static DIR: OnceLock<tempfile::TempDir> = OnceLock::new();
    DIR.get_or_init(|| tempfile::tempdir().unwrap()).path()
}

/// A repo on `main` whose `origin` is on github.com and whose upstream is `origin/main`.
fn repo(name: &str) -> PathBuf {
    let root = scratch().join(name);
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    git(&root, &["init", "-q", "-b", "main"]);
    git(&root, &["commit", "-q", "--allow-empty", "-m", "first"]);
    git(
        &root,
        &["remote", "add", "origin", "https://github.com/me/app.git"],
    );
    git(&root, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    git(&root, &["branch", "-q", "--set-upstream-to=origin/main"]);
    root.canonicalize().unwrap()
}

fn pull(number: u64, title: &str, head: &str, state: &str, draft: bool, review: &str) -> String {
    let run = |conclusion: &str| {
        format!(
            r#"{{"__typename":"CheckRun","name":"c","status":"COMPLETED","conclusion":"{conclusion}"}}"#
        )
    };
    format!(
        r#"{{"number":{number},"title":"{title}","author":{{"login":"ana"}},"headRefName":"{head}","baseRefName":"trunk","isDraft":{draft},"state":"{state}","reviewDecision":"{review}","updatedAt":"2026-12-01T10:00:00Z","headRepository":{{"name":"app"}},"headRepositoryOwner":{{"login":"me"}},"statusCheckRollup":[{},{}]}}"#,
        run("SUCCESS"),
        run("SUCCESS")
    )
}

fn list(pulls: &[String]) -> String {
    format!("[{}]", pulls.join(","))
}

/// The branch `main` has open pull request 7; 3 is another one, listed before it.
fn gh() -> Gh {
    let mine = pull(7, "mine", "main", "OPEN", false, "");
    let other = pull(3, "other", "feat", "OPEN", true, "APPROVED");
    Gh::with_program(env::current_exe().unwrap())
        .with_env("GVADE_FAKE_CHILD", "gh")
        .with_env("FAKE_OPEN", list(&[other, mine.clone()]))
        .with_env("FAKE_HEAD", list(&[mine]))
        .with_env(
            "FAKE_CLOSED",
            list(&[pull(5, "dropped", "old", "CLOSED", false, "")]),
        )
        .with_env(
            "FAKE_MERGED",
            list(&[pull(
                6,
                "shipped",
                "done",
                "MERGED",
                false,
                "CHANGES_REQUESTED",
            )]),
        )
}

/// What `pr view <number>` prints: a description with Markdown that must stay literal, two checks, a commit, a
/// file and the mergeable state.
fn view_of(number: u64, title: &str, mergeable: &str) -> String {
    format!(
        r#"{{"number":{number},"title":"{title}","author":{{"login":"ana"}},"headRefName":"main","baseRefName":"trunk","isDraft":false,"state":"OPEN","reviewDecision":"","updatedAt":"2026-12-01T10:00:00Z","headRepository":{{"name":"app"}},"headRepositoryOwner":{{"login":"me"}},"url":"https://github.com/me/app/pull/{number}","body":"Does **bold** things\n- and `code`","mergeable":"{mergeable}","statusCheckRollup":[{{"__typename":"CheckRun","name":"build","status":"COMPLETED","conclusion":"SUCCESS","startedAt":"2026-12-01T10:00:00Z","completedAt":"2026-12-01T10:02:05Z"}},{{"__typename":"CheckRun","name":"lint","status":"COMPLETED","conclusion":"FAILURE","startedAt":"2026-12-01T10:00:00Z","completedAt":"2026-12-01T10:00:09Z"}}],"commits":[{{"oid":"abcdef0123456789","messageHeadline":"first change"}}],"files":[{{"path":"src/lib.rs","additions":3,"deletions":1}}]}}"#
    )
}

fn gh_with_views() -> Gh {
    gh().with_env("FAKE_VIEW_7", view_of(7, "mine", "CONFLICTING"))
        .with_env("FAKE_VIEW_3", view_of(3, "other", "MERGEABLE"))
}

#[derive(Clone, Default)]
struct Seen {
    model: Rc<RefCell<Option<State<Model>>>>,
}

/// The workspace screen over a model with `gh` set, and the Git menu the app lays over it.
struct Shell {
    state_file: StateFile,
    store: Arc<TrustStore>,
    gh: Gh,
    seen: Seen,
}

impl PartialEq for Shell {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Component for Shell {
    fn render(&self) -> impl IntoElement {
        let git: gvade::model::SharedGit = Arc::new(GitCli::default());
        let mut model = gvade::use_model(&git, Some(&self.state_file));
        let (seen, gh, store) = (self.seen.clone(), self.gh.clone(), self.store.clone());
        use_hook(move || {
            *seen.model.borrow_mut() = Some(model);
            model.write().set_gh(gh);
            model.write().set_trust(TrustGate::Store(store));
        });
        let tree_width = use_state(|| 280.);
        let tree_hidden = use_state(|| false);
        let menu = model
            .read()
            .active()
            .is_some_and(|open| open.actions.git_menu_open);
        rect()
            .expanded()
            .child(Workspace {
                tree_width,
                tree_hidden,
            })
            .maybe_child(menu.then_some(GitMenu))
    }
}

struct Window {
    runner: TestingRunner,
    model: State<Model>,
}

fn start(name: &str, width: f32, gh: Gh) -> Window {
    start_trusting(name, width, gh, true)
}

fn start_trusting(name: &str, width: f32, gh: Gh, trusted: bool) -> Window {
    let root = repo(name);
    let state_file = StateFile::at(scratch().join(format!("{name}-config")).join("recent.json"));
    let mut seeded = Model::load(Arc::new(GitCli::default()), Some(state_file.clone()));
    seeded.open(&root).expect("opens");
    let seen = Seen::default();
    let home = scratch().join(format!("{name}-home"));
    fs::create_dir_all(&home).unwrap();
    let store = Arc::new(
        TrustStore::at(scratch().join(format!("{name}-config")).join("trust.json")).with_home(home),
    );
    if trusted && let GitGate::Ask(shown) = store.git_gate(&root).expect("the gate") {
        store.record(&shown).expect("records");
    }
    let shell = Shell {
        state_file,
        store,
        gh,
        seen: seen.clone(),
    };
    let app = move || {
        Shell {
            state_file: shell.state_file.clone(),
            store: shell.store.clone(),
            gh: shell.gh.clone(),
            seen: shell.seen.clone(),
        }
        .into_element()
    };
    let (mut runner, ()) = TestingRunner::new(app, (width, 800.).into(), |_| {}, 1.);
    runner.sync_and_update();
    runner.sync_and_update();
    let model = seen.model.borrow_mut().take().expect("the model");
    Window { runner, model }
}

impl Window {
    fn labels(&self, text: &str) -> usize {
        self.runner
            .find_many(|_, element| {
                Label::try_downcast(element)
                    .filter(|label| label.text == text)
                    .map(|_| ())
            })
            .len()
    }

    fn has_text_with(&self, part: &str) -> bool {
        !self
            .runner
            .find_many(|_, element| {
                Label::try_downcast(element)
                    .filter(|label| label.text.contains(part))
                    .map(|_| ())
            })
            .is_empty()
    }

    /// The top of the first label that reads `text`.
    fn top_of(&self, text: &str) -> Option<f32> {
        self.runner
            .find_many(|node, element| {
                Label::try_downcast(element)
                    .filter(|label| label.text == text)
                    .map(|_| node.layout().area.min_y())
            })
            .first()
            .copied()
    }

    fn named(&self, name: &str) -> Option<(f64, f64)> {
        let found = self.runner.find_many(|node, element| {
            (element.accessibility().builder.label() == Some(name)).then(|| {
                let area = node.layout().area;
                (
                    f64::from((area.min_x() + area.max_x()) / 2.),
                    f64::from((area.min_y() + area.max_y()) / 2.),
                )
            })
        });
        assert!(found.len() <= 1, "{name:?}: {found:?}");
        found.first().copied()
    }

    /// Runs the interface until `done` holds, for at most ten seconds.
    fn until(&mut self, what: &str, done: impl Fn(&Window) -> bool) {
        let started = Instant::now();
        while !done(self) {
            assert!(
                started.elapsed() < Duration::from_secs(10),
                "timed out waiting for {what}"
            );
            self.runner.poll_n(Duration::from_millis(5), 1);
        }
        self.runner.sync_and_update();
    }

    fn wait(&mut self, text: &str) {
        self.until(text, |window| window.labels(text) > 0);
    }

    fn settle(&mut self) {
        self.runner
            .poll(Duration::from_millis(5), Duration::from_millis(100));
        self.runner.sync_and_update();
    }

    /// Clicks the button named `name`, or the one whose text is `name`.
    fn click(&mut self, name: &str) {
        let at = self
            .named(name)
            .or_else(|| self.named_by_text(name))
            .unwrap_or_else(|| panic!("no button {name:?}"));
        self.runner.move_cursor(at);
        self.runner.click_cursor(at);
        self.settle();
    }

    fn named_by_text(&self, text: &str) -> Option<(f64, f64)> {
        self.runner
            .find_many(|node, element| {
                Label::try_downcast(element)
                    .filter(|label| label.text == text)
                    .map(|_| {
                        let area = node.layout().area;
                        (
                            f64::from((area.min_x() + area.max_x()) / 2.),
                            f64::from((area.min_y() + area.max_y()) / 2.),
                        )
                    })
            })
            .first()
            .copied()
    }

    /// Waits for the first GitHub read, then shows the view.
    fn open_view(&mut self) {
        self.until("the first GitHub read", |window| {
            window
                .model
                .peek()
                .github()
                .is_some_and(|github| github.pulls.data.is_some())
        });
        self.model.write().open_pulls_view();
        // The header's "PR #n" opens it with the branch's pull request selected (tested apart): these tests
        // look at the list alone.
        self.model.write().select_pull(None);
        self.settle();
    }
}

fn the_list_shows_every_field_of_a_row() {
    let mut window = start("fields", 1280., gh());
    window.open_view();
    window.wait("#3");
    for text in [
        "other",
        "by ana",
        "feat \u{2192} trunk",
        strings::PULLS_DRAFT(),
        "open",
        "\u{2713} 2 passing",
        "\u{2713} approved",
    ] {
        assert!(window.labels(text) >= 1, "no label {text:?}");
    }
    assert!(
        window.labels(strings::PULLS_BROWSER()) >= 2,
        "a button per row"
    );
    // Only one row is a draft, and its mark is a word.
    assert_eq!(window.labels(strings::PULLS_DRAFT()), 1);
}

fn the_branchs_pull_request_is_first_and_marked() {
    let mut window = start("first", 1280., gh());
    window.open_view();
    window.wait("#7");
    let (mine, other) = (window.top_of("#7").unwrap(), window.top_of("#3").unwrap());
    assert!(mine < other, "#7 at {mine}, #3 at {other}");
    assert_eq!(window.labels(strings::PULLS_CURRENT()), 1);
    let mark = window.top_of(strings::PULLS_CURRENT()).unwrap();
    assert!((mark - mine).abs() < 4., "the mark is on the row of #7");
    // The pure order, too: the branch's one leads even when the list does not hold it.
    let model = window.model.peek();
    let github = model.github().unwrap();
    let branch = github.branch_pull.data.as_ref().unwrap().as_ref().unwrap();
    let rows = ordered(github.pulls.data.as_deref().unwrap(), Some(branch));
    assert_eq!(
        rows.iter().map(|pull| pull.number).collect::<Vec<_>>(),
        [7, 3]
    );
    assert_eq!(ordered(&rows[1..], Some(branch))[0].number, 7);
}

fn the_switch_reads_the_closed_list_and_shows_its_rows() {
    let mut window = start("switch", 1280., gh());
    window.open_view();
    window.wait("#3");
    assert_eq!(window.labels("#5"), 0);
    window.click(&format!("{} (shown)", strings::PULLS_OPEN_NAME()));
    window.click(strings::PULLS_CLOSED_NAME());
    window.wait("#5");
    window.wait("#6");
    assert_eq!(window.labels("#3"), 0, "the open ones are not listed");
    assert!(window.labels("merged") == 1 && window.labels("closed") == 1);
    assert!(window.labels("\u{2717} changes requested") == 1);
    assert_eq!(window.labels(strings::PULLS_CURRENT()), 0);
    window.click(strings::PULLS_OPEN_NAME());
    window.wait("#3");
}

fn a_failed_closed_read_keeps_the_last_list_with_its_reason() {
    let mut window = start("closed-failed", 1280., gh());
    window.open_view();
    window.click(strings::PULLS_CLOSED_NAME());
    window.wait("#5");
    window
        .model
        .write()
        .set_gh(gh().with_env("FAKE_EXIT", "1").with_env("FAKE_ERR", "boom"));
    window.click(strings::PULLS_REFRESH_NAME());
    window.until("the reason", |window| window.has_text_with("boom"));
    assert_eq!(window.labels("#5"), 1, "the last list stays");
    assert_eq!(window.labels("#6"), 1);
    let model = window.model.peek();
    let closed = &model.pulls().unwrap().closed;
    assert_eq!(closed.data.as_ref().unwrap().len(), 2);
    assert!(closed.error.as_deref().unwrap().contains("boom"));
    assert!(closed.at.is_some());
}

fn a_failed_open_read_keeps_the_last_list_with_its_reason() {
    let mut window = start("open-failed", 1280., gh());
    window.open_view();
    window.wait("#3");
    window
        .model
        .write()
        .set_gh(gh().with_env("FAKE_EXIT", "1").with_env("FAKE_ERR", "blip"));
    window.click(strings::PULLS_REFRESH_NAME());
    window.until("the reason", |window| window.has_text_with("blip"));
    assert_eq!(window.labels("#3"), 1);
    assert_eq!(window.labels("#7"), 1);
}

fn key(branch: &str) -> Key {
    Key {
        branch: Some(branch.into()),
        upstream: None,
    }
}

fn an_answer_for_another_branch_or_ticket_is_dropped() {
    let root = Path::new("/w");
    let mut pulls = PullsModel::default();
    pulls.set_shown(root, PullsShown::Closed);
    pulls.set_open(root, true);
    let one = pulls.begin(root, key("a"), None).unwrap();
    assert!(
        pulls.begin(root, key("a"), None).is_none(),
        "one read at a time"
    );
    // The branch changed meanwhile: the answer is dropped, and another read follows for the new one.
    let again = pulls.finish(
        root,
        one.ticket,
        Ok(Vec::new()),
        Some(&key("b")),
        SystemTime::now(),
    );
    assert!(again, "a read of the current branch follows");
    assert!(pulls.of(root).unwrap().closed.data.is_none(), "dropped");
    assert!(!pulls.of(root).unwrap().reading());
    // A read replaced by another one for another branch: the old ticket's answer is not taken.
    let first = pulls.begin(root, key("a"), None).unwrap();
    let second = pulls.begin(root, key("b"), None).unwrap();
    assert!(!pulls.finish(
        root,
        first.ticket,
        Ok(Vec::new()),
        Some(&key("b")),
        SystemTime::now()
    ));
    assert!(pulls.of(root).unwrap().closed.data.is_none());
    assert!(
        pulls.of(root).unwrap().reading(),
        "the second is still on its way"
    );
    pulls.finish(
        root,
        second.ticket,
        Ok(Vec::new()),
        Some(&key("b")),
        SystemTime::now(),
    );
    assert!(pulls.of(root).unwrap().closed.data.is_some());
    // No active workspace: nothing follows.
    let third = pulls.begin(root, key("b"), None).unwrap();
    assert!(!pulls.finish(root, third.ticket, Ok(Vec::new()), None, SystemTime::now()));
}

fn a_stale_closed_answer_does_not_reach_the_model() {
    let root = repo("stale");
    let mut model = Model::load(Arc::new(GitCli::default()), None);
    model.set_gh(gh());
    model.open(&root).expect("opens");
    settle(&mut model);
    model.set_pulls_shown(PullsShown::Closed);
    // The read is for `main`; it ends after the checkout moved to another branch.
    let held: Vec<_> = model.take_jobs().into_iter().map(|job| job.run()).collect();
    assert_eq!(held.len(), 1, "the closed read");
    git(&root, &["switch", "-q", "-c", "elsewhere"]);
    model.refresh();
    settle(&mut model);
    for outcome in held {
        model.apply(outcome);
    }
    settle(&mut model);
    let closed = &model.pulls().unwrap().closed;
    assert!(closed.data.is_none(), "dropped: {closed:?}");
    assert!(closed.error.is_none());
}

fn settle(model: &mut Model) {
    while model.has_jobs() {
        for job in model.take_jobs() {
            model.apply(job.run());
        }
    }
}

fn the_header_button_says_pr_number_with_a_branch_pull_and_pull_requests_without() {
    let mut with = start("button-with", 1280., gh());
    with.open_view_wait_only();
    assert_eq!(with.labels("PR #7"), 1);
    assert_eq!(with.labels(strings::PULLS_BUTTON()), 0);
    with.click("PR #7");
    assert!(with.model.peek().pulls().unwrap().open, "it opens the view");
    with.wait("#3");

    let without = gh().with_env("FAKE_HEAD", "[]");
    let mut none = start("button-without", 1280., without);
    none.open_view_wait_only();
    assert_eq!(none.labels(strings::PULLS_BUTTON()), 1);
    assert_eq!(none.labels("PR #7"), 0);
}

impl Window {
    fn open_view_wait_only(&mut self) {
        self.until("the first GitHub read", |window| {
            window
                .model
                .peek()
                .github()
                .is_some_and(|github| github.pulls.data.is_some() && !github.reading())
        });
        self.settle();
    }
}

fn under_1200_the_button_folds_into_the_git_menu_and_the_list_shows_alone() {
    let mut narrow = start("narrow", 1000., gh());
    narrow.open_view_wait_only();
    assert_eq!(narrow.labels("PR #7"), 0, "not in the header");
    assert_eq!(narrow.labels(strings::PUSH()), 0);
    // The CI status stays.
    assert!(narrow.has_text_with("CI"));
    narrow.click(strings::GIT_MENU());
    assert_eq!(narrow.labels("PR #7"), 1, "in the Git menu");
    narrow.click("PR #7");
    assert!(narrow.model.peek().pulls().unwrap().open);
    assert!(
        !narrow.model.peek().active().unwrap().actions.git_menu_open,
        "the menu closes"
    );
    // The button opens the branch's pull request selected: the detail alone, with Back.
    narrow.wait(strings::PULLS_DETAIL_BACK());
    assert_eq!(narrow.labels("#3"), 0, "one pane at a time");
    narrow.click(strings::PULLS_DETAIL_BACK());
    narrow.wait("#3");
    assert_eq!(narrow.labels(strings::PULLS_SELECT()), 0, "the list alone");

    let mut wide = start("wide", 1280., gh());
    wide.open_view();
    wide.wait("#3");
    assert_eq!(
        wide.labels(strings::PULLS_SELECT()),
        1,
        "the detail's place"
    );
}

fn selecting_a_row_shows_the_detail_fields() {
    let mut window = start("detail", 1280., gh_with_views());
    window.open_view();
    window.wait("#3");
    assert_eq!(window.labels(strings::PULLS_SELECT()), 1);
    window.click(&strings::pull_row_name(3));
    window.wait("\u{2713} no conflicts with the base");
    for text in [
        "\u{2713} build: passing, 2m 5s",
        "\u{2717} lint: failing, 9s",
        "abcdef0 first change",
        "src/lib.rs +3 \u{2212}1",
        &strings::pull_checks_title(2),
        &strings::pull_commits_title(1),
        &strings::pull_files_title(1),
    ] {
        assert_eq!(window.labels(text), 1, "no label {text:?}");
    }
    assert_eq!(window.labels(strings::PULLS_SELECT()), 0);
    // Another row: its own conflict state, in words.
    window.click(&strings::pull_row_name(7));
    window.wait("\u{2717} conflicts with the base");
    assert_eq!(window.labels("\u{2713} no conflicts with the base"), 0);
}

fn the_description_is_plain_text() {
    let mut window = start("plain", 1280., gh_with_views());
    window.open_view();
    window.wait("#3");
    window.click(&strings::pull_row_name(3));
    window.wait("Does **bold** things\n- and `code`");
    assert_eq!(window.labels("Does bold things"), 0);
}

fn the_header_button_opens_the_branchs_pull_request_selected() {
    let mut window = start("button-detail", 1280., gh_with_views());
    window.open_view_wait_only();
    window.click("PR #7");
    window.wait("\u{2717} conflicts with the base");
    assert_eq!(window.model.peek().pulls().unwrap().selected, Some(7));
    assert_eq!(
        window.labels(strings::PULLS_DETAIL_BACK()),
        0,
        "wide: both panes"
    );
    assert_eq!(window.labels("#3"), 1, "the list stays beside it");
}

fn narrow_shows_the_detail_with_back_and_wide_both_panes() {
    let mut narrow = start("detail-narrow", 1000., gh_with_views());
    narrow.open_view();
    narrow.wait("#3");
    narrow.click(&strings::pull_row_name(3));
    narrow.wait("\u{2713} no conflicts with the base");
    assert_eq!(narrow.labels(strings::PULLS_DETAIL_BACK()), 1);
    assert_eq!(narrow.labels("#7"), 0, "the list is replaced");
    narrow.click(strings::PULLS_DETAIL_BACK());
    narrow.wait("#7");
    assert_eq!(narrow.labels(strings::PULLS_DETAIL_BACK()), 0);
    let mut wide = start("detail-wide", 1280., gh_with_views());
    wide.open_view();
    wide.wait("#3");
    wide.click(&strings::pull_row_name(3));
    wide.wait("\u{2713} no conflicts with the base");
    assert_eq!(wide.labels("#7"), 1, "the list stays");
    assert_eq!(wide.labels(strings::PULLS_DETAIL_BACK()), 0);
}

fn a_failed_detail_read_keeps_the_last_detail_with_its_reason() {
    let mut window = start("detail-failed", 1280., gh_with_views());
    window.open_view();
    window.wait("#3");
    window.click(&strings::pull_row_name(3));
    window.wait("\u{2713} no conflicts with the base");
    window
        .model
        .write()
        .set_gh(gh().with_env("FAKE_EXIT", "1").with_env("FAKE_ERR", "blip"));
    window.click(strings::PULLS_REFRESH_NAME());
    window.until("the reason", |window| window.has_text_with("blip"));
    assert_eq!(window.labels("\u{2713} no conflicts with the base"), 1);
    assert!(window.has_text_with("Shown as read at"));
    let model = window.model.peek();
    let read = model.pulls().unwrap().detail().unwrap();
    assert!(read.error.as_deref().unwrap().contains("blip"));
    assert!(read.at.is_some() && read.data.is_some());
}

fn an_answer_for_a_pull_request_no_longer_selected_is_dropped() {
    let root = Path::new("/w");
    let mut pulls = PullsModel::default();
    pulls.set_open(root, true);
    pulls.select(root, Some(3));
    let one = pulls.begin_detail(root, key("a"), None).unwrap();
    assert!(
        pulls.begin_detail(root, key("a"), None).is_none(),
        "one read at a time"
    );
    // Another one was selected meanwhile: the answer is dropped, and a read of the new one follows.
    pulls.select(root, Some(7));
    let again = pulls.finish_detail(
        root,
        one.ticket,
        Err("late".into()),
        Some(&key("a")),
        SystemTime::now(),
    );
    assert!(again, "the selected one is read next");
    assert!(pulls.of(root).unwrap().details.is_empty(), "dropped");
    assert!(!pulls.of(root).unwrap().reading_detail());
    // A replaced read: its old ticket is not taken.
    let first = pulls.begin_detail(root, key("a"), None).unwrap();
    pulls.select(root, Some(8));
    let second = pulls.begin_detail(root, key("a"), None).unwrap();
    assert!(!pulls.finish_detail(
        root,
        first.ticket,
        Err("old".into()),
        Some(&key("a")),
        SystemTime::now()
    ));
    assert!(pulls.of(root).unwrap().details.is_empty());
    assert!(pulls.of(root).unwrap().reading_detail());
    // Another branch meanwhile: dropped as well.
    assert!(pulls.finish_detail(
        root,
        second.ticket,
        Err("branch".into()),
        Some(&key("b")),
        SystemTime::now()
    ));
    assert!(pulls.of(root).unwrap().details.is_empty());
}

fn a_stale_detail_answer_does_not_reach_the_model() {
    let root = repo("stale-detail");
    let mut model = Model::load(Arc::new(GitCli::default()), None);
    model.set_gh(gh_with_views());
    model.open(&root).expect("opens");
    settle(&mut model);
    model.select_pull(Some(3));
    let held: Vec<_> = model.take_jobs().into_iter().map(|job| job.run()).collect();
    assert_eq!(held.len(), 1, "the detail read");
    // Another pull request is selected before the answer comes.
    model.select_pull(Some(7));
    for outcome in held {
        model.apply(outcome);
    }
    settle(&mut model);
    let pulls = model.pulls().unwrap();
    assert!(!pulls.details.contains_key(&3), "dropped");
    assert_eq!(
        pulls
            .details
            .get(&7)
            .and_then(|read| read.data.as_ref())
            .map(|d| d.summary.title.as_str()),
        Some("mine")
    );
}

fn the_browser_opens_only_github_https_addresses() {
    let page = pull_page(
        &gvade_core::github::Repo {
            owner: "me".into(),
            name: "app".into(),
        },
        7,
    );
    assert_eq!(page.as_deref(), Ok("https://github.com/me/app/pull/7"));
    for refused in [
        "http://github.com/me/app/pull/7",
        "https://github.com.evil.example/me",
        "https://evil.example/https://github.com/me",
        "file:///etc/passwd",
        "https://github.com",
        "https://github.com/me/app pull",
        "https://github.com/me\nhttps://evil.example",
        "javascript:alert(1)",
        "",
    ] {
        let why = browser_url(refused).expect_err(refused);
        assert!(why.contains("https://github.com/"), "{refused:?}: {why}");
    }
    assert_eq!(
        browser_url("https://github.com/me/app/pull/7"),
        Ok("https://github.com/me/app/pull/7")
    );
    // A repo name that would leave github.com is refused too.
    let hostile = gvade_core::github::Repo {
        owner: "me/../..".into(),
        name: "a b".into(),
    };
    assert!(pull_page(&hostile, 1).is_err());
}

fn the_pull_requests_button_stays_in_an_untrusted_wide_window() {
    let mut window = start_trusting("untrusted-button", 1280., gh(), false);
    window.wait(strings::TRUST_FIRST());
    assert_eq!(window.labels(strings::PULLS_BUTTON_SHORT()), 1);
    // The branch menu is still in reach: the row fits.
    assert_eq!(
        window.labels(strings::BRANCH_MENU()),
        0,
        "it is named, not a label"
    );
    window.click(strings::PULLS_BUTTON_SHORT());
    assert!(window.model.peek().pulls().is_some_and(|pulls| pulls.open));
}

fn a_closed_read_that_ended_in_the_background_is_read_again_on_return() {
    let a = repo("return-a");
    let b = repo("return-b");
    let mut model = Model::load(Arc::new(GitCli::default()), None);
    model.set_gh(gh_with_views());
    model.open(&a).expect("opens");
    settle(&mut model);
    model.open_pulls_view();
    model.set_pulls_shown(PullsShown::Closed);
    let held: Vec<_> = model.take_jobs().into_iter().map(|job| job.run()).collect();
    // Another workspace is shown while it reads, and its answer comes there.
    model.open(&b).expect("opens");
    settle(&mut model);
    for outcome in held {
        model.apply(outcome);
    }
    settle(&mut model);
    model.activate_previous();
    settle(&mut model);
    let closed = &model.pulls().unwrap().closed;
    assert!(closed.data.is_some(), "read again on return: {closed:?}");
}

fn a_detail_read_that_ended_in_the_background_is_read_again_on_return() {
    let a = repo("return-detail-a");
    let b = repo("return-detail-b");
    let mut model = Model::load(Arc::new(GitCli::default()), None);
    model.set_gh(gh_with_views());
    model.open(&a).expect("opens");
    settle(&mut model);
    model.open_pulls_view();
    settle(&mut model);
    model.select_pull(Some(3));
    let held: Vec<_> = model.take_jobs().into_iter().map(|job| job.run()).collect();
    model.open(&b).expect("opens");
    settle(&mut model);
    for outcome in held {
        model.apply(outcome);
    }
    settle(&mut model);
    model.activate_previous();
    settle(&mut model);
    let pulls = model.pulls().unwrap();
    assert!(
        pulls
            .details
            .get(&3)
            .is_some_and(|read| read.data.is_some()),
        "read again on return: {:?}",
        pulls.details
    );
}

fn main() {
    harness::main(
        fake,
        tests![
            the_list_shows_every_field_of_a_row,
            the_branchs_pull_request_is_first_and_marked,
            the_switch_reads_the_closed_list_and_shows_its_rows,
            a_failed_closed_read_keeps_the_last_list_with_its_reason,
            a_failed_open_read_keeps_the_last_list_with_its_reason,
            an_answer_for_another_branch_or_ticket_is_dropped,
            a_stale_closed_answer_does_not_reach_the_model,
            the_header_button_says_pr_number_with_a_branch_pull_and_pull_requests_without,
            under_1200_the_button_folds_into_the_git_menu_and_the_list_shows_alone,
            the_browser_opens_only_github_https_addresses,
            selecting_a_row_shows_the_detail_fields,
            the_description_is_plain_text,
            the_header_button_opens_the_branchs_pull_request_selected,
            narrow_shows_the_detail_with_back_and_wide_both_panes,
            a_failed_detail_read_keeps_the_last_detail_with_its_reason,
            an_answer_for_a_pull_request_no_longer_selected_is_dropped,
            a_stale_detail_answer_does_not_reach_the_model,
            the_pull_requests_button_stays_in_an_untrusted_wide_window,
            a_closed_read_that_ended_in_the_background_is_read_again_on_return,
            a_detail_read_that_ended_in_the_background_is_read_again_on_return,
        ],
    );
}
