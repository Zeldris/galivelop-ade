//! Real `git` repositories in temporary folders, isolated from the user's configuration.

// Each test binary uses its own part of these helpers.
#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use tempfile::TempDir;

/// A temporary folder that is removed when dropped.
pub fn scratch() -> TempDir {
    tempfile::tempdir().expect("a temporary folder")
}

fn command(dir: &Path, args: &[&str]) -> Command {
    let mut command = Command::new("git");
    // The tests may run inside a git hook, whose GIT_* variables point at this repository.
    for (key, _) in std::env::vars_os() {
        if key.to_string_lossy().starts_with("GIT_") {
            command.env_remove(key);
        }
    }
    command
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", dir.join(".no-global-config"))
        .env("GIT_COMMITTER_DATE", "@1700000000 +0000")
        // Some fixtures pass the 260 characters of a Windows path.
        .args(["-c", "core.longpaths=true"])
        .arg("-C")
        .arg(dir)
        .args(args);
    command
}

/// Runs `git` in `dir`, whatever its result.
pub fn try_git(dir: &Path, args: &[&str]) -> Output {
    command(dir, args).output().expect("git runs")
}

/// Runs `git` in `dir`, which must succeed, and returns its output without the final newline.
pub fn git(dir: &Path, args: &[&str]) -> String {
    let output = try_git(dir, args);
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout)
        .expect("UTF-8 output")
        .trim_end()
        .to_owned()
}

fn configure(root: &Path) {
    for (key, value) in [
        ("user.name", "Test"),
        ("user.email", "test@example.com"),
        ("commit.gpgsign", "false"),
        // For the git the code under test runs.
        ("core.longpaths", "true"),
        ("core.autocrlf", "false"),
        // Local values that win over the user's global ones when the code under test runs git.
        ("core.excludesFile", ".git/no-excludes"),
        ("core.hooksPath", ".git/no-hooks"),
    ] {
        git(root, &["config", key, value]);
    }
}

/// Creates a repository on branch `main`, with no commits, in the new folder `parent/name`.
pub fn init(parent: &Path, name: &str) -> PathBuf {
    let root = parent.join(name);
    fs::create_dir_all(&root).expect("the repository folder");
    git(&root, &["init", "--quiet", "--initial-branch=main"]);
    configure(&root);
    root
}

/// Writes `content` to `root/file`, creating its folders.
pub fn write(root: &Path, file: &str, content: &str) {
    let path = root.join(file);
    fs::create_dir_all(path.parent().expect("a parent folder")).expect("the folders");
    fs::write(path, content).expect("the file");
}

/// Stages everything and commits it.
pub fn commit(root: &Path, message: &str) {
    git(root, &["add", "--all"]);
    git(root, &["commit", "--quiet", "--allow-empty", "-m", message]);
}

/// Stages everything and commits it with the committer time `seconds` since the Unix epoch.
pub fn commit_at(root: &Path, message: &str, seconds: u64) {
    git(root, &["add", "--all"]);
    let output = command(root, &["commit", "--quiet", "--allow-empty", "-m", message])
        .env("GIT_COMMITTER_DATE", format!("@{seconds} +0000"))
        .output()
        .expect("git runs");
    assert!(output.status.success(), "git commit: {output:?}");
}

/// A repository with one commit.
pub fn repo(parent: &Path, name: &str) -> PathBuf {
    let root = init(parent, name);
    write(&root, "readme.txt", "hello\n");
    commit(&root, "first");
    root
}

/// A bare repository in `parent/name`.
pub fn bare(parent: &Path, name: &str) -> PathBuf {
    let root = parent.join(name);
    fs::create_dir_all(&root).expect("the repository folder");
    git(
        &root,
        &["init", "--quiet", "--bare", "--initial-branch=main"],
    );
    root
}

/// Asserts that two paths name the same existing file or folder, however they are spelled.
pub fn assert_same_path(left: &Path, right: &Path) {
    assert_eq!(
        fs::canonicalize(left).expect("left exists"),
        fs::canonicalize(right).expect("right exists")
    );
}

/// Makes `root` a partial clone whose missing objects git would fetch over ssh through a script that creates a marker
/// file; returns the marker's path, which exists once the script has run.
#[cfg(unix)]
pub fn promisor_that_runs_a_script(root: &Path) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let dir = root.parent().expect("a parent folder");
    let marker = dir.join("ssh-command-ran");
    let script = dir.join("ssh-command.sh");
    fs::write(
        &script,
        format!("#!/bin/sh\ntouch '{}'\nexit 1\n", marker.display()),
    )
    .expect("the script");
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).expect("executable");
    for (key, value) in [
        ("extensions.partialClone", "origin"),
        ("remote.origin.url", "ssh://example.invalid/repo"),
        ("remote.origin.promisor", "true"),
        ("protocol.ssh.allow", "always"),
        ("core.sshCommand", script.to_str().expect("a UTF-8 path")),
    ] {
        git(root, &["config", key, value]);
    }
    marker
}

/// A script just written can be "text file busy" while another test's fork still holds its write handle.
#[cfg(unix)]
pub fn exec_ready(program: &Path) {
    for _ in 0..200 {
        match Command::new(program).output() {
            Err(error) if error.kind() == std::io::ErrorKind::ExecutableFileBusy => {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            _ => return,
        }
    }
}

/// A proof that `root` is trusted, from a throwaway trust file that trusts the list the gate shows: for the tests of
/// the operations that are not about trust.
pub fn trusted(root: impl AsRef<Path>) -> gvade_core::trust::TrustProof {
    use gvade_core::trust::{GitGate, TrustStore};
    let root = root.as_ref();
    let folder = scratch();
    let store =
        TrustStore::at(folder.path().join("trust.json")).with_home(folder.path().to_owned());
    match store.git_gate(root).expect("a gate") {
        GitGate::Trusted(proof) => proof,
        GitGate::Ask(shown) => {
            store.record(&shown).expect("records the trust");
            store
                .git_gate(root)
                .expect("a gate")
                .proof()
                .expect("trusted once recorded")
        }
    }
}

/// The confirmation of a merge of what `root`'s current branch and its upstream hold now.
pub fn merge_of(root: &Path) -> gvade_core::git::sync::Confirmation {
    gvade_core::git::sync::Confirmation::Merge {
        branch: git(root, &["rev-parse", "--abbrev-ref", "HEAD"]),
        upstream: git(root, &["rev-parse", "@{u}"]),
    }
}
