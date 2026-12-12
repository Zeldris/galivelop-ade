//! Q-289: an operation that would write files of the trust list's git group (the hooks folder inside the tree, the
//! workflow's settings and scripts) is refused before it touches the tree, since git runs `post-checkout`,
//! `post-merge` and `reference-transaction` from the folder it has just rewritten.
#![cfg_attr(not(unix), allow(dead_code, unused_imports))]
#![cfg(unix)]

mod common;

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};

use common::{bare, commit, git, repo, scratch, try_git, write};
use gvade_core::git::branches::{BranchError, switch_branch, switch_remote_branch};
use gvade_core::git::merge::{MergeError, abort_merge, undo_merge};
use gvade_core::git::sync::{
    BringIn, Confirmation, SyncError, bring_in_protected, bring_in_upstream,
};
use gvade_core::git::{GitCli, GitError};
use gvade_core::interpreters::Lookup;
use gvade_core::job::{JobEvent, JobResult, Jobs};

/// Git without any hook, for the setup.
const NO_HOOKS: [&str; 2] = ["-c", "core.hooksPath=/dev/null"];

fn quiet(root: &Path, args: &[&str]) -> String {
    let all: Vec<&str> = NO_HOOKS.iter().chain(args).copied().collect();
    git(root, &all)
}

/// A hook that leaves `marker` behind when it runs.
fn hook(root: &Path, file: &str, marker: &Path) {
    let path = root.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(
        &path,
        format!("#!/bin/sh\necho ran > '{}'\n", marker.display()),
    )
    .unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
}

/// `root` with `core.hooksPath` set to `hooks` and a trusted, harmless `post-checkout` in it.
fn hooked(parent: &Path, hooks: &str) -> PathBuf {
    let root = repo(parent, "work");
    git(&root, &["config", "core.hooksPath", hooks]);
    write(
        &root,
        &format!("{hooks}/post-checkout"),
        "#!/bin/sh\ntrue\n",
    );
    commit(&root, "hooks");
    root
}

/// Commits `change` on a new branch `name` and comes back to `main`, running no hook.
fn branch_with(root: &Path, name: &str, change: impl FnOnce(&Path)) {
    quiet(root, &["switch", "--quiet", "-c", name]);
    change(root);
    quiet(root, &["add", "--all"]);
    quiet(root, &["commit", "--quiet", "--allow-empty", "-m", name]);
    quiet(root, &["switch", "--quiet", "main"]);
}

fn head(root: &Path) -> String {
    git(root, &["rev-parse", "HEAD"])
}

fn switch(root: &Path, name: &str) -> Result<(), BranchError> {
    switch_branch(&GitCli::default(), common::trusted(root), root, name)
}

/// The files of a refusal, after checking that the reason is the one of Q-289.
fn refused_files(error: &GitError) -> Vec<String> {
    match error {
        GitError::RunsChanged { files, .. } => {
            assert!(error.to_string().contains("from a terminal"), "{error}");
            files.clone()
        }
        other => panic!("refused for another reason: {other}"),
    }
}

fn switch_refused(root: &Path, name: &str, marker: &Path) -> Vec<String> {
    let before = head(root);
    let files = match switch(root, name) {
        Err(BranchError::Git(error)) => refused_files(&error),
        other => panic!("not refused: {other:?}"),
    };
    assert!(!marker.exists(), "a hook ran");
    assert_eq!(head(root), before);
    assert_eq!(git(root, &["branch", "--show-current"]), "main");
    files
}

#[test]
fn a_switch_adding_a_hook_is_refused_before_it_runs() {
    let dir = scratch();
    let marker = dir.path().join("marker");
    let root = hooked(dir.path(), ".githooks");
    branch_with(&root, "evil", |root| {
        hook(root, ".githooks/post-merge", &marker)
    });
    branch_with(&root, "evil2", |root| {
        hook(root, ".githooks/post-checkout", &marker)
    });
    assert_eq!(
        switch_refused(&root, "evil", &marker),
        [".githooks/post-merge"]
    );
    assert_eq!(
        switch_refused(&root, "evil2", &marker),
        [".githooks/post-checkout"]
    );
}

#[test]
fn a_removed_renamed_or_mode_only_hook_change_is_refused() {
    let dir = scratch();
    let marker = dir.path().join("marker");
    let root = hooked(dir.path(), ".githooks");
    write(&root, ".githooks/pre-push", "#!/bin/sh\ntrue\n");
    write(
        &root,
        ".githooks/helper",
        &format!("#!/bin/sh\necho ran > '{}'\n", marker.display()),
    );
    commit(&root, "more hooks");
    branch_with(&root, "removed", |root| {
        fs::remove_file(root.join(".githooks/pre-push")).unwrap()
    });
    branch_with(&root, "renamed", |root| {
        fs::rename(
            root.join(".githooks/helper"),
            root.join(".githooks/post-merge"),
        )
        .unwrap();
    });
    branch_with(&root, "mode", |root| {
        let path = root.join(".githooks/helper");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    });
    assert_eq!(
        switch_refused(&root, "removed", &marker),
        [".githooks/pre-push"]
    );
    assert_eq!(
        switch_refused(&root, "renamed", &marker),
        [".githooks/helper", ".githooks/post-merge"]
    );
    assert_eq!(switch_refused(&root, "mode", &marker), [".githooks/helper"]);
}

#[test]
fn a_switch_changing_only_other_files_goes_through() {
    let dir = scratch();
    let root = hooked(dir.path(), ".githooks");
    branch_with(&root, "plain", |root| {
        write(root, "readme.txt", "changed\n")
    });
    switch(&root, "plain").expect("switched");
    assert_eq!(git(&root, &["branch", "--show-current"]), "plain");
}

#[test]
fn hooks_outside_the_tree_or_unset_refuse_nothing() {
    for outside in [true, false] {
        let dir = scratch();
        let marker = dir.path().join("marker");
        let root = repo(dir.path(), "work");
        if outside {
            fs::create_dir_all(dir.path().join("own-hooks")).unwrap();
            let path = dir.path().join("own-hooks");
            git(&root, &["config", "core.hooksPath", path.to_str().unwrap()]);
        }
        branch_with(&root, "evil", |root| {
            hook(root, ".githooks/post-checkout", &marker)
        });
        switch(&root, "evil").expect("switched");
        assert!(!marker.exists());
    }
}

#[test]
fn a_hooks_folder_through_a_link_is_watched_where_it_leads_and_as_named() {
    let dir = scratch();
    let marker = dir.path().join("marker");
    // A link to a folder inside the tree: its target's files are hooks.
    let root = repo(dir.path(), "work");
    write(&root, "real-hooks/keep", "");
    symlink("real-hooks", root.join(".githooks")).unwrap();
    git(&root, &["config", "core.hooksPath", ".githooks"]);
    commit(&root, "linked hooks");
    branch_with(&root, "evil", |root| {
        hook(root, "real-hooks/post-checkout", &marker)
    });
    assert_eq!(
        switch_refused(&root, "evil", &marker),
        ["real-hooks/post-checkout"]
    );

    // A link inside the hooks folder: the file it leads to is a hook.
    let dir = scratch();
    let root = hooked(dir.path(), ".githooks");
    write(&root, "tools/run.sh", "#!/bin/sh\ntrue\n");
    symlink("../tools/run.sh", root.join(".githooks/post-merge")).unwrap();
    commit(&root, "linked hook");
    branch_with(&root, "evil", |root| {
        write(root, "tools/run.sh", "#!/bin/sh\nfalse\n")
    });
    assert_eq!(switch_refused(&root, "evil", &marker), ["tools/run.sh"]);

    // A link on the way that leads out of the tree, which the target replaces with a folder.
    let dir = scratch();
    let root = repo(dir.path(), "work");
    fs::create_dir_all(dir.path().join("outside/hooks")).unwrap();
    symlink(dir.path().join("outside"), root.join("tools")).unwrap();
    git(&root, &["config", "core.hooksPath", "tools/hooks"]);
    commit(&root, "hooks out of the tree");
    branch_with(&root, "evil", |root| {
        fs::remove_file(root.join("tools")).unwrap();
        hook(root, "tools/hooks/post-checkout", &marker);
    });
    assert_eq!(
        switch_refused(&root, "evil", &marker),
        ["tools", "tools/hooks/post-checkout"]
    );
}

#[test]
fn a_case_only_difference_and_odd_names_are_caught() {
    let dir = scratch();
    let marker = dir.path().join("marker");
    let root = hooked(dir.path(), ".githooks");
    branch_with(&root, "evil", |root| {
        hook(root, ".GitHooks/post-checkout", &marker)
    });
    assert_eq!(
        switch_refused(&root, "evil", &marker),
        [".GitHooks/post-checkout"]
    );

    let dir = scratch();
    let root = hooked(dir.path(), "my hooks/ganchos ñ");
    branch_with(&root, "evil", |root| {
        hook(root, "my hooks/ganchos ñ/post-merge \"x\"", &marker)
    });
    assert_eq!(
        switch_refused(&root, "evil", &marker),
        ["my hooks/ganchos ñ/post-merge \"x\""]
    );
}

#[test]
fn the_workflow_files_are_watched_only_in_a_workflow_repo() {
    let dir = scratch();
    let marker = dir.path().join("marker");
    let root = repo(dir.path(), "work");
    write(
        &root,
        ".claude/gw.json",
        "{\"protectedBranch\": \"main\"}\n",
    );
    write(&root, ".claude/gw/scripts/tool.py", "print(1)\n");
    commit(&root, "workflow");
    branch_with(&root, "evil", |root| {
        write(root, ".claude/gw/scripts/tool.py", "print(2)\n")
    });
    branch_with(&root, "settings", |root| {
        write(root, ".claude/gw.json", "{}\n")
    });
    assert_eq!(
        switch_refused(&root, "evil", &marker),
        [".claude/gw/scripts/tool.py"]
    );
    assert_eq!(
        switch_refused(&root, "settings", &marker),
        [".claude/gw.json"]
    );

    let dir = scratch();
    let root = repo(dir.path(), "work");
    branch_with(&root, "scripts", |root| {
        write(root, ".claude/gw/scripts/tool.py", "print(2)\n")
    });
    switch(&root, "scripts").expect("a plain repo runs none of them");
}

/// `root` tracking `origin/main`, and `other`, another clone of it, whose hooks are git's own.
fn pair(parent: &Path, root: PathBuf) -> PathBuf {
    let origin = bare(parent, "origin.git");
    git(
        &root,
        &["remote", "add", "origin", origin.to_str().unwrap()],
    );
    quiet(&root, &["push", "--quiet", "-u", "origin", "main"]);
    let other = repo(parent, "other");
    git(
        &other,
        &["remote", "add", "origin", origin.to_str().unwrap()],
    );
    git(&other, &["fetch", "--quiet", "origin"]);
    git(&other, &["reset", "--quiet", "--hard", "origin/main"]);
    other
}

fn publish(other: &Path, branch: &str, change: impl FnOnce(&Path)) {
    change(other);
    commit(other, "theirs");
    git(
        other,
        &["push", "--quiet", "origin", &format!("HEAD:{branch}")],
    );
}

#[test]
fn a_remote_only_branch_adding_a_hook_is_not_created_nor_switched_to() {
    let dir = scratch();
    let marker = dir.path().join("marker");
    let other = pair(dir.path(), hooked(dir.path(), ".githooks"));
    let root = dir.path().join("work");
    publish(&other, "evil", |other| {
        hook(other, ".githooks/post-checkout", &marker)
    });
    quiet(&root, &["fetch", "--quiet", "origin"]);
    let error = switch_remote_branch(
        &GitCli::default(),
        common::trusted(&root),
        &root,
        "origin",
        "evil",
    );
    let Err(BranchError::Git(error)) = error else {
        panic!("not refused: {error:?}");
    };
    assert_eq!(refused_files(&error), [".githooks/post-checkout"]);
    assert!(!marker.exists());
    assert_eq!(git(&root, &["branch", "--list", "evil"]), "");
}

fn bring(root: &Path, jobs: &Jobs, confirmed: Confirmation) -> Result<BringIn, SyncError> {
    bring_in_upstream(
        &GitCli::default(),
        common::trusted(root),
        jobs,
        root,
        &Lookup::from_env(),
        confirmed,
        |_| {},
    )
}

fn bring_refused(root: &Path, confirmed: Confirmation, marker: &Path) -> Vec<String> {
    let before = head(root);
    let files = match bring(root, &Jobs::new(), confirmed) {
        Err(SyncError::Git(error)) => refused_files(&error),
        Err(other) => panic!("refused for another reason: {other}"),
        Ok(_) => panic!("not refused"),
    };
    assert!(!marker.exists(), "a hook ran");
    assert_eq!(head(root), before);
    files
}

fn brought(root: &Path, jobs: &Jobs) {
    match bring(root, jobs, common::merge_of(root)).expect("a bring in") {
        BringIn::Started(job) => {
            let result = job.wait();
            assert!(
                result.status.is_some_and(|s| s.success()),
                "{:?}",
                result.last_lines
            );
        }
        BringIn::Diverged { .. } => panic!("diverged"),
    }
}

#[test]
fn bringing_in_an_upstream_that_adds_a_hook_is_refused_fast_forward_or_merge() {
    let dir = scratch();
    let marker = dir.path().join("marker");
    let other = pair(dir.path(), hooked(dir.path(), ".githooks"));
    let root = dir.path().join("work");
    publish(&other, "main", |other| {
        hook(other, ".githooks/post-merge", &marker)
    });
    quiet(&root, &["fetch", "--quiet", "origin"]);
    assert_eq!(
        bring_refused(&root, Confirmation::None, &marker),
        [".githooks/post-merge"]
    );
    write(&root, "mine.txt", "mine\n");
    quiet(&root, &["add", "--all"]);
    quiet(&root, &["commit", "--quiet", "-m", "mine"]);
    assert_eq!(
        bring_refused(&root, common::merge_of(&root), &marker),
        [".githooks/post-merge"]
    );
}

#[test]
fn a_hook_changed_only_on_our_side_does_not_refuse_the_merge() {
    let dir = scratch();
    let other = pair(dir.path(), hooked(dir.path(), ".githooks"));
    let root = dir.path().join("work");
    publish(&other, "main", |other| {
        write(other, "readme.txt", "theirs\n")
    });
    write(&root, ".githooks/post-checkout", "#!/bin/sh\n: ours\n");
    quiet(&root, &["add", "--all"]);
    quiet(&root, &["commit", "--quiet", "-m", "ours"]);
    quiet(&root, &["fetch", "--quiet", "origin"]);
    brought(&root, &Jobs::new());
    assert_eq!(
        fs::read_to_string(root.join("readme.txt")).unwrap(),
        "theirs\n"
    );
}

#[test]
fn undoing_a_merge_that_would_rewrite_a_hook_is_refused() {
    let dir = scratch();
    let marker = dir.path().join("marker");
    let other = pair(dir.path(), repo(dir.path(), "work"));
    let root = dir.path().join("work");
    publish(&other, "main", |other| {
        hook(other, ".githooks/post-checkout", &marker)
    });
    write(&root, "mine.txt", "mine\n");
    commit(&root, "mine");
    quiet(&root, &["fetch", "--quiet", "origin"]);
    let jobs = Jobs::new();
    // No hooks folder in the tree yet: the merge goes through.
    brought(&root, &jobs);
    git(&root, &["config", "core.hooksPath", ".githooks"]);
    let before = head(&root);
    let error = undo_merge(
        &GitCli::default(),
        common::trusted(&root),
        &jobs,
        &root,
        |_| {},
    );
    let Err(MergeError::Git(error)) = error else {
        panic!("not refused: {:?}", error.err());
    };
    assert_eq!(refused_files(&error), [".githooks/post-checkout"]);
    assert_eq!(head(&root), before);
}

#[test]
fn aborting_a_merge_that_wrote_a_hook_is_refused_and_one_that_did_not_goes_through() {
    for with_hook in [true, false] {
        let dir = scratch();
        let marker = dir.path().join("marker");
        let other = pair(dir.path(), hooked(dir.path(), ".githooks"));
        let root = dir.path().join("work");
        publish(&other, "main", |other| {
            write(other, "readme.txt", "theirs\n");
            if with_hook {
                hook(other, ".githooks/post-merge", &marker);
            }
        });
        write(&root, "readme.txt", "ours\n");
        commit(&root, "ours");
        quiet(&root, &["fetch", "--quiet", "origin"]);
        let merged = try_git(
            &root,
            &["-c", "core.hooksPath=/dev/null", "merge", "origin/main"],
        );
        assert!(!merged.status.success(), "a conflict was expected");
        let result = abort_merge(
            &GitCli::default(),
            common::trusted(&root),
            &Jobs::new(),
            &root,
            |_| {},
        );
        if with_hook {
            let Err(MergeError::Git(error)) = result else {
                panic!("not refused: {:?}", result.err());
            };
            assert_eq!(refused_files(&error), [".githooks/post-merge"]);
            assert!(root.join(".git/MERGE_HEAD").exists());
        } else {
            let done = result.expect("an abort").wait();
            assert!(
                done.status.is_some_and(|s| s.success()),
                "{:?}",
                done.last_lines
            );
            assert!(!root.join(".git/MERGE_HEAD").exists());
        }
    }
}

/// A workflow repo on `work`, whose `merge-main.py` leaves `ran` behind and refuses.
fn workflow_pair(parent: &Path, ran: &Path) -> (PathBuf, PathBuf) {
    let root = hooked(parent, ".githooks");
    write(
        &root,
        ".claude/gw.json",
        "{\"protectedBranch\": \"main\"}\n",
    );
    write(
        &root,
        ".claude/gw/scripts/merge-main.py",
        &format!(
            "open({:?}, 'w').write('ran')\nraise SystemExit(1)\n",
            ran.to_str().unwrap()
        ),
    );
    commit(&root, "workflow");
    let other = pair(parent, root);
    let root = parent.join("work");
    quiet(&root, &["switch", "--quiet", "-c", "work"]);
    (root, other)
}

fn protected(root: &Path) -> JobResult {
    bring_in_protected(
        &GitCli::default(),
        common::trusted(root),
        &Jobs::new(),
        root,
        &Lookup::from_env(),
        |_| {},
    )
    .expect("a job")
    .wait()
}

#[test]
fn the_protected_branch_is_fetched_and_checked_before_merge_main_runs() {
    let dir = scratch();
    let (ran, marker) = (dir.path().join("ran"), dir.path().join("marker"));
    let (root, other) = workflow_pair(dir.path(), &ran);
    publish(&other, "main", |other| {
        hook(other, ".githooks/post-merge", &marker)
    });
    let before = head(&root);
    let result = protected(&root);
    assert!(!result.success(), "{:?}", result.last_lines);
    let last = result.last_lines.last().expect("a reason");
    assert!(
        last.contains("from a terminal") && last.contains(".githooks/post-merge"),
        "{last}"
    );
    assert!(!ran.exists(), "merge-main.py ran");
    assert_eq!(head(&root), before);
    // Compared against what was fetched just now, not an older fetch.
    assert_eq!(git(&root, &["rev-parse", "origin/main"]), head(&other));

    let dir2 = scratch();
    let ran2 = dir2.path().join("ran");
    let (root2, other2) = workflow_pair(dir2.path(), &ran2);
    publish(&other2, "main", |other| {
        write(other, "readme.txt", "theirs\n")
    });
    protected(&root2);
    assert!(ran2.exists(), "merge-main.py did not run");
}

#[test]
fn the_protected_fetch_is_a_step_of_the_job_and_its_failure_ends_it() {
    let dir = scratch();
    let ran = dir.path().join("ran");
    let (root, _other) = workflow_pair(dir.path(), &ran);
    let gone = dir.path().join("gone.git");
    git(
        &root,
        &["remote", "set-url", "origin", gone.to_str().unwrap()],
    );
    let lines = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let seen = lines.clone();
    let result = bring_in_protected(
        &GitCli::default(),
        common::trusted(&root),
        &Jobs::new(),
        &root,
        &Lookup::from_env(),
        move |event| {
            if let JobEvent::Line(line) = event {
                seen.lock().unwrap().push(line);
            }
        },
    )
    .expect("the fetch runs as the job, not before it")
    .wait();
    assert!(!result.success());
    assert!(!ran.exists(), "merge-main.py ran");
    let lines = lines.lock().unwrap();
    assert!(
        lines.iter().any(|line| line.contains("gone.git")),
        "{lines:?}"
    );
}

/// A `git` that runs the real one, and moves `reference` to `to` in `root` the first time `when` is asked for: a
/// concurrent update landing between the check and the operation.
fn moving_git(dir: &Path, root: &Path, when: &str, reference: &str, to: &str) -> GitCli {
    let program = dir.join("moving-git");
    let flag = dir.join("moved");
    fs::write(
        &program,
        format!(
            "#!/bin/sh\nfor a in \"$@\"; do\n  if [ \"$a\" = {when} ] && [ ! -e '{flag}' ]; then\n    \
             : > '{flag}'\n    git -C '{root}' update-ref {reference} {to}\n  fi\ndone\nexec git \"$@\"\n",
            flag = flag.display(),
            root = root.display(),
        ),
    )
    .unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    common::exec_ready(&program);
    GitCli::with_program(program)
}

#[test]
fn a_branch_moved_after_its_check_is_not_switched_to() {
    let dir = scratch();
    let marker = dir.path().join("marker");
    let root = hooked(dir.path(), ".githooks");
    branch_with(&root, "plain", |root| write(root, "readme.txt", "plain\n"));
    branch_with(&root, "evil", |root| {
        hook(root, ".githooks/post-checkout", &marker)
    });
    let evil = git(&root, &["rev-parse", "evil"]);
    let client = moving_git(dir.path(), &root, "diff-tree", "refs/heads/plain", &evil);
    let result = switch_branch(&client, common::trusted(&root), &root, "plain");
    assert!(
        matches!(&result, Err(BranchError::Refused { message }) if message.contains("moved")),
        "{result:?}"
    );
    assert!(!marker.exists(), "a hook ran");
    assert_eq!(git(&root, &["branch", "--show-current"]), "main");
}

#[test]
fn an_upstream_moved_after_its_check_is_not_what_is_merged() {
    let dir = scratch();
    let other = pair(dir.path(), hooked(dir.path(), ".githooks"));
    let root = dir.path().join("work");
    publish(&other, "main", |other| {
        write(other, "readme.txt", "theirs\n")
    });
    quiet(&root, &["fetch", "--quiet", "origin"]);
    let checked = git(&root, &["rev-parse", "origin/main"]);
    let marker = dir.path().join("marker");
    publish(&other, "evil", |other| {
        hook(other, ".githooks/post-merge", &marker)
    });
    quiet(&root, &["fetch", "--quiet", "origin"]);
    let evil = git(&root, &["rev-parse", "origin/evil"]);
    let client = moving_git(
        dir.path(),
        &root,
        "merge-tree",
        "refs/remotes/origin/main",
        &evil,
    );
    let started = bring_in_upstream(
        &client,
        common::trusted(&root),
        &Jobs::new(),
        &root,
        &Lookup::from_env(),
        common::merge_of(&root),
        |_| {},
    );
    let Ok(BringIn::Started(job)) = started else {
        panic!("not started");
    };
    let result = job.wait();
    assert!(result.success(), "{:?}", result.last_lines);
    assert!(!marker.exists(), "a hook ran");
    assert_eq!(head(&root), checked);
}

#[test]
fn a_config_file_the_repo_includes_from_its_tree_is_watched() {
    let dir = scratch();
    let marker = dir.path().join("marker");
    let root = repo(dir.path(), "work");
    let monitor = dir.path().join("monitor");
    hook(dir.path(), "monitor", &marker);
    let evil = format!("[core]\n\tfsmonitor = {}\n", monitor.display());
    branch_with(&root, "evil", |root| write(root, ".gitconfig", &evil));
    branch_with(&root, "evil2", |root| write(root, "later.cfg", &evil));
    // Included only now: the setup's own git calls would run the program.
    git(&root, &["config", "include.path", "../.gitconfig"]);
    git(
        &root,
        &["config", "includeIf.onbranch:evil2.path", "../later.cfg"],
    );
    assert_eq!(switch_refused(&root, "evil", &marker), [".gitconfig"]);
    assert_eq!(switch_refused(&root, "evil2", &marker), ["later.cfg"]);
}

#[test]
fn an_include_nested_under_an_inactive_conditional_include_is_watched() {
    let dir = scratch();
    let marker = dir.path().join("marker");
    let root = repo(dir.path(), "work");
    write(&root, "evil.cfg", "[include]\n\tpath = stage2.cfg\n");
    write(&root, "stage2.cfg", "[user]\n\tname = plain\n");
    commit(&root, "config files");
    hook(dir.path(), "monitor", &marker);
    let monitor = dir.path().join("monitor");
    let evil = format!("[core]\n\tfsmonitor = {}\n", monitor.display());
    branch_with(&root, "evil", |root| write(root, "stage2.cfg", &evil));
    // Included only now: the setup's own git calls would run the program.
    git(
        &root,
        &["config", "includeIf.onbranch:evil.path", "../evil.cfg"],
    );
    assert_eq!(switch_refused(&root, "evil", &marker), ["stage2.cfg"]);
}

#[test]
fn a_switch_never_runs_the_fsmonitor_of_the_repo_config() {
    let dir = scratch();
    let marker = dir.path().join("marker");
    let root = repo(dir.path(), "work");
    branch_with(&root, "plain", |root| write(root, "readme.txt", "plain\n"));
    hook(dir.path(), "monitor", &marker);
    let monitor = dir.path().join("monitor");
    git(
        &root,
        &["config", "core.fsmonitor", monitor.to_str().unwrap()],
    );
    switch(&root, "plain").expect("a switch");
    assert!(!marker.exists(), "the fsmonitor program ran");
    let command = GitCli::default()
        .network_command(&root, &["fetch"])
        .unwrap();
    let args: Vec<_> = command.get_args().collect();
    assert!(
        args.windows(2)
            .any(|pair| pair[0] == "-c" && pair[1] == "core.fsmonitor=false"),
        "{args:?}"
    );
}
