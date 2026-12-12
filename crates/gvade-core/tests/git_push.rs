//! Push and push as WIP, against a bare `origin` (T11, done-when 7).
#![cfg_attr(not(unix), allow(dead_code, unused_imports))]

mod common;

#[cfg(unix)]
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc;

use common::{bare, commit, git, repo, scratch, write};
use gvade_core::git::GitCli;
use gvade_core::git::network::auth_failure;
use gvade_core::git::push::{PushError, push, push_wip};
use gvade_core::interpreters::Lookup;
use gvade_core::job::{Job, JobError, JobResult, Jobs};

fn add_remote(root: &Path, name: &str, url: &Path) {
    git(root, &["remote", "add", name, url.to_str().unwrap()]);
}

/// A repository whose `main` tracks `origin/main`, and its `origin`.
fn pair(parent: &Path) -> (PathBuf, PathBuf) {
    let origin = bare(parent, "origin.git");
    let root = repo(parent, "work");
    add_remote(&root, "origin", &origin);
    git(&root, &["push", "--quiet", "-u", "origin", "main"]);
    (root, origin)
}

/// A new branch with one commit.
fn branch(root: &Path, name: &str, message: &str) {
    git(root, &["switch", "--quiet", "-c", name]);
    write(root, "topic.txt", message);
    commit(root, message);
}

fn head(root: &Path) -> String {
    git(root, &["rev-parse", "HEAD"])
}

/// Every ref of a bare repository and its commit, sorted by name.
fn refs(origin: &Path) -> Vec<(String, String)> {
    let mut refs: Vec<_> = git(
        origin,
        &["for-each-ref", "--format=%(refname) %(objectname)"],
    )
    .lines()
    .map(|line| {
        let (name, sha) = line.split_once(' ').expect("two fields");
        (name.to_owned(), sha.to_owned())
    })
    .collect();
    refs.sort();
    refs
}

/// `before` with `name` at `sha`.
fn with(before: &[(String, String)], name: &str, sha: &str) -> Vec<(String, String)> {
    let mut after: Vec<_> = before
        .iter()
        .filter(|(other, _)| other != name)
        .cloned()
        .collect();
    after.push((name.to_owned(), sha.to_owned()));
    after.sort();
    after
}

fn upstream(root: &Path) -> String {
    git(root, &["rev-parse", "--abbrev-ref", "@{u}"])
}

fn run(root: &Path, wip: bool, lookup: &Lookup) -> Result<Job, PushError> {
    let client = GitCli::default();
    if wip {
        push_wip(
            &client,
            common::trusted(root),
            &Jobs::new(),
            root,
            lookup,
            |_| {},
        )
    } else {
        push(
            &client,
            common::trusted(root),
            &Jobs::new(),
            root,
            lookup,
            |_| {},
        )
    }
}

fn pushed(root: &Path) -> JobResult {
    run(root, false, &Lookup::from_env()).expect("a job").wait()
}

fn succeeded(result: &JobResult) {
    assert!(result.success(), "{:?}", result.last_lines);
}

fn refused(root: &Path, wip: bool) -> PushError {
    run(root, wip, &Lookup::from_env()).err().expect("refused")
}

/// The settings by which a person's git sends more, or elsewhere, than a push names.
fn widen(root: &Path) {
    git(root, &["tag", "-a", "-m", "tag", "v1"]);
    for (key, value) in [
        ("push.default", "upstream"),
        ("push.followTags", "true"),
        ("remote.origin.mirror", "true"),
        ("remote.pushDefault", "elsewhere"),
        ("branch.topic.pushRemote", "elsewhere"),
    ] {
        git(root, &["config", key, value]);
    }
}

#[test]
fn a_branch_without_upstream_goes_to_origin_under_its_name_and_tracks_it() {
    let dir = scratch();
    let (root, origin) = pair(dir.path());
    branch(&root, "topic", "work");
    widen(&root);
    let before = refs(&origin);
    succeeded(&pushed(&root));
    assert_eq!(
        refs(&origin),
        with(&before, "refs/heads/topic", &head(&root))
    );
    assert_eq!(upstream(&root), "origin/topic");
}

#[test]
fn an_upstream_of_the_same_name_is_the_destination_whatever_its_remote() {
    let dir = scratch();
    let (root, origin) = pair(dir.path());
    let second = bare(dir.path(), "second.git");
    add_remote(&root, "up", &second);
    git(&root, &["push", "--quiet", "up", "main:topic"]);
    branch(&root, "topic", "work");
    git(&root, &["branch", "--quiet", "-u", "up/topic"]);
    widen(&root);
    git(&root, &["config", "remote.up.mirror", "true"]);
    git(
        &root,
        &["config", "remote.up.push", "refs/heads/*:refs/heads/*"],
    );
    let (untouched, before) = (refs(&origin), refs(&second));
    succeeded(&pushed(&root));
    assert_eq!(
        refs(&second),
        with(&before, "refs/heads/topic", &head(&root))
    );
    assert_eq!(refs(&origin), untouched);
    assert_eq!(upstream(&root), "up/topic");
}

#[test]
fn an_upstream_of_another_name_is_left_for_origin_under_the_branch_name() {
    for tracked in ["origin/main", "up/other"] {
        let dir = scratch();
        let (root, origin) = pair(dir.path());
        let second = bare(dir.path(), "second.git");
        add_remote(&root, "up", &second);
        git(&root, &["push", "--quiet", "up", "main:other"]);
        branch(&root, "topic", "work");
        git(&root, &["branch", "--quiet", "-u", tracked]);
        widen(&root);
        let (before, untouched) = (refs(&origin), refs(&second));
        succeeded(&pushed(&root));
        assert_eq!(
            refs(&origin),
            with(&before, "refs/heads/topic", &head(&root)),
            "{tracked}"
        );
        assert_eq!(refs(&second), untouched, "{tracked}");
        assert_eq!(upstream(&root), "origin/topic", "{tracked}");
    }
}

#[test]
fn an_upstream_of_another_name_without_origin_is_refused() {
    let dir = scratch();
    let root = repo(dir.path(), "work");
    let second = bare(dir.path(), "second.git");
    add_remote(&root, "up", &second);
    git(&root, &["push", "--quiet", "up", "main:other"]);
    git(&root, &["branch", "--quiet", "-u", "up/other"]);
    let before = refs(&second);
    let error = refused(&root, false);
    assert!(
        matches!(&error, PushError::NoRemote { branch } if branch == "main"),
        "{error}"
    );
    assert_eq!(refs(&second), before);
}

#[test]
fn a_local_upstream_is_not_pushed_to() {
    let dir = scratch();
    let (root, origin) = pair(dir.path());
    branch(&root, "topic", "work");
    git(&root, &["branch", "--quiet", "-u", "main"]);
    let before = refs(&origin);
    let main = git(&root, &["rev-parse", "main"]);
    succeeded(&pushed(&root));
    assert_eq!(
        refs(&origin),
        with(&before, "refs/heads/topic", &head(&root))
    );
    assert_eq!(git(&root, &["rev-parse", "main"]), main);
}

#[test]
fn without_upstream_and_without_origin_it_is_refused() {
    let dir = scratch();
    let root = repo(dir.path(), "work");
    let error = refused(&root, false);
    assert!(
        matches!(&error, PushError::NoRemote { branch } if branch == "main"),
        "{error}"
    );
}

#[test]
fn an_upstream_that_is_not_a_branch_is_refused() {
    let dir = scratch();
    let (root, _) = pair(dir.path());
    git(&root, &["config", "branch.main.merge", "refs/tags/v1"]);
    let error = refused(&root, false);
    assert!(
        matches!(error, PushError::UnsupportedUpstream { .. }),
        "{error}"
    );
}

#[test]
fn names_that_look_like_options_or_force_are_pushed_as_names() {
    for name in ["+topic", "-topic"] {
        let dir = scratch();
        let (root, origin) = pair(dir.path());
        let reference = format!("refs/heads/{name}");
        git(&root, &["update-ref", &reference, "HEAD"]);
        git(&root, &["symbolic-ref", "HEAD", &reference]);
        let before = refs(&origin);
        succeeded(&pushed(&root));
        assert_eq!(refs(&origin), with(&before, &reference, &head(&root)));
    }
}

#[test]
fn a_detached_head_and_a_merge_in_progress_are_refused() {
    let dir = scratch();
    let (root, _) = pair(dir.path());
    git(&root, &["switch", "--quiet", "--detach"]);
    let error = refused(&root, false);
    assert!(matches!(error, PushError::Detached), "{error}");
    git(&root, &["switch", "--quiet", "main"]);
    branch(&root, "topic", "work");
    git(&root, &["switch", "--quiet", "main"]);
    git(
        &root,
        &["merge", "--quiet", "--no-ff", "--no-commit", "topic"],
    );
    let error = refused(&root, false);
    assert!(matches!(error, PushError::MergeInProgress), "{error}");
}

#[test]
fn a_non_fast_forward_is_rejected_and_nothing_is_forced() {
    let dir = scratch();
    let (root, origin) = pair(dir.path());
    write(&root, "theirs.txt", "theirs\n");
    commit(&root, "theirs");
    git(&root, &["push", "--quiet", "origin", "main"]);
    git(&root, &["reset", "--quiet", "--hard", "HEAD^"]);
    write(&root, "ours.txt", "ours\n");
    commit(&root, "ours");
    git(&root, &["config", "remote.origin.mirror", "true"]);
    let before = refs(&origin);
    let result = pushed(&root);
    assert!(!result.success());
    let said = result.last_lines.join("\n");
    assert!(said.contains("[rejected]"), "{said}");
    assert_eq!(refs(&origin), before);
}

#[cfg(unix)]
#[test]
fn the_pre_push_hook_runs_and_can_refuse() {
    use std::os::unix::fs::PermissionsExt;
    let dir = scratch();
    let (root, origin) = pair(dir.path());
    branch(&root, "topic", "work");
    write(
        &root,
        ".git/test-hooks/pre-push",
        "#!/bin/sh\necho no-push >&2\nexit 1\n",
    );
    let hook = root.join(".git/test-hooks/pre-push");
    fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
    common::exec_ready(&hook);
    git(&root, &["config", "core.hooksPath", ".git/test-hooks"]);
    let before = refs(&origin);
    let result = pushed(&root);
    assert!(!result.success());
    assert!(result.last_lines.join("\n").contains("no-push"));
    assert_eq!(refs(&origin), before);
}

#[test]
fn a_refused_key_is_an_authentication_failure() {
    let dir = scratch();
    let root = repo(dir.path(), "work");
    git(
        &root,
        &["remote", "add", "origin", "git@example.invalid:a/b"],
    );
    let ssh = "echo 'git@host: Permission denied (publickey).' >&2; false";
    git(&root, &["config", "core.sshCommand", ssh]);
    git(&root, &["config", "ssh.variant", "ssh"]);
    let result = pushed(&root);
    assert!(!result.success());
    assert!(auth_failure(&result).is_some(), "{:?}", result.last_lines);
}

#[test]
fn a_second_job_is_refused_naming_the_first() {
    let dir = scratch();
    let (root, _) = pair(dir.path());
    let client = GitCli::default();
    let jobs = Jobs::new();
    let (release, held) = mpsc::channel::<()>();
    let command = client.network_command(&root, &["--version"]).unwrap();
    let first = jobs
        .start(&root, "fetch", command, move |_| {
            let _ = held.recv();
        })
        .unwrap();
    let busy = push(
        &client,
        common::trusted(&root),
        &jobs,
        &root,
        &Lookup::from_env(),
        |_| {},
    )
    .err();
    drop(release);
    first.wait();
    let error = busy.expect("refused");
    assert!(
        matches!(&error, PushError::Job(JobError::Busy { running }) if running == "fetch"),
        "{error}"
    );
}

#[test]
fn only_a_workflow_repo_pushes_wip() {
    let dir = scratch();
    let (root, origin) = pair(dir.path());
    branch(&root, "topic", "WIP: half");
    let before = refs(&origin);
    let error = refused(&root, true);
    assert!(matches!(error, PushError::NotAWorkflowRepo), "{error}");
    assert_eq!(refs(&origin), before);
}

/// A workflow repo's pushes, with the real `push.sh`. Its python is `python3`, which Windows may not have.
#[cfg(unix)]
mod workflow {
    use std::os::unix::fs::PermissionsExt;

    use gvade_core::interpreters::{Interpreter, MissingInterpreter};
    use gvade_core::workflow::Problem;

    use super::*;

    /// A workflow repo on `main`, pushed.
    fn project(parent: &Path) -> (PathBuf, PathBuf) {
        let (root, origin) = pair(parent);
        let ours = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        for file in [
            ".claude/gw.json",
            ".claude/gw/scripts/push.sh",
            ".claude/gw/scripts/config.py",
            ".claude/gw/schema/gw.schema.json",
        ] {
            let content = fs::read_to_string(ours.join(file)).expect("the workflow's file");
            write(&root, file, &content);
        }
        write(&root, ".gitignore", "__pycache__/\n");
        commit(&root, "workflow");
        git(&root, &["push", "--quiet", "origin", "main"]);
        (root, origin)
    }

    /// What only `push.sh` says.
    fn by_script(result: &JobResult) {
        succeeded(result);
        let said = result.last_lines.join("\n");
        assert!(said.contains("push: ok: origin/"), "{said}");
    }

    #[test]
    fn the_protected_branch_is_never_pushed() {
        let dir = scratch();
        let (root, origin) = project(dir.path());
        write(&root, "new.txt", "new\n");
        commit(&root, "WIP: new");
        let before = refs(&origin);
        for wip in [false, true] {
            let error = refused(&root, wip);
            assert!(matches!(error, PushError::Protected { .. }), "{error}");
            assert!(error.to_string().contains("pull request, T12"), "{error}");
        }
        git(&root, &["switch", "--quiet", "-c", "Main"]);
        let error = refused(&root, false);
        assert!(matches!(error, PushError::Protected { .. }), "{error}");
        assert_eq!(refs(&origin), before);
    }

    #[test]
    fn push_sh_sends_only_the_branch_whatever_the_settings() {
        for tracking in ["none", "own", "protected", "protected elsewhere"] {
            let dir = scratch();
            let (root, origin) = project(dir.path());
            let second = bare(dir.path(), "second.git");
            add_remote(&root, "up", &second);
            git(&root, &["push", "--quiet", "up", "main"]);
            branch(&root, "topic", "work");
            match tracking {
                "own" => {
                    git(&root, &["push", "--quiet", "-u", "origin", "topic"]);
                    write(&root, "more.txt", "more\n");
                    commit(&root, "more");
                }
                "protected" => {
                    git(&root, &["branch", "--quiet", "-u", "origin/main"]);
                }
                "protected elsewhere" => {
                    git(&root, &["branch", "--quiet", "-u", "up/main"]);
                }
                _ => {}
            }
            widen(&root);
            let (before, untouched) = (refs(&origin), refs(&second));
            by_script(&pushed(&root));
            let after = with(&before, "refs/heads/topic", &head(&root));
            assert_eq!(refs(&origin), after, "{tracking}");
            assert_eq!(refs(&second), untouched, "{tracking}");
            assert_eq!(upstream(&root), "origin/topic", "{tracking}");
        }
    }

    #[test]
    fn another_upstream_is_pushed_with_git() {
        let dir = scratch();
        let (root, origin) = project(dir.path());
        git(&root, &["push", "--quiet", "origin", "main:other"]);
        branch(&root, "topic", "work");
        git(&root, &["branch", "--quiet", "-u", "origin/other"]);
        let before = refs(&origin);
        let result = pushed(&root);
        succeeded(&result);
        assert!(!result.last_lines.join("\n").contains("push: ok"));
        assert_eq!(
            refs(&origin),
            with(&before, "refs/heads/other", &head(&root))
        );
    }

    #[test]
    fn push_refspecs_of_origin_refuse_push_sh() {
        let dir = scratch();
        let (root, origin) = project(dir.path());
        branch(&root, "topic", "work");
        git(
            &root,
            &[
                "config",
                "remote.origin.push",
                "refs/heads/topic:refs/heads/main",
            ],
        );
        let before = refs(&origin);
        let error = refused(&root, false);
        assert!(matches!(error, PushError::PushRefspecs), "{error}");
        assert_eq!(refs(&origin), before);
    }

    #[test]
    fn names_push_sh_would_misread_are_refused() {
        for name in ["+topic", "-topic", "--wip", "refs/heads/main", "heads/main"] {
            let dir = scratch();
            let (root, origin) = project(dir.path());
            let reference = format!("refs/heads/{name}");
            git(&root, &["update-ref", &reference, "HEAD"]);
            git(&root, &["symbolic-ref", "HEAD", &reference]);
            let before = refs(&origin);
            let error = refused(&root, false);
            assert!(
                matches!(&error, PushError::UnsafeName { branch } if branch == name),
                "{name}: {error}"
            );
            assert_eq!(refs(&origin), before);
        }
    }

    #[test]
    fn wip_goes_through_push_sh_only_for_a_wip_head() {
        let dir = scratch();
        let (root, origin) = project(dir.path());
        branch(&root, "topic", "work");
        let before = refs(&origin);
        let error = refused(&root, true);
        assert!(
            matches!(&error, PushError::NotWip { subject } if subject == "work"),
            "{error}"
        );
        assert_eq!(refs(&origin), before);
        commit(&root, "WIP: half");
        widen(&root);
        git(
            &root,
            &[
                "config",
                "remote.origin.push",
                "refs/heads/topic:refs/heads/main",
            ],
        );
        let job = run(&root, true, &Lookup::from_env()).expect("a job");
        by_script(&job.wait());
        assert_eq!(
            refs(&origin),
            with(&before, "refs/heads/topic", &head(&root))
        );
    }

    #[test]
    fn settings_that_cannot_name_the_protected_branch_refuse_the_push() {
        let dir = scratch();
        let (root, origin) = project(dir.path());
        branch(&root, "topic", "WIP: half");
        write(&root, ".claude/gw.json", "{}");
        let before = refs(&origin);
        for wip in [false, true] {
            let error = refused(&root, wip);
            assert!(
                matches!(
                    &error,
                    PushError::Settings(notice)
                        if notice.problem
                            == Problem::Unparseable("`protectedBranch` is not a branch name".to_owned())
                ),
                "{error}"
            );
        }
        assert_eq!(refs(&origin), before);
    }

    #[test]
    fn a_missing_interpreter_does_not_fall_back_to_git() {
        let dir = scratch();
        let (root, origin) = project(dir.path());
        branch(&root, "topic", "work");
        let before = refs(&origin);
        let error = run(&root, false, &Lookup::default())
            .err()
            .expect("refused");
        assert!(
            matches!(
                error,
                PushError::Interpreter(MissingInterpreter(Interpreter::Bash))
            ),
            "{error}"
        );
        assert_eq!(refs(&origin), before);
    }

    /// An executable script at `folder/name`.
    fn script(folder: &Path, name: &str, body: &str) -> PathBuf {
        let path = folder.join(name);
        write(folder, name, body);
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).expect("executable");
        path
    }

    #[test]
    fn a_signed_wip_head_is_pushed_whatever_log_shows() {
        let dir = scratch();
        let (root, origin) = project(dir.path());
        // Signs anything; on `--verify`, says what gpg says before the log's own lines.
        let gpg = script(
            dir.path(),
            "fake-gpg",
            "#!/bin/sh\ncase \"$*\" in *--verify*)\n  echo 'gpg: Signature made today' >&2\n  \
             echo '[GNUPG:] GOODSIG 0 fake'\n  exit 0;;\nesac\ncat >/dev/null\n\
             echo '[GNUPG:] SIG_CREATED D 1 8 00 0 X' >&2\n\
             printf -- '-----BEGIN PGP SIGNATURE-----\\n\\nfake\\n-----END PGP SIGNATURE-----\\n'\n",
        );
        git(&root, &["config", "gpg.program", gpg.to_str().unwrap()]);
        git(&root, &["config", "log.showSignature", "true"]);
        git(&root, &["switch", "--quiet", "-c", "topic"]);
        write(&root, "topic.txt", "half\n");
        git(&root, &["add", "--all"]);
        git(&root, &["commit", "--quiet", "-S", "-m", "WIP: half"]);
        let shown = git(&root, &["log", "-1", "--format=%s"]);
        assert!(shown.starts_with("gpg: "), "{shown}");
        let before = refs(&origin);
        let job = run(&root, true, &Lookup::from_env()).expect("a job");
        by_script(&job.wait());
        assert_eq!(
            refs(&origin),
            with(&before, "refs/heads/topic", &head(&root))
        );
    }

    #[test]
    fn without_python3_by_name_push_sh_is_not_started() {
        let dir = scratch();
        let (root, origin) = project(dir.path());
        branch(&root, "topic", "WIP: half");
        let bin = dir.path().join("bin");
        let ran = dir.path().join("ran");
        let body = format!("#!/bin/sh\ntouch '{}'\n", ran.display());
        for name in ["bash", "python", "py"] {
            script(&bin, name, &body);
        }
        let lookup = Lookup {
            windows: false,
            path: vec![bin],
            git_bash_variable: None,
        };
        let before = refs(&origin);
        for wip in [false, true] {
            let error = run(&root, wip, &lookup).err().expect("refused");
            assert!(
                matches!(
                    error,
                    PushError::Interpreter(MissingInterpreter(Interpreter::Python3))
                ),
                "{error}"
            );
            assert!(
                error.to_string().contains("python3 was not found"),
                "{error}"
            );
        }
        assert!(!ran.exists());
        assert_eq!(refs(&origin), before);
    }

    #[test]
    fn an_authentication_failure_of_push_sh_is_in_the_result() {
        let dir = scratch();
        let (root, _) = project(dir.path());
        branch(&root, "topic", "work");
        let ssh = "echo 'git@host: Permission denied (publickey).' >&2; false";
        git(&root, &["config", "core.sshCommand", ssh]);
        git(&root, &["config", "ssh.variant", "ssh"]);
        git(
            &root,
            &["config", "remote.origin.url", "git@example.invalid:a/b"],
        );
        let result = pushed(&root);
        assert!(!result.success());
        assert!(auth_failure(&result).is_some(), "{:?}", result.last_lines);
    }
}
