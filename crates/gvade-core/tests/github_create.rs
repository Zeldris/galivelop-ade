//! Creating a pull request against a fake `gh`: this binary run again, mode `GVADE_FAKE_CHILD=create`. `FAKE_LIST` is
//! what `pr list` prints (default `[]`); `FAKE_OUT`, `FAKE_ERR` and `FAKE_EXIT` are the creation's. Every call
//! appends its arguments, as a debug list, to the file `FAKE_LOG`. Guards are scratch `bash` hooks (Unix only).

#![cfg_attr(not(unix), allow(unused_imports))]

#[allow(dead_code)]
mod harness;

use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process;

use gvade_core::approval::Guards;
use gvade_core::git::status::Upstream;
use gvade_core::github::create::{
    CreateError, Facts, Outcome, Refusal, Request, argv, choose_base, create, prefill, shell_line,
};
use gvade_core::github::{Cancel, Gh, GhError, Repo};
use serde_json::{Value, json};

fn fake_gh(mode: &str) {
    let var = |name: &str| env::var(name).unwrap_or_default();
    let args: Vec<String> = env::args().skip(1).collect();
    if let Ok(log) = env::var("FAKE_LOG") {
        let mut file = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(log)
            .unwrap();
        writeln!(file, "{args:?}").unwrap();
    }
    if mode != "create" {
        process::exit(99);
    }
    if args.get(1).map(String::as_str) == Some("list") {
        let list = var("FAKE_LIST");
        print!("{}", if list.is_empty() { "[]" } else { &list });
        return;
    }
    print!("{}", var("FAKE_OUT"));
    eprint!("{}", var("FAKE_ERR"));
    process::exit(var("FAKE_EXIT").parse().unwrap_or(0));
}

fn repo() -> Repo {
    Repo {
        owner: "me".into(),
        name: "app".into(),
    }
}

struct Env {
    dir: tempfile::TempDir,
    log: PathBuf,
}

fn env_new() -> Env {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("gh.log");
    Env { dir, log }
}

impl Env {
    fn root(&self) -> PathBuf {
        let root = self.dir.path().join("work");
        fs::create_dir_all(&root).unwrap();
        root
    }

    fn gh(&self) -> Gh {
        Gh::with_program(env::current_exe().unwrap())
            .with_env("GVADE_FAKE_CHILD", "create")
            .with_env("FAKE_LOG", &self.log)
    }

    /// Each call of `gh`, as the arguments it got.
    fn calls(&self) -> Vec<String> {
        fs::read_to_string(&self.log)
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    fn creations(&self) -> usize {
        self.calls()
            .iter()
            .filter(|c| c.contains("\"create\""))
            .count()
    }

    fn facts(&self) -> Facts {
        Facts {
            root: self.root(),
            branch: "feat".into(),
            trusted: true,
            upstream: Some(upstream(0)),
            default_branch: "main".into(),
            origin_branches: vec!["main".into(), "dev".into()],
            last_base: None,
        }
    }
}

fn upstream(ahead: usize) -> Upstream {
    Upstream {
        name: "origin/feat".into(),
        gone: false,
        ahead,
        behind: 0,
    }
}

fn request() -> Request {
    Request {
        base: "main".into(),
        title: "a b".into(),
        body: "it's\nthe body".into(),
        draft: false,
    }
}

const URL: &str = "https://github.com/me/app/pull/42";

fn pull_json(head_owner: &str) -> String {
    format!(
        r#"[{{"number":7,"title":"t","author":{{"login":"ana"}},"headRefName":"feat","baseRefName":"main","isDraft":false,"state":"OPEN","updatedAt":"2026-12-01T10:00:00Z","headRepository":{{"name":"app"}},"headRepositoryOwner":{{"login":"{head_owner}"}},"statusCheckRollup":[]}}]"#
    )
}

fn refused(result: Result<Outcome, CreateError>) -> Refusal {
    match result {
        Err(CreateError::Refused(refusal)) => refusal,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

/// Settings with one `Bash` hook running `script` (bash source), and a marker file it leaves when it runs.
#[cfg(unix)]
fn hook(root: &Path, script: &str) -> Guards {
    let file = root.join(".claude/hooks/guard.sh");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, format!("cat > '{0}.in'\n{script}\n", file.display())).unwrap();
    let command = format!("bash '{}'", file.display());
    let settings = json!({"hooks": {"PreToolUse": [
        {"matcher": "Bash", "hooks": [{"type": "command", "command": command}]}
    ]}});
    fs::write(
        root.join(".claude/settings.json"),
        serde_json::to_vec(&settings).unwrap(),
    )
    .unwrap();
    Guards::load_untrusted(root)
}

/// Settings with two `Bash` hooks, one asking and one failing.
#[cfg(unix)]
fn ask_and_failing_hooks(root: &Path) -> Guards {
    let ask = r#"echo '{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"ask","permissionDecisionReason":"sure?"}}'"#;
    let dir = root.join(".claude/hooks");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("ask.sh"), format!("cat > /dev/null\n{ask}\n")).unwrap();
    fs::write(dir.join("fail.sh"), "cat > /dev/null\nexit 1\n").unwrap();
    let hooks: Vec<Value> = ["ask.sh", "fail.sh"]
        .iter()
        .map(|f| json!({"type": "command", "command": format!("bash '{}'", dir.join(f).display())}))
        .collect();
    let settings = json!({"hooks": {"PreToolUse": [{"matcher": "Bash", "hooks": hooks}]}});
    fs::write(
        root.join(".claude/settings.json"),
        serde_json::to_vec(&settings).unwrap(),
    )
    .unwrap();
    Guards::load_untrusted(root)
}

#[cfg(unix)]
fn an_asking_guard_with_a_failing_hook_leaves_nothing_to_confirm() {
    let env = env_new();
    let facts = env.facts();
    let guards = ask_and_failing_hooks(&facts.root);
    let got = run(&env, &facts, &guards);
    assert!(
        matches!(got, Err(CreateError::GuardsUnchecked(_))),
        "{got:?}"
    );
    assert_eq!(env.creations(), 0);
}

#[cfg(unix)]
fn a_symlinked_template_is_not_read() {
    let env = env_new();
    let facts = env.facts();
    let outside = env.dir.path().join("secret.md");
    fs::write(&outside, "secret\n").unwrap();
    let folder = facts.root.join(".github");
    fs::create_dir_all(&folder).unwrap();
    std::os::unix::fs::symlink(&outside, folder.join("pull_request_template.md")).unwrap();
    assert_eq!(prefill(&facts, &[]).body, "");
}

#[cfg(unix)]
fn hook_ran(root: &Path) -> bool {
    root.join(".claude/hooks/guard.sh.in").exists()
}

#[cfg(unix)]
fn seen_command(root: &Path) -> String {
    let input = fs::read_to_string(root.join(".claude/hooks/guard.sh.in")).unwrap();
    let value: Value = serde_json::from_str(&input).unwrap();
    value["tool_input"]["command"].as_str().unwrap().to_owned()
}

#[cfg(unix)]
fn run(env: &Env, facts: &Facts, guards: &Guards) -> Result<Outcome, CreateError> {
    create(
        &env.gh(),
        &repo(),
        facts,
        guards,
        &request(),
        &Cancel::new(),
    )
}

fn the_base_is_the_last_one_while_origin_has_it_else_the_default() {
    let env = env_new();
    let mut facts = env.facts();
    assert_eq!(choose_base(&facts), "main");
    facts.last_base = Some("dev".into());
    assert_eq!(choose_base(&facts), "dev");
    facts.last_base = Some("gone".into());
    assert_eq!(choose_base(&facts), "main");
}

fn the_title_is_the_only_commit_else_the_branch_and_the_body_the_template() {
    let env = env_new();
    let facts = env.facts();
    let one = prefill(&facts, &["Fix the thing".to_owned()]);
    assert_eq!(one.title, "Fix the thing");
    assert_eq!(one.body, "");
    assert_eq!(prefill(&facts, &[]).title, "feat");
    let two = prefill(&facts, &["a".to_owned(), "b".to_owned()]);
    assert_eq!(two.title, "feat");
    let folder = facts.root.join(".github");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("PULL_REQUEST_TEMPLATE.md"), "## What\n").unwrap();
    assert_eq!(prefill(&facts, &[]).body, "## What\n");
}

fn each_refusal_starts_no_process() {
    let env = env_new();
    let guards = Guards::default();
    let cases: Vec<(Facts, Request, Refusal)> = {
        let mut cases = Vec::new();
        let mut facts = env.facts();
        facts.trusted = false;
        cases.push((facts, request(), Refusal::NotTrusted));
        let mut facts = env.facts();
        facts.upstream = None;
        cases.push((facts, request(), Refusal::NotPushed));
        let mut facts = env.facts();
        facts.upstream = Some(Upstream {
            gone: true,
            ..upstream(0)
        });
        cases.push((facts, request(), Refusal::NotPushed));
        for other in ["origin/main", "fork/feat"] {
            let mut facts = env.facts();
            facts.upstream = Some(Upstream {
                name: other.into(),
                ..upstream(0)
            });
            cases.push((facts, request(), Refusal::NotPushed));
        }
        let mut facts = env.facts();
        facts.upstream = Some(upstream(3));
        cases.push((facts, request(), Refusal::Ahead { count: 3 }));
        let mut same = request();
        same.base = "feat".into();
        cases.push((env.facts(), same, Refusal::HeadIsBase));
        let mut blank = request();
        blank.title = "  ".into();
        cases.push((env.facts(), blank, Refusal::EmptyTitle));
        cases
    };
    for (facts, request, expected) in cases {
        let got = create(
            &env.gh(),
            &repo(),
            &facts,
            &guards,
            &request,
            &Cancel::new(),
        );
        assert_eq!(refused(got), expected);
    }
    assert!(env.calls().is_empty(), "{:?}", env.calls());
}

#[cfg(unix)]
fn a_refusal_runs_no_guard_either() {
    let env = env_new();
    let mut facts = env.facts();
    facts.upstream = Some(upstream(1));
    let guards = hook(&facts.root, "exit 0");
    assert_eq!(
        refused(run(&env, &facts, &guards)),
        Refusal::Ahead { count: 1 }
    );
    assert!(!hook_ran(&facts.root));
}

fn an_open_pull_request_of_the_branch_refuses_but_a_forks_does_not() {
    let env = env_new();
    let facts = env.facts();
    let gh = env.gh().with_env("FAKE_LIST", pull_json("me"));
    let got = create(
        &gh,
        &repo(),
        &facts,
        &Guards::default(),
        &request(),
        &Cancel::new(),
    );
    assert_eq!(refused(got), Refusal::AlreadyOpen { number: 7 });
    assert_eq!(env.creations(), 0);
    let gh = env
        .gh()
        .with_env("FAKE_LIST", pull_json("them"))
        .with_env("FAKE_OUT", URL);
    let got = create(
        &gh,
        &repo(),
        &facts,
        &Guards::default(),
        &request(),
        &Cancel::new(),
    );
    assert!(matches!(got, Ok(Outcome::Created(_))), "{got:?}");
}

fn success_runs_the_one_argument_list_and_reads_number_and_url() {
    let env = env_new();
    let facts = env.facts();
    let gh = env
        .gh()
        .with_env("FAKE_OUT", format!("Creating...\n{URL}\n"));
    let got = create(
        &gh,
        &repo(),
        &facts,
        &Guards::default(),
        &request(),
        &Cancel::new(),
    );
    let Ok(Outcome::Created(created)) = got else {
        panic!("{got:?}");
    };
    assert_eq!(created.number, 42);
    assert_eq!(created.url, URL);
    let expected = format!("{:?}", argv(&repo(), "feat", &request()));
    assert_eq!(env.calls().last().unwrap(), &expected);
    assert!(
        expected.contains("\"-R\", \"me/app\", \"--head\", \"feat\""),
        "{expected}"
    );
}

fn output_without_an_address_is_not_a_success() {
    let env = env_new();
    let gh = env.gh().with_env("FAKE_OUT", "all went well");
    let got = create(
        &gh,
        &repo(),
        &env.facts(),
        &Guards::default(),
        &request(),
        &Cancel::new(),
    );
    assert!(matches!(got, Err(CreateError::NoUrl(_))), "{got:?}");
}

fn a_failure_is_typed_and_the_creation_is_not_retried() {
    let env = env_new();
    let gh = env
        .gh()
        .with_env("FAKE_EXIT", "1")
        .with_env("FAKE_ERR", "HTTP 401: Bad credentials\n");
    let got = create(
        &gh,
        &repo(),
        &env.facts(),
        &Guards::default(),
        &request(),
        &Cancel::new(),
    );
    assert!(
        matches!(got, Err(CreateError::Gh(GhError::NotSignedIn))),
        "{got:?}"
    );
    assert_eq!(env.creations(), 1);
}

fn the_shell_line_quotes_what_needs_it() {
    let line = shell_line(&argv(&repo(), "feat", &request()));
    assert_eq!(
        line,
        "gh pr create -R me/app --head feat --base main --title 'a b' --body 'it'\\''s\nthe body'"
    );
}

#[cfg(unix)]
fn a_guard_sees_the_exact_command_that_then_runs() {
    let env = env_new();
    let facts = env.facts();
    let guards = hook(&facts.root, "exit 0");
    let gh = env.gh().with_env("FAKE_OUT", URL);
    let got = create(&gh, &repo(), &facts, &guards, &request(), &Cancel::new());
    assert!(matches!(got, Ok(Outcome::Created(_))), "{got:?}");
    let seen = seen_command(&facts.root);
    assert_eq!(seen, shell_line(&argv(&repo(), "feat", &request())));
    assert!(seen.contains("it'\\''s\nthe body"), "{seen}");
    assert_eq!(
        env.calls().last().unwrap(),
        &format!("{:?}", argv(&repo(), "feat", &request()))
    );
}

#[cfg(unix)]
fn a_denying_guard_refuses_with_its_message_and_nothing_is_created() {
    let env = env_new();
    let facts = env.facts();
    let guards = hook(&facts.root, "echo 'no pull requests today' >&2; exit 2");
    let got = run(&env, &facts, &guards);
    assert_eq!(
        got.unwrap_err(),
        CreateError::Denied {
            guard: "guard.sh".into(),
            message: "no pull requests today".into()
        }
    );
    assert_eq!(env.creations(), 0);
}

#[cfg(unix)]
fn an_asking_guard_waits_and_the_confirmation_runs_what_it_saw() {
    let env = env_new();
    let facts = env.facts();
    let script = r#"echo '{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"ask","permissionDecisionReason":"sure?"}}'"#;
    let guards = hook(&facts.root, script);
    let gh = env.gh().with_env("FAKE_OUT", URL);
    let got = create(&gh, &repo(), &facts, &guards, &request(), &Cancel::new());
    let Ok(Outcome::NeedsConfirmation(pending)) = got else {
        panic!("{got:?}");
    };
    assert_eq!(pending.message, "sure?");
    assert_eq!(env.creations(), 0);
    assert_eq!(pending.command, seen_command(&facts.root));
    let created = pending.confirm(&gh, &Cancel::new()).unwrap();
    assert_eq!(created.number, 42);
    assert_eq!(env.creations(), 1);
}

#[cfg(unix)]
fn a_hook_that_could_not_be_checked_refuses() {
    let env = env_new();
    let facts = env.facts();
    let guards = hook(&facts.root, "exit 1");
    let got = run(&env, &facts, &guards);
    assert!(
        matches!(got, Err(CreateError::GuardsUnchecked(_))),
        "{got:?}"
    );
    assert_eq!(env.creations(), 0);
}

fn main() {
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut tests: Vec<(&str, fn())> = vec![
        (
            "the_base_is_the_last_one_while_origin_has_it_else_the_default",
            the_base_is_the_last_one_while_origin_has_it_else_the_default,
        ),
        (
            "the_title_is_the_only_commit_else_the_branch_and_the_body_the_template",
            the_title_is_the_only_commit_else_the_branch_and_the_body_the_template,
        ),
        (
            "each_refusal_starts_no_process",
            each_refusal_starts_no_process,
        ),
        (
            "an_open_pull_request_of_the_branch_refuses_but_a_forks_does_not",
            an_open_pull_request_of_the_branch_refuses_but_a_forks_does_not,
        ),
        (
            "success_runs_the_one_argument_list_and_reads_number_and_url",
            success_runs_the_one_argument_list_and_reads_number_and_url,
        ),
        (
            "output_without_an_address_is_not_a_success",
            output_without_an_address_is_not_a_success,
        ),
        (
            "a_failure_is_typed_and_the_creation_is_not_retried",
            a_failure_is_typed_and_the_creation_is_not_retried,
        ),
        (
            "the_shell_line_quotes_what_needs_it",
            the_shell_line_quotes_what_needs_it,
        ),
    ];
    #[cfg(unix)]
    tests.extend_from_slice(&[
        (
            "an_asking_guard_with_a_failing_hook_leaves_nothing_to_confirm",
            an_asking_guard_with_a_failing_hook_leaves_nothing_to_confirm as fn(),
        ),
        (
            "a_symlinked_template_is_not_read",
            a_symlinked_template_is_not_read,
        ),
    ]);
    #[cfg(unix)]
    tests.extend_from_slice(&[
        (
            "a_refusal_runs_no_guard_either",
            a_refusal_runs_no_guard_either as fn(),
        ),
        (
            "a_guard_sees_the_exact_command_that_then_runs",
            a_guard_sees_the_exact_command_that_then_runs,
        ),
        (
            "a_denying_guard_refuses_with_its_message_and_nothing_is_created",
            a_denying_guard_refuses_with_its_message_and_nothing_is_created,
        ),
        (
            "an_asking_guard_waits_and_the_confirmation_runs_what_it_saw",
            an_asking_guard_waits_and_the_confirmation_runs_what_it_saw,
        ),
        (
            "a_hook_that_could_not_be_checked_refuses",
            a_hook_that_could_not_be_checked_refuses,
        ),
    ]);
    harness::main(fake_gh, &tests);
}
