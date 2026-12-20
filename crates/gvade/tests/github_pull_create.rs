//! The create form of the Pull requests view (T12 B4), headless, against a fake `gh`: this binary run again. Every
//! call of `gh` appends its arguments to the file `FAKE_LOG`; `pr create` prints `FAKE_URL` (or fails with
//! `FAKE_CREATE_EXIT` and `FAKE_ERR`), `pr list --head` prints `FAKE_HEAD`. Guards are scratch `bash` hooks (Unix only).

#![cfg_attr(not(unix), allow(unused_imports, dead_code))]

#[allow(dead_code)]
mod harness;

use std::cell::RefCell;
use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{self, Command};
use std::rc::Rc;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use freya::prelude::*;
use freya_testing::prelude::*;
use gvade::github_create::{CreateModel, Done, Field, PrefillState};
use gvade::model::Model;
use gvade::sessions::TrustGate;
use gvade::strings;
use gvade::views::workspace::Workspace;
use gvade_core::git::GitCli;
use gvade_core::github::Gh;
use gvade_core::github::create::{Created, Facts};
use gvade_core::state::StateFile;
use gvade_core::trust::{GitGate, TrustStore};

const AUTH: &str = r#"{"hosts":{"github.com":[{"state":"success","active":true,"login":"ana","tokenSource":"keyring"}]}}"#;
const URL: &str = "https://github.com/me/app/pull/9";

fn fake(mode: &str) {
    let var = |name: &str| env::var(name).unwrap_or_default();
    assert_eq!(mode, "gh");
    let args: Vec<String> = env::args().skip(1).collect();
    if let Ok(log) = env::var("FAKE_LOG") {
        let mut file = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(log)
            .unwrap();
        writeln!(file, "{}", args.join(" ")).unwrap();
    }
    let joined = args.join(" ");
    let list = |name: &str| {
        let text = var(name);
        if text.is_empty() {
            "[]".to_owned()
        } else {
            text
        }
    };
    let out = if joined.starts_with("auth status") {
        AUTH.to_owned()
    } else if joined.starts_with("pr create") {
        let code: i32 = var("FAKE_CREATE_EXIT").parse().unwrap_or(0);
        if code != 0 {
            eprint!("{}", var("FAKE_ERR"));
            process::exit(code);
        }
        format!("{}\n", var("FAKE_URL"))
    } else if joined.starts_with("pr view") {
        var("FAKE_VIEW")
    } else if joined.starts_with("pr list") {
        if joined.contains("--head") {
            list("FAKE_HEAD")
        } else {
            list("FAKE_OPEN")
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

fn git_out(root: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

fn scratch() -> &'static Path {
    static DIR: OnceLock<tempfile::TempDir> = OnceLock::new();
    DIR.get_or_init(|| tempfile::tempdir().unwrap()).path()
}

/// How the repo, its trust and its guard start.
#[derive(Clone)]
struct Setup {
    /// Commits of `feat` on top of `origin/main`.
    commits: usize,
    /// Commits `feat` has that `origin/feat` lacks.
    ahead: usize,
    /// `feat` has `origin/feat` as upstream.
    pushed: bool,
    trusted: bool,
    /// Bash source of a `PreToolUse` hook for `Bash`.
    hook: Option<&'static str>,
    /// `origin` also has `dev`; the base last used here.
    last_base: Option<&'static str>,
}

impl Setup {
    fn new() -> Self {
        Self {
            commits: 1,
            ahead: 0,
            pushed: true,
            trusted: true,
            hook: None,
            last_base: None,
        }
    }
}

/// A repo on `feat`, with `origin` on github.com, `origin/main` its default branch and a pull request template.
fn repo(name: &str, setup: &Setup) -> PathBuf {
    let root = scratch().join(name);
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join(".github")).unwrap();
    git(&root, &["init", "-q", "-b", "main"]);
    fs::write(
        root.join(".github/pull_request_template.md"),
        "Template body",
    )
    .unwrap();
    git(&root, &["add", "."]);
    git(&root, &["commit", "-q", "-m", "first"]);
    git(
        &root,
        &["remote", "add", "origin", "https://github.com/me/app.git"],
    );
    git(&root, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    git(&root, &["update-ref", "refs/remotes/origin/dev", "HEAD"]);
    git(
        &root,
        &[
            "symbolic-ref",
            "refs/remotes/origin/HEAD",
            "refs/remotes/origin/main",
        ],
    );
    git(&root, &["checkout", "-q", "-b", "feat"]);
    for n in 0..setup.commits {
        git(
            &root,
            &[
                "commit",
                "-q",
                "--allow-empty",
                "-m",
                &format!("add thing {n}"),
            ],
        );
    }
    if setup.pushed {
        git(&root, &["update-ref", "refs/remotes/origin/feat", "HEAD"]);
        git(&root, &["branch", "-q", "--set-upstream-to=origin/feat"]);
    }
    for n in 0..setup.ahead {
        git(
            &root,
            &[
                "commit",
                "-q",
                "--allow-empty",
                "-m",
                &format!("unpushed {n}"),
            ],
        );
    }
    if let Some(base) = setup.last_base {
        git(&root, &["config", "--local", "gvade.pullbase", base]);
    }
    if let Some(script) = setup.hook {
        let file = root.join(".claude/hooks/guard.sh");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, format!("cat > /dev/null\n{script}\n")).unwrap();
        let command = format!("bash '{}'", file.display());
        let settings = format!(
            r#"{{"hooks":{{"PreToolUse":[{{"matcher":"Bash","hooks":[{{"type":"command","command":"{command}"}}]}}]}}}}"#
        );
        fs::write(root.join(".claude/settings.json"), settings).unwrap();
    }
    root.canonicalize().unwrap()
}

fn gh(name: &str) -> Gh {
    Gh::with_program(env::current_exe().unwrap())
        .with_env("GVADE_FAKE_CHILD", "gh")
        .with_env("FAKE_URL", URL)
        .with_env("FAKE_LOG", scratch().join(format!("{name}.log")))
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
            .maybe_child(menu.then_some(gvade::views::git_actions::GitMenu))
    }
}

struct Window {
    runner: TestingRunner,
    model: State<Model>,
    root: PathBuf,
    log: PathBuf,
}

fn start(name: &str, setup: &Setup, gh: Gh) -> Window {
    let root = repo(name, setup);
    let state_file = StateFile::at(scratch().join(format!("{name}-config")).join("recent.json"));
    let mut seeded = Model::load(Arc::new(GitCli::default()), Some(state_file.clone()));
    seeded.open(&root).expect("opens");
    let seen = Seen::default();
    let home = scratch().join(format!("{name}-home"));
    fs::create_dir_all(&home).unwrap();
    let store = Arc::new(
        TrustStore::at(scratch().join(format!("{name}-config")).join("trust.json")).with_home(home),
    );
    if setup.trusted
        && let GitGate::Ask(shown) = store.git_gate(&root).expect("the gate")
    {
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
    let (mut runner, ()) = TestingRunner::new(app, (1280., 800.).into(), |_| {}, 1.);
    runner.sync_and_update();
    runner.sync_and_update();
    let model = seen.model.borrow_mut().take().expect("the model");
    let log = scratch().join(format!("{name}.log"));
    let _ = fs::remove_file(&log);
    Window {
        runner,
        model,
        root,
        log,
    }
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

    /// Each call of `gh` that starts with `prefix`, as its arguments.
    fn calls(&self, prefix: &str) -> Vec<String> {
        fs::read_to_string(&self.log)
            .unwrap_or_default()
            .lines()
            .filter(|line| line.starts_with(prefix))
            .map(str::to_owned)
            .collect()
    }

    fn form_title(&self) -> String {
        self.model
            .peek()
            .create_form()
            .map(|f| f.title.clone())
            .unwrap_or_default()
    }

    /// Waits for the git state, opens the form and waits for the prefill and the fields.
    fn open_form(&mut self) {
        self.until("the git state", |w| w.model.peek().create_facts().is_some());
        self.until("the first GitHub read", |w| {
            w.model
                .peek()
                .github()
                .is_some_and(|g| g.pulls.data.is_some())
        });
        self.model.write().open_create_form();
        self.until("the prefill", |w| {
            w.model
                .peek()
                .create_form()
                .is_some_and(|f| f.prefill == PrefillState::Done)
        });
        self.settle();
    }

    /// Focuses the field named `name` and types `text` into it.
    fn type_in(&mut self, name: &str, text: &str) {
        let at = self
            .named(name)
            .unwrap_or_else(|| panic!("no field {name:?}"));
        self.runner.move_cursor(at);
        self.runner.click_cursor(at);
        self.settle();
        self.runner.write_text(text);
        self.settle();
    }
}

fn the_form_is_prefilled_from_the_branch() {
    // One commit: its subject; the template; the default branch.
    let mut window = start("prefill", &Setup::new(), gh("prefill"));
    window.open_form();
    {
        let model = window.model.peek();
        let form = model.create_form().unwrap();
        assert_eq!(
            (form.title.as_str(), form.base.as_str(), form.body.as_str()),
            ("add thing 0", "main", "Template body")
        );
    }
    for name in [
        strings::PULL_FORM_TITLE(),
        strings::PULL_FORM_BODY(),
        strings::PULL_FORM_BASE(),
    ] {
        assert!(window.named(name).is_some(), "no field {name}");
    }
    // Several commits: the branch name. The last base, when `origin` still has it, else the default branch.
    let setup = Setup {
        commits: 2,
        last_base: Some("dev"),
        ..Setup::new()
    };
    let mut window = start("prefill-many", &setup, gh("prefill-many"));
    window.open_form();
    let (title, base) = {
        let model = window.model.peek();
        let form = model.create_form().unwrap();
        (form.title.clone(), form.base.clone())
    };
    assert_eq!((title.as_str(), base.as_str()), ("feat", "dev"));
    let setup = Setup {
        last_base: Some("gone"),
        ..Setup::new()
    };
    let mut window = start("prefill-gone", &setup, gh("prefill-gone"));
    window.open_form();
    assert_eq!(window.model.peek().create_form().unwrap().base, "main");
}

fn each_refusal_is_shown_with_its_reason() {
    let mut window = start("refusals", &Setup::new(), gh("refusals"));
    window.open_form();
    window
        .model
        .write()
        .set_create_field(Field::Base, "feat".into());
    window.settle();
    assert!(window.labels("the branch is the base: choose another base") == 1);
    window
        .model
        .write()
        .set_create_field(Field::Base, "main".into());
    window
        .model
        .write()
        .set_create_field(Field::Title, "  ".into());
    window.settle();
    assert!(window.labels("the title is empty") == 1);
    // Disabled: pressing it starts nothing.
    window.click(strings::PULL_FORM_CREATE_NAME());
    assert!(window.calls("pr create").is_empty());
    // The branch already has an open pull request: known only after asking `gh`.
    window
        .model
        .write()
        .set_create_field(Field::Title, "Mine".into());
    let open = r#"[{"number":11,"title":"x","author":{"login":"ana"},"headRefName":"feat","baseRefName":"main","isDraft":false,"state":"OPEN","reviewDecision":"","updatedAt":"2026-12-01T10:00:00Z","headRepository":{"name":"app"},"headRepositoryOwner":{"login":"me"},"statusCheckRollup":[]}]"#;
    let mut window = start(
        "refusals-open",
        &Setup::new(),
        gh("refusals-open").with_env("FAKE_HEAD", open),
    );
    window.open_form();
    window.click(strings::PULL_FORM_CREATE_NAME());
    window.until("the refusal", |w| {
        w.has_text_with("already has the open pull request #11")
    });
    assert!(
        window.has_text_with(&strings::pull_form_failed("")),
        "{}",
        "says nothing was created"
    );
    assert!(window.calls("pr create").is_empty());
}

fn unpushed_commits_disable_create_with_the_count_and_offer_push() {
    let setup = Setup {
        ahead: 2,
        ..Setup::new()
    };
    let mut window = start("ahead", &setup, gh("ahead"));
    window.open_form();
    assert_eq!(window.labels(&strings::pull_form_unpushed(2)), 1);
    assert!(
        window.named(strings::PULL_FORM_PUSH_NAME()).is_some(),
        "Push is offered"
    );
    window.click(strings::PULL_FORM_CREATE_NAME());
    assert!(window.calls("pr create").is_empty(), "Create is disabled");
    let setup = Setup {
        pushed: false,
        ..Setup::new()
    };
    let mut window = start("not-pushed", &setup, gh("not-pushed"));
    window.open_form();
    assert_eq!(window.labels(strings::PULL_FORM_NOT_PUSHED()), 1);
    assert!(window.named(strings::PULL_FORM_PUSH_NAME()).is_some());
}

fn an_untrusted_workspace_offers_the_trust_dialog() {
    let setup = Setup {
        trusted: false,
        ..Setup::new()
    };
    let mut window = start("untrusted", &setup, gh("untrusted"));
    window.open_form();
    assert_eq!(window.labels(strings::PULL_FORM_UNTRUSTED()), 1);
    assert!(window.named(strings::PULL_FORM_PUSH_NAME()).is_none());
    assert!(window.model.peek().trust_dialog().is_none());
    window.click(strings::PULL_FORM_TRUST_NAME());
    window.until("the trust dialog", |w| {
        w.model.peek().trust_dialog().is_some()
    });
}

#[cfg(unix)]
fn a_guard_that_asks_needs_the_confirmation() {
    let ask = r#"echo '{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"ask","permissionDecisionReason":"sure?"}}'"#;
    let setup = Setup {
        hook: Some(ask),
        ..Setup::new()
    };
    let mut window = start("guard-ask", &setup, gh("guard-ask"));
    window.open_form();
    window.click(strings::PULL_FORM_CREATE_NAME());
    window.until("the question", |w| {
        w.has_text_with("asks before this runs: sure?")
    });
    assert!(
        window.calls("pr create").is_empty(),
        "nothing ran before the answer"
    );
    window.click(strings::PULL_FORM_CANCEL_CONFIRM());
    assert!(window.calls("pr create").is_empty());
    assert!(!window.has_text_with("asks before this runs"));
    window.click(strings::PULL_FORM_CREATE_NAME());
    window.until("the question", |w| {
        w.has_text_with("asks before this runs: sure?")
    });
    window.click(strings::PULL_FORM_CONFIRM());
    window.until("the creation", |w| w.calls("pr create").len() == 1);
    window.until("the new pull request", |w| {
        w.model
            .peek()
            .pulls()
            .is_some_and(|p| p.selected == Some(9))
    });
}

#[cfg(unix)]
fn a_guard_that_denies_or_cannot_be_checked_shows_why_and_nothing_runs() {
    let deny = r#"echo '{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"deny","permissionDecisionReason":"no pull requests today"}}'"#;
    let setup = Setup {
        hook: Some(deny),
        ..Setup::new()
    };
    let mut window = start("guard-deny", &setup, gh("guard-deny"));
    window.open_form();
    window.click(strings::PULL_FORM_CREATE_NAME());
    window.until("the denial", |w| w.has_text_with("no pull requests today"));
    assert!(window.calls("pr create").is_empty());
    let setup = Setup {
        hook: Some("exit 1"),
        ..Setup::new()
    };
    let mut window = start("guard-fail", &setup, gh("guard-fail"));
    window.open_form();
    window.click(strings::PULL_FORM_CREATE_NAME());
    window.until("the refusal", |w| {
        w.has_text_with("the guards could not be checked")
    });
    assert!(window.calls("pr create").is_empty());
}

fn typed_text_survives_a_failure_and_a_switch_of_view() {
    let failing = gh("survives")
        .with_env("FAKE_CREATE_EXIT", "1")
        .with_env("FAKE_ERR", "boom happened");
    let mut window = start("survives", &Setup::new(), failing);
    window.open_form();
    window.type_in(strings::PULL_FORM_TITLE(), "ZQ");
    let typed = window.form_title();
    assert!(typed.contains("ZQ"), "{typed:?}");
    window.click(strings::PULL_FORM_CREATE_NAME());
    window.until("the failure", |w| w.has_text_with("boom happened"));
    assert!(window.has_text_with("No pull request was created"));
    assert_eq!(
        window.calls("pr create").len(),
        1,
        "nothing retries by itself"
    );
    assert_eq!(window.form_title(), typed, "a failure keeps the text");
    // The view is left and entered again: the form is where it was.
    window.model.write().close_pulls_view();
    window.settle();
    window.model.write().open_pulls_view();
    window.model.write().open_create_form();
    window.settle();
    assert_eq!(window.form_title(), typed);
    window.until("the fields", |w| {
        w.named(strings::PULL_FORM_TITLE()).is_some()
    });
    // A pull request chosen takes the form's place and Back to the form keeps the text.
    window.model.write().select_pull(Some(3));
    window.settle();
    assert!(!window.model.peek().create_form().unwrap().open);
    window.model.write().open_create_form();
    assert_eq!(window.form_title(), typed);
}

fn a_created_pull_request_opens_and_the_list_is_read_again() {
    let view = r#"{"number":9,"title":"add thing 0","author":{"login":"ana"},"headRefName":"feat","baseRefName":"main","isDraft":true,"state":"OPEN","reviewDecision":"","updatedAt":"2026-12-01T10:00:00Z","headRepository":{"name":"app"},"headRepositoryOwner":{"login":"me"},"url":"https://github.com/me/app/pull/9","body":"Template body","mergeable":"MERGEABLE","statusCheckRollup":[],"commits":[],"files":[]}"#;
    let mut window = start(
        "success",
        &Setup::new(),
        gh("success").with_env("FAKE_VIEW", view),
    );
    window.open_form();
    let before = window.calls("pr list").len();
    window.click(strings::PULL_FORM_DRAFT());
    window.click(strings::PULL_FORM_CREATE_NAME());
    window.until("the pull request", |w| {
        w.model
            .peek()
            .pulls()
            .is_some_and(|p| p.selected == Some(9))
    });
    window.wait("#9");
    let create = window.calls("pr create");
    assert_eq!(create.len(), 1);
    assert!(
        create[0].contains("--head feat")
            && create[0].contains("--base main")
            && create[0].ends_with("--draft"),
        "{create:?}"
    );
    assert!(
        !window.model.peek().create_form().unwrap().open,
        "the form gave way"
    );
    window.until("the list read again", |w| {
        w.calls("pr list").len() > before + 2
    });
    // The base used is remembered for this workspace; the next form starts with a clean one.
    assert_eq!(
        git_out(&window.root, &["config", "--local", "gvade.pullbase"]),
        "main"
    );
    window.model.write().open_create_form();
    window.until("the prefill", |w| {
        w.model
            .peek()
            .create_form()
            .is_some_and(|f| f.prefill == PrefillState::Done)
    });
    assert_eq!(window.model.peek().create_form().unwrap().base, "main");
}

fn a_stale_creation_answer_is_dropped_and_one_runs_at_a_time() {
    let root = PathBuf::from("/w");
    let facts = |branch: &str| Facts {
        root: root.clone(),
        branch: branch.into(),
        trusted: true,
        upstream: None,
        default_branch: "main".into(),
        origin_branches: vec![],
        last_base: None,
    };
    let mut model = CreateModel::default();
    let branch = Some("feat".to_owned());
    drop(model.open(&root, branch.clone()));
    model.set(&root, Field::Title, "Mine".into());
    let job = model
        .begin(&root, facts("feat"), TrustGate::Off, None)
        .expect("starts");
    assert!(
        model
            .begin(&root, facts("feat"), TrustGate::Off, None)
            .is_none(),
        "one at a time"
    );
    let created = || Created {
        number: 5,
        url: "https://github.com/me/app/pull/5".into(),
    };
    // The branch changed meanwhile.
    let other = Some("other".to_owned());
    assert!(
        model
            .finish(&root, job.ticket, Done::Created(created()), Some(&other))
            .is_none()
    );
    let form = model.of(&root).unwrap();
    assert_eq!(
        form.title, "Mine",
        "the dropped answer did not reset the form"
    );
    assert!(!form.creating(), "and the creation is over");
    // A ticket that is not the running one is dropped too.
    let job = model
        .begin(&root, facts("feat"), TrustGate::Off, None)
        .expect("starts");
    assert!(
        model
            .finish(
                &root,
                job.ticket + 7,
                Done::Failed("late".into()),
                Some(&branch)
            )
            .is_none()
    );
    assert!(model.of(&root).unwrap().failure.is_none() && model.of(&root).unwrap().creating());
    // The right one is taken in.
    assert!(
        model
            .finish(&root, job.ticket, Done::Created(created()), Some(&branch))
            .is_some()
    );
    assert_eq!(model.of(&root).unwrap().title, "");
}

/// A model over the repos `names` (each opened in turn, the last one active), `gh` set and every workspace trusted.
fn model_over(names: &[&str], gh: Gh) -> (Model, Vec<PathBuf>) {
    let mut model = Model::load(Arc::new(GitCli::default()), None);
    model.set_gh(gh);
    let home = scratch().join("model-home");
    fs::create_dir_all(&home).unwrap();
    let store = Arc::new(TrustStore::at(scratch().join("model-trust.json")).with_home(home));
    model.set_trust(TrustGate::Store(store.clone()));
    let mut roots = Vec::new();
    for name in names {
        let root = repo(name, &Setup::new());
        if let GitGate::Ask(shown) = store.git_gate(&root).expect("the gate") {
            store.record(&shown).expect("records");
        }
        model.open(&root).expect("opens");
        settle(&mut model);
        roots.push(root);
    }
    (model, roots)
}

fn settle(model: &mut Model) {
    while model.has_jobs() {
        for job in model.take_jobs() {
            model.apply(job.run());
        }
    }
}

fn a_creation_answer_of_a_workspace_in_the_background_is_still_taken_in() {
    let (mut model, roots) = model_over(&["bg-a", "bg-b"], gh("bg"));
    model.activate_previous();
    settle(&mut model);
    // The model keeps the canonical path (`\\?\` form on Windows), the helper the one it was given.
    assert_eq!(
        fs::canonicalize(&model.create_facts().unwrap().root).unwrap(),
        fs::canonicalize(&roots[0]).unwrap()
    );
    model.open_create_form();
    settle(&mut model);
    model.create_pull();
    let held: Vec<_> = model.take_jobs().into_iter().map(|job| job.run()).collect();
    assert_eq!(held.len(), 1, "the creation");
    // The person goes to the other workspace while it runs.
    model.activate_next();
    settle(&mut model);
    for outcome in held {
        model.apply(outcome);
    }
    settle(&mut model);
    model.activate_previous();
    settle(&mut model);
    assert_eq!(
        model.pulls().and_then(|pulls| pulls.selected),
        Some(9),
        "the created pull request is the selected one"
    );
    assert_eq!(model.create_form().unwrap().title, "", "the form was reset");
}

fn a_form_for_another_branch_does_not_create_with_its_text() {
    let (mut model, roots) = model_over(&["branch-a"], gh("branch"));
    model.open_create_form();
    settle(&mut model);
    model.set_create_field(Field::Title, "Mine".into());
    // The checkout moves to another branch in the terminal.
    git(&roots[0], &["switch", "-q", "-c", "other"]);
    model.refresh();
    settle(&mut model);
    model.create_pull();
    settle(&mut model);
    let log = fs::read_to_string(scratch().join("branch.log")).unwrap_or_default();
    assert!(!log.contains("pr create"), "nothing was created: {log}");
    let form = model.create_form().unwrap();
    assert_ne!(form.title, "Mine", "the form started again for `other`");
    assert!(!form.creating());
}

fn main() {
    harness::main(
        fake,
        tests![
            the_form_is_prefilled_from_the_branch,
            each_refusal_is_shown_with_its_reason,
            unpushed_commits_disable_create_with_the_count_and_offer_push,
            an_untrusted_workspace_offers_the_trust_dialog,
            typed_text_survives_a_failure_and_a_switch_of_view,
            a_created_pull_request_opens_and_the_list_is_read_again,
            a_stale_creation_answer_is_dropped_and_one_runs_at_a_time,
            a_creation_answer_of_a_workspace_in_the_background_is_still_taken_in,
            a_form_for_another_branch_does_not_create_with_its_text,
        ],
    );
    #[cfg(unix)]
    harness::main(
        fake,
        tests![
            a_guard_that_asks_needs_the_confirmation,
            a_guard_that_denies_or_cannot_be_checked_shows_why_and_nothing_runs,
        ],
    );
}
