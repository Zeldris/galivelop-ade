//! `tools/cargo.sh`: a test run gets its own `TMPDIR` under `~/.cache` and removes it on exit, because `/tmp` has a
//! per-user quota shared with other sessions (T7, publication retro P1). The script is not used on Windows.
#![cfg_attr(not(unix), allow(dead_code, unused_imports))]
#![cfg(unix)]

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::Command;

use tempfile::TempDir;

/// Writes the `TMPDIR` it got to `$SEEN`, leaves a file in it and exits with `$FAKE_STATUS`.
const FAKE_CARGO: &str = r#"#!/bin/sh
printf '%s' "${TMPDIR-}" > "$SEEN"
case "$1" in test) : > "$TMPDIR/left-behind" || exit 99 ;; esac
exit "${FAKE_STATUS:-0}"
"#;

/// A box that runs the command with the fake cargo of `$INNER` and does not inherit the caller's `TMPDIR`.
const FAKE_DISTROBOX: &str = r#"#!/bin/sh
if [ "$1" = list ]; then echo "abc | gvade-build | Up"; exit 0; fi
unset TMPDIR
PATH="$INNER:$PATH" exec bash -c "$6"
"#;

/// What the script itself needs, linked into a `PATH` that has no cargo of the host.
const TOOLS: [&str; 6] = ["bash", "sh", "grep", "mkdir", "mktemp", "rm"];

struct Run {
    status: i32,
    seen: String,
    home: PathBuf,
    _root: TempDir,
}

fn executable(path: &Path, text: &str) {
    fs::write(path, text).expect("a fake tool");
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).expect("its mode");
}

fn find(tool: &str) -> PathBuf {
    std::env::split_paths(&std::env::var_os("PATH").expect("PATH"))
        .map(|folder| folder.join(tool))
        .find(|path| path.is_file())
        .unwrap_or_else(|| panic!("{tool} is not in PATH"))
}

fn run(arg: &str, status: i32, boxed: bool) -> Run {
    let root = tempfile::tempdir().expect("a folder");
    let home = root.path().join("home");
    let bin = root.path().join("bin");
    let inner = root.path().join("inner");
    for folder in [&home, &bin, &inner] {
        fs::create_dir(folder).expect("a folder");
    }
    for tool in TOOLS {
        symlink(find(tool), bin.join(tool)).expect("a link");
    }
    if boxed {
        executable(&bin.join("distrobox"), FAKE_DISTROBOX);
        executable(&inner.join("cargo"), FAKE_CARGO);
    } else {
        executable(&bin.join("cargo"), FAKE_CARGO);
    }
    let seen = root.path().join("seen");
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/cargo.sh");
    let exit = Command::new(bin.join("bash"))
        .arg(script)
        .arg(arg)
        .env("PATH", &bin)
        .env("HOME", &home)
        .env("TMPDIR", "/callers/tmp")
        .env("INNER", &inner)
        .env("SEEN", &seen)
        .env("FAKE_STATUS", status.to_string())
        .status()
        .expect("bash");
    Run {
        status: exit.code().expect("an exit code"),
        seen: fs::read_to_string(&seen).expect("the fake cargo ran"),
        home,
        _root: root,
    }
}

fn assert_own_tmpdir_removed(run: &Run) {
    let cache = run.home.join(".cache");
    let used = Path::new(&run.seen);
    assert_eq!(used.parent(), Some(cache.as_path()), "TMPDIR: {}", run.seen);
    assert!(!used.exists(), "{} was left behind", run.seen);
}

#[test]
fn a_test_run_uses_its_own_tmpdir_under_the_cache_and_removes_it() {
    let run = run("test", 0, false);
    assert_eq!(run.status, 0);
    assert_own_tmpdir_removed(&run);
}

#[test]
fn a_failed_test_run_keeps_its_status_and_leaves_nothing() {
    let run = run("test", 7, false);
    assert_eq!(run.status, 7);
    assert_own_tmpdir_removed(&run);
}

#[test]
fn the_box_gets_the_same_tmpdir() {
    let run = run("test", 7, true);
    assert_eq!(run.status, 7);
    assert_own_tmpdir_removed(&run);
}

#[test]
fn other_commands_keep_the_tmpdir_of_the_caller() {
    for boxed in [false, true] {
        let run = run("build", 0, boxed);
        assert_eq!(run.status, 0);
        // The fake box drops the variable, as a box that does not inherit it.
        assert_eq!(run.seen, if boxed { "" } else { "/callers/tmp" });
    }
}
