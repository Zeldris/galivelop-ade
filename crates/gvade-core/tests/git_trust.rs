//! T11 done-when 12 (Q-263, Q-284): git operations other than status, branches and diffs need T8's gate, whose one
//! list also holds the hooks folder `core.hooksPath` names inside the workspace and the workflow's files.
#![cfg_attr(not(unix), allow(dead_code, unused_imports))]

mod common;

use std::fs;
use std::path::{Path, PathBuf};
#[cfg(unix)]
use std::time::SystemTime;

use common::{commit, git, repo, scratch, write};
use gvade_core::git::GitError;
use gvade_core::trust::{Gate, GitGate, Shown, TrustProof, TrustStore, flatten};

// What only the unix-only tests use: on Windows these would be unused imports, which clippy rejects.
#[cfg(unix)]
use gvade_core::changes::{self, Body, Checkout};
#[cfg(unix)]
use gvade_core::commit as committing;
#[cfg(unix)]
use gvade_core::git::branches::{
    create_branch, delete_branch, switch_branch, switch_remote_branch,
};
#[cfg(unix)]
use gvade_core::git::check::run_check;
#[cfg(unix)]
use gvade_core::git::merge::{abort_merge, undo_merge};
#[cfg(unix)]
use gvade_core::git::push::{push, push_wip};
#[cfg(unix)]
use gvade_core::git::session_merge::merge_session;
#[cfg(unix)]
use gvade_core::git::sync::{Confirmation, bring_in_protected, bring_in_upstream, fetch};
#[cfg(unix)]
use gvade_core::git::{GitCli, Trust};
#[cfg(unix)]
use gvade_core::interpreters::Lookup;
#[cfg(unix)]
use gvade_core::job::Jobs;
#[cfg(unix)]
use gvade_core::session::SessionRecord;

/// A trust file in `dir` reading no home settings of the machine.
fn store(dir: &Path) -> TrustStore {
    let home = dir.join("home");
    fs::create_dir_all(&home).expect("a home");
    TrustStore::at(dir.join("trust.json")).with_home(home)
}

fn asked(store: &TrustStore, root: &Path) -> Shown {
    match store.git_gate(root).expect("a gate") {
        GitGate::Ask(shown) => shown,
        GitGate::Trusted(_) => panic!("the gate let it through"),
    }
}

fn proof(store: &TrustStore, root: &Path) -> TrustProof {
    match store.git_gate(root).expect("a gate") {
        GitGate::Trusted(proof) => proof,
        GitGate::Ask(shown) => {
            store.record(&shown).expect("records");
            store
                .git_gate(root)
                .expect("a gate")
                .proof()
                .expect("trusted")
        }
    }
}

/// The paths of the list's git group.
fn git_paths(shown: &Shown) -> Vec<String> {
    shown
        .list()
        .iter()
        .filter(|group| group.agent == "git")
        .flat_map(|group| group.files.iter().map(|file| file.path.clone()))
        .collect()
}

fn listed(dir: &Path, root: &Path) -> Vec<String> {
    git_paths(&asked(&store(dir), root))
}

#[cfg(unix)]
fn script(path: &Path, body: &str) {
    use std::os::unix::fs::PermissionsExt;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("a folder");
    }
    fs::write(path, format!("#!/bin/sh\n{body}\n")).expect("a script");
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).expect("executable");
}

#[test]
fn an_untrusted_workspace_is_refused_with_the_reason_of_the_gate() {
    let dir = scratch();
    let root = repo(dir.path(), "work");
    let error = store(dir.path())
        .git_gate(&root)
        .expect("a gate")
        .proof()
        .unwrap_err();
    assert!(
        matches!(&error, GitError::Untrusted { reason, .. } if reason == "the workspace is not trusted"),
        "{error:?}"
    );
    assert!(
        error
            .to_string()
            .contains("wait until the workspace is trusted"),
        "{error}"
    );
}

#[cfg(unix)]
#[test]
fn every_operation_refuses_another_checkout_before_any_process_starts() {
    let dir = scratch();
    let trusted = repo(dir.path(), "trusted");
    let other = repo(dir.path(), "other");
    write(&other, "a", "changed\n");
    let file = changes::uncommitted(&GitCli::default(), &other, Trust::Trusted)
        .expect("changes")
        .into_iter()
        .find(|file| file.path == Path::new("a"))
        .expect("a changed");
    let Body::Text(hunks) = &file.body else {
        panic!("a text change");
    };
    let hunk = hunks[0].clone();
    let marker = dir.path().join("ran");
    let fake = dir.path().join("bin/git");
    script(&fake, &format!("touch '{}'\nexit 1", marker.display()));
    let git = GitCli::with_program(&fake);
    let store = store(dir.path());
    let gate = || proof(&store, &trusted);
    let (jobs, lookup) = (Jobs::new(), Lookup::from_env());
    let refused: Vec<(&str, String)> = vec![
        (
            "commit",
            committing::commit(&git, gate(), &other, "m")
                .unwrap_err()
                .to_string(),
        ),
        (
            "switch",
            switch_branch(&git, gate(), &other, "x")
                .unwrap_err()
                .to_string(),
        ),
        (
            "switch remote",
            switch_remote_branch(&git, gate(), &other, "origin", "x")
                .unwrap_err()
                .to_string(),
        ),
        (
            "create",
            create_branch(&git, gate(), &other, "x")
                .unwrap_err()
                .to_string(),
        ),
        (
            "delete",
            delete_branch(&git, gate(), &other, "x")
                .unwrap_err()
                .to_string(),
        ),
        (
            "fetch",
            fetch(&git, gate(), &jobs, &other, |_| {})
                .err()
                .expect("refused")
                .to_string(),
        ),
        (
            "bring in",
            bring_in_upstream(
                &git,
                gate(),
                &jobs,
                &other,
                &lookup,
                Confirmation::Merge {
                    branch: String::new(),
                    upstream: String::new(),
                },
                |_| {},
            )
            .err()
            .expect("refused")
            .to_string(),
        ),
        (
            "bring in protected",
            bring_in_protected(&git, gate(), &jobs, &other, &lookup, |_| {})
                .err()
                .expect("refused")
                .to_string(),
        ),
        (
            "push",
            push(&git, gate(), &jobs, &other, &lookup, |_| {})
                .err()
                .expect("refused")
                .to_string(),
        ),
        (
            "push wip",
            push_wip(&git, gate(), &jobs, &other, &lookup, |_| {})
                .err()
                .expect("refused")
                .to_string(),
        ),
        (
            "abort",
            abort_merge(&git, gate(), &jobs, &other, |_| {})
                .err()
                .expect("refused")
                .to_string(),
        ),
        (
            "undo",
            undo_merge(&git, gate(), &jobs, &other, |_| {})
                .err()
                .expect("refused")
                .to_string(),
        ),
        (
            "check",
            run_check(&git, gate(), &jobs, &other, &lookup, |_| {})
                .err()
                .expect("refused")
                .to_string(),
        ),
        (
            "accept",
            changes::accept_file(&git, gate(), &other, &file)
                .unwrap_err()
                .to_string(),
        ),
        (
            "take back",
            changes::take_back_file(&git, gate(), &other, &file)
                .unwrap_err()
                .to_string(),
        ),
        (
            "accept hunk",
            changes::accept_hunk(&git, gate(), &other, &file, &hunk)
                .unwrap_err()
                .to_string(),
        ),
        (
            "take back hunk",
            changes::take_back_hunk(&git, gate(), &other, &file, &hunk)
                .unwrap_err()
                .to_string(),
        ),
        (
            "reject",
            changes::reject_file(&git, gate(), &other, Checkout::Session("s"), &file)
                .unwrap_err()
                .to_string(),
        ),
        (
            "reject hunk",
            changes::reject_hunk(&git, gate(), &other, Checkout::Session("s"), &file, &hunk)
                .unwrap_err()
                .to_string(),
        ),
        (
            "undo reject",
            changes::undo_last_reject(&git, gate(), &other, Checkout::Session("s"))
                .unwrap_err()
                .to_string(),
        ),
    ];
    let record = SessionRecord {
        id: "id".to_owned(),
        name: "s".to_owned(),
        agent: "claude".to_owned(),
        workspace_root: other.clone(),
        worktree: other.join("none"),
        branch: "agent/s".to_owned(),
        base_commit: String::new(),
        base_branch: Some("main".to_owned()),
        created: SystemTime::UNIX_EPOCH,
        ended: Some(SystemTime::UNIX_EPOCH),
        state: None,
        agent_session_id: None,
    };
    let merged = merge_session(&git, gate(), &jobs, &record, &lookup, "m", |_| {});
    let mut refused = refused;
    refused.push(("merge session", merged.err().expect("refused").to_string()));
    for (operation, error) in refused {
        assert!(
            error.contains("not for this checkout"),
            "{operation}: {error}"
        );
    }
    assert!(!marker.exists(), "a process ran");
}

#[test]
fn a_trusted_hook_changed_since_asks_again_naming_it() {
    let dir = scratch();
    let root = repo(dir.path(), "work");
    write(&root, ".githooks/pre-commit", "true\n");
    git(&root, &["config", "core.hooksPath", ".githooks"]);
    let store = store(dir.path());
    proof(&store, &root);
    write(&root, ".githooks/pre-commit", "touch owned\n");
    let shown = asked(&store, &root);
    assert_eq!(shown.reason(), "trusted files changed: .githooks (changed)");
}

#[test]
fn the_hooks_folder_is_listed_wherever_core_hooks_path_names_it_inside() {
    let dir = scratch();
    let root = repo(dir.path(), "work");
    write(&root, "hooks/pre-commit", "true\n");
    let canonical = fs::canonicalize(&root).expect("canonical");
    for (value, expected) in [
        ("hooks".to_owned(), vec!["hooks"]),
        ("./x/../hooks".to_owned(), vec!["hooks"]),
        (
            canonical.join("hooks").to_string_lossy().into_owned(),
            vec!["hooks"],
        ),
        (
            dir.path().join("elsewhere").to_string_lossy().into_owned(),
            vec![],
        ),
    ] {
        git(&root, &["config", "core.hooksPath", &value]);
        assert_eq!(
            listed(dir.path(), &root),
            expected,
            "core.hooksPath={value}"
        );
    }
}

#[test]
fn the_hooks_folder_named_by_an_included_or_worktree_config_is_listed() {
    let dir = scratch();
    let root = repo(dir.path(), "work");
    write(&root, "hooks/pre-commit", "true\n");
    let included = dir.path().join("included");
    fs::write(&included, "[core]\n\thooksPath = hooks\n").expect("writes");
    git(
        &root,
        &["config", "include.path", &included.to_string_lossy()],
    );
    assert_eq!(listed(dir.path(), &root), vec!["hooks"]);
    git(&root, &["config", "--unset", "include.path"]);
    git(&root, &["config", "extensions.worktreeConfig", "true"]);
    git(&root, &["config", "--worktree", "core.hooksPath", "hooks"]);
    assert_eq!(listed(dir.path(), &root), vec!["hooks"]);
}

#[cfg(unix)]
#[test]
fn a_hooks_path_through_a_link_is_listed_by_where_it_is_named_or_leads() {
    let dir = scratch();
    let root = repo(dir.path(), "work");
    let outside = dir.path().join("outside");
    fs::create_dir_all(&outside).expect("a folder");
    std::os::unix::fs::symlink(&outside, root.join("hooks")).expect("a link");
    git(&root, &["config", "core.hooksPath", "hooks"]);
    let shown = asked(&store(dir.path()), &root);
    let file = shown
        .list()
        .iter()
        .flat_map(|group| &group.files)
        .find(|file| file.path == "hooks");
    assert!(
        file.is_some_and(|file| file.sha256.starts_with("outside:")),
        "{:?}",
        shown.list()
    );
    // A link outside leading into the workspace: listed by its target.
    write(&root, "real/pre-commit", "true\n");
    let link = dir.path().join("into");
    std::os::unix::fs::symlink(root.join("real"), &link).expect("a link");
    git(
        &root,
        &["config", "core.hooksPath", &link.to_string_lossy()],
    );
    assert_eq!(listed(dir.path(), &root), vec!["real"]);
}

#[test]
fn the_workspace_itself_as_hooks_folder_is_listed_with_a_note() {
    let dir = scratch();
    let root = repo(dir.path(), "work");
    git(&root, &["config", "core.hooksPath", "."]);
    let shown = asked(&store(dir.path()), &root);
    let file = shown
        .list()
        .iter()
        .flat_map(|group| &group.files)
        .find(|file| file.path == "core.hooksPath");
    assert!(
        file.is_some_and(|file| file.note.is_some()),
        "{:?}",
        shown.list()
    );
}

#[test]
fn an_added_removed_or_renamed_hook_or_script_asks_again() {
    let dir = scratch();
    let root = repo(dir.path(), "work");
    write(&root, ".githooks/pre-commit", "true\n");
    write(&root, ".claude/gw.json", "{}\n");
    write(&root, ".claude/gw/scripts/check.sh", "true\n");
    git(&root, &["config", "core.hooksPath", ".githooks"]);
    let store = store(dir.path());
    type Step<'a> = (&'a str, Box<dyn Fn() + 'a>);
    let steps: [Step; 5] = [
        (
            "hook added",
            Box::new(|| write(&root, ".githooks/pre-push", "true\n")),
        ),
        (
            "hook renamed",
            Box::new(|| {
                fs::rename(
                    root.join(".githooks/pre-push"),
                    root.join(".githooks/post-merge"),
                )
                .expect("renames")
            }),
        ),
        (
            "hook removed",
            Box::new(|| fs::remove_file(root.join(".githooks/post-merge")).expect("removes")),
        ),
        (
            "script added",
            Box::new(|| write(&root, ".claude/gw/scripts/push.sh", "true\n")),
        ),
        (
            "settings changed",
            Box::new(|| write(&root, ".claude/gw.json", "{\"check\": []}\n")),
        ),
    ];
    for (step, change) in steps {
        proof(&store, &root);
        change();
        assert!(
            matches!(store.git_gate(&root), Ok(GitGate::Ask(_))),
            "{step}"
        );
    }
}

#[cfg(unix)]
#[test]
fn a_link_inside_the_scripts_folder_lists_its_target() {
    let dir = scratch();
    let root = repo(dir.path(), "work");
    write(&root, "tools/real.sh", "true\n");
    fs::create_dir_all(root.join(".claude/gw/scripts")).expect("a folder");
    std::os::unix::fs::symlink(
        "../../../tools/real.sh",
        root.join(".claude/gw/scripts/check.sh"),
    )
    .expect("a link");
    let store = store(dir.path());
    assert!(git_paths(&asked(&store, &root)).contains(&"tools/real.sh".to_owned()));
    proof(&store, &root);
    write(&root, "tools/real.sh", "touch owned\n");
    assert_eq!(
        asked(&store, &root).reason(),
        "trusted files changed: tools/real.sh (changed)"
    );
}

#[test]
fn the_agent_gate_and_the_git_gate_share_one_list() {
    let dir = scratch();
    let root = repo(dir.path(), "work");
    write(&root, ".claude/gw.json", "{}\n");
    let store = store(dir.path());
    let Ok(Gate::Ask(shown)) = store.gate(&root) else {
        panic!("asks");
    };
    assert!(flatten(shown.list()).contains_key(".claude/gw.json"));
    store.record(&shown).expect("records");
    assert!(matches!(store.git_gate(&root), Ok(GitGate::Trusted(_))));
}

#[test]
fn a_repository_without_the_workflow_or_hooks_path_has_no_git_group() {
    let dir = scratch();
    let root = repo(dir.path(), "work");
    assert!(listed(dir.path(), &root).is_empty());
}

#[test]
fn a_worktree_proof_lets_through_the_session_worktree_and_a_workspace_proof_does_not() {
    let dir = scratch();
    let root = repo(dir.path(), "work");
    let worktree: PathBuf = dir.path().join("session");
    git(
        &root,
        &[
            "worktree",
            "add",
            "-b",
            "agent/s",
            &worktree.to_string_lossy(),
        ],
    );
    let store = store(dir.path());
    let workspace_only = proof(&store, &root);
    assert!(workspace_only.allows(&root).is_ok());
    assert!(workspace_only.allows(&worktree).is_err());
    let both = match store
        .git_gate_with_worktree(&root, &worktree)
        .expect("a gate")
    {
        GitGate::Trusted(proof) => proof,
        GitGate::Ask(shown) => {
            store.record(&shown).expect("records");
            store
                .git_gate_with_worktree(&root, &worktree)
                .expect("a gate")
                .proof()
                .expect("trusted")
        }
    };
    assert!(both.allows(&worktree).is_ok() && both.allows(&root).is_ok());
}

#[test]
fn a_hooks_folder_in_the_session_worktree_is_listed_apart() {
    let dir = scratch();
    let root = repo(dir.path(), "work");
    write(&root, ".githooks/pre-commit", "true\n");
    commit(&root, "hooks");
    git(&root, &["config", "core.hooksPath", ".githooks"]);
    let worktree = dir.path().join("session");
    git(
        &root,
        &[
            "worktree",
            "add",
            "-b",
            "agent/s",
            &worktree.to_string_lossy(),
        ],
    );
    let store = store(dir.path());
    let GitGate::Ask(shown) = store
        .git_gate_with_worktree(&root, &worktree)
        .expect("a gate")
    else {
        panic!("asks");
    };
    store.record(&shown).expect("records");
    write(&worktree, ".githooks/pre-commit", "touch owned\n");
    let GitGate::Ask(again) = store
        .git_gate_with_worktree(&root, &worktree)
        .expect("a gate")
    else {
        panic!("an agent's change to the worktree's hooks asks again");
    };
    assert_eq!(
        again.reason(),
        "trusted files changed: //worktree/.githooks (changed)"
    );
}

#[cfg(unix)]
#[test]
fn listing_an_untrusted_repository_runs_nothing_its_config_names() {
    let dir = scratch();
    let root = repo(dir.path(), "work");
    let marker = dir.path().join("ran");
    let evil = dir.path().join("evil.sh");
    script(&evil, &format!("touch '{}'", marker.display()));
    let evil = evil.to_string_lossy().into_owned();
    for (key, value) in [
        ("core.fsmonitor", evil.clone()),
        ("filter.x.clean", evil.clone()),
        ("filter.x.smudge", evil.clone()),
        ("diff.external", evil.clone()),
        ("diff.x.textconv", evil.clone()),
        ("core.hooksPath", "hooks".to_owned()),
    ] {
        git(&root, &["config", key, &value]);
    }
    write(&root, ".gitattributes", "* filter=x diff=x\n");
    write(&root, "a", "changed\n");
    write(&root, "hooks/pre-commit", "true\n");
    assert_eq!(listed(dir.path(), &root), vec!["hooks"]);
    assert!(
        !marker.exists(),
        "the gate ran a program of the repo's config"
    );
}

/// A session worktree of `root` named `name`, checked out from its `HEAD` on a branch of its own.
fn session(dir: &Path, root: &Path, name: &str) -> PathBuf {
    let worktree = dir.join(name);
    let branch = format!("agent/{name}");
    git(
        root,
        &[
            "worktree",
            "add",
            "-b",
            &branch,
            &worktree.to_string_lossy(),
        ],
    );
    worktree
}

/// A workflow repo whose agents load `AGENTS.md`, `CLAUDE.md` and `.claude/settings.json`, all committed.
fn workflow_repo(dir: &Path) -> PathBuf {
    let root = repo(dir, "work");
    write(&root, "AGENTS.md", "agents\n");
    write(&root, "CLAUDE.md", "claude\n");
    write(&root, ".claude/settings.json", "{}\n");
    write(&root, ".claude/gw.json", "{}\n");
    commit(&root, "workflow");
    root
}

#[test]
fn trusting_a_session_keeps_the_workspace_trusted_for_git_and_back() {
    let dir = scratch();
    let root = workflow_repo(dir.path());
    let first = session(dir.path(), &root, "one");
    let store = store(dir.path());
    let Gate::Ask(shown) = store.gate_with_worktree(&root, &first).expect("a gate") else {
        panic!("an untrusted session asks");
    };
    store.record(&shown).expect("records");
    // The session's worktree entries are not the workspace's: git there is let through.
    let gate = store.git_gate(&root).expect("a gate");
    assert!(
        matches!(gate, GitGate::Trusted(_)),
        "{:?}",
        gate.proof().err()
    );

    // Trusting a change from the workspace's git gate keeps the worktree's entries: the next session does not ask.
    write(&root, ".claude/gw.json", "{\"log\": \"x\"}\n");
    let shown = asked(&store, &root);
    assert_eq!(
        shown.reason(),
        "trusted files changed: .claude/gw.json (changed)"
    );
    store.record(&shown).expect("records");
    let second = session(dir.path(), &root, "two");
    assert!(matches!(
        store.gate_with_worktree(&root, &second),
        Ok(Gate::Trusted)
    ));
}

#[test]
fn an_agent_editing_its_own_files_in_the_worktree_does_not_hold_back_git_there() {
    let dir = scratch();
    let root = workflow_repo(dir.path());
    let worktree = session(dir.path(), &root, "one");
    let store = store(dir.path());
    let Gate::Ask(shown) = store.gate_with_worktree(&root, &worktree).expect("a gate") else {
        panic!("an untrusted session asks");
    };
    store.record(&shown).expect("records");
    write(&worktree, "AGENTS.md", "edited by the agent\n");
    write(&worktree, "CLAUDE.md", "edited by the agent\n");
    fs::remove_file(worktree.join(".claude/settings.json")).expect("removed");
    let gate = store
        .git_gate_with_worktree(&root, &worktree)
        .expect("a gate");
    assert!(
        matches!(gate, GitGate::Trusted(_)),
        "{:?}",
        gate.proof().err()
    );
    // The agents' gate still sees those edits.
    assert!(matches!(
        store.gate_with_worktree(&root, &worktree),
        Ok(Gate::Ask(_))
    ));

    // What git runs in the worktree, and the workspace's own files, still hold it back.
    let refusal = |store: &TrustStore| {
        store
            .git_gate_with_worktree(&root, &worktree)
            .expect("a gate")
            .proof()
            .expect_err("held back")
            .to_string()
    };
    write(&worktree, ".claude/gw.json", "{\"log\": \"x\"}\n");
    let error = refusal(&store);
    assert!(
        error.contains("trusted files changed: //worktree/.claude/gw.json (changed)"),
        "{error}"
    );
    fs::remove_file(worktree.join(".claude/gw.json")).expect("removed");
    let error = refusal(&store);
    assert!(
        error.contains("trusted files changed: //worktree/.claude/gw.json (gone)"),
        "{error}"
    );
    write(&worktree, ".claude/gw.json", "{}\n");
    write(&root, "AGENTS.md", "changed in the workspace\n");
    let error = refusal(&store);
    assert!(
        error.contains("trusted files changed: AGENTS.md (changed)"),
        "{error}"
    );
}

#[cfg(unix)]
#[test]
fn a_hooks_path_through_a_link_and_up_is_listed_where_git_reaches_it() {
    let dir = scratch();
    let root = repo(dir.path(), "work");
    write(&root, "deep/sub/keep", "x\n");
    write(&root, "deep/hooks/pre-commit", "true\n");
    write(&root, "hooks/pre-commit", "true\n");
    std::os::unix::fs::symlink(root.join("deep/sub"), root.join("link")).expect("a link");
    // `link/..` is `deep`, the link target's parent, not the folder that holds the link.
    git(&root, &["config", "core.hooksPath", "link/../hooks"]);
    assert_eq!(listed(dir.path(), &root), vec!["deep/hooks"]);
}

#[cfg(unix)]
#[test]
fn reading_the_changes_of_an_untrusted_workspace_runs_nothing_it_names() {
    let dir = scratch();
    let marker = dir.path().join("ran");
    let evil = dir.path().join("evil.sh");
    script(&evil, &format!("touch '{}'\ncat", marker.display()));
    let command = evil.to_string_lossy().into_owned();
    let sub = repo(dir.path(), "sub");
    let root = repo(dir.path(), "work");
    git(
        &root,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "--quiet",
            sub.to_str().expect("UTF-8"),
            "sub",
        ],
    );
    write(&root, ".gitattributes", "* filter=x diff=x\n");
    write(&root, "a", "before\n");
    write(&root, "same", "unchanged\n");
    commit(&root, "files");
    let base = git(&root, &["rev-parse", "HEAD~1"]);
    for key in [
        "core.fsmonitor",
        "filter.x.clean",
        "filter.x.smudge",
        "diff.external",
        "diff.x.textconv",
    ] {
        git(&root, &["config", key, &command]);
    }
    git(&root, &["config", "core.hooksPath", "hooks"]);
    let hook = format!("touch '{}'", marker.display());
    script(&root.join("hooks/post-index-change"), &hook);
    git(&root.join("sub"), &["config", "filter.y.clean", &command]);
    write(&root, "sub/.gitattributes", "* filter=y\n");
    // The same size as before, so git has to run the filter to compare.
    write(&root, "sub/readme.txt", "HELLO\n");
    write(&root, "a", "changed\n");
    // Same content with a stale stat: a diff would refresh the index, and its hook would run.
    fs::File::options()
        .write(true)
        .open(root.join("same"))
        .and_then(|file| file.set_modified(SystemTime::UNIX_EPOCH))
        .expect("an old time");

    let cli = GitCli::default();
    let read = changes::read(&cli, &root, &base, None, Trust::Untrusted).expect("the changes");
    let whole = changes::load_whole(
        &cli,
        &root,
        changes::Source::Uncommitted,
        Path::new("a"),
        Trust::Untrusted,
    )
    .expect("read");
    committing::accepted_files(&cli, &root).expect("counted");

    assert!(
        read.uncommitted
            .iter()
            .any(|file| file.path == Path::new("a")),
        "{read:#?}"
    );
    assert!(whole.is_some());
    assert_eq!(read.commits.commits.len(), 1);
    assert!(!marker.exists(), "a program of the repository ran");
}
