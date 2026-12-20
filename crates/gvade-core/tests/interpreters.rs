//! Finding bash and python on a path made by the test.
#![cfg_attr(not(unix), allow(dead_code, unused_imports))]

use std::fs;
use std::path::{Path, PathBuf};

use gvade_core::interpreters::{Interpreter, Lookup, MissingInterpreter};

fn program(path: PathBuf) -> PathBuf {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, "").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    path
}

fn lookup(windows: bool, path: &[&Path]) -> Lookup {
    Lookup {
        windows,
        path: path.iter().map(|folder| folder.to_path_buf()).collect(),
        git_bash_variable: None,
    }
}

#[test]
fn python_is_python3_then_python_then_the_launcher() {
    for (windows, suffix) in [(false, ""), (true, ".exe")] {
        let dir = tempfile::tempdir().unwrap();
        let (first, second) = (dir.path().join("a"), dir.path().join("b"));
        let found = lookup(windows, &[&first, &second]);
        let py = program(first.join(format!("py{suffix}")));
        let command = found.python().unwrap();
        assert_eq!((command.program, command.args), (py, vec!["-3".into()]));
        let python = program(first.join(format!("python{suffix}")));
        assert_eq!(found.python().unwrap().program, python);
        // The name goes before the place on the path.
        let python3 = program(second.join(format!("python3{suffix}")));
        let command = found.python().unwrap();
        assert_eq!((command.program, command.args), (python3, Vec::new()));
    }
}

#[test]
fn on_windows_the_store_aliases_of_python_are_not_python() {
    let dir = tempfile::tempdir().unwrap();
    let apps = dir.path().join("Microsoft/WindowsApps");
    program(apps.join("python3.exe"));
    program(apps.join("python.exe"));
    let real = dir.path().join("Python");
    let mut found = lookup(true, &[&apps, &real]);
    assert_eq!(found.python(), Err(MissingInterpreter(Interpreter::Python)));
    let python = program(real.join("python.exe"));
    assert_eq!(found.python().unwrap().program, python);
    // The launcher installed there is a real one.
    let py = program(apps.join("py.exe"));
    found.path = vec![apps];
    assert_eq!(found.python().unwrap().program, py);
}

#[test]
fn a_missing_interpreter_is_named() {
    let dir = tempfile::tempdir().unwrap();
    for windows in [false, true] {
        let found = lookup(windows, &[dir.path()]);
        assert_eq!(found.bash(), Err(MissingInterpreter(Interpreter::Bash)));
        let error = found.python().unwrap_err();
        assert_eq!(error, MissingInterpreter(Interpreter::Python));
        assert!(error.to_string().starts_with("python was not found"));
        assert!(
            found
                .bash()
                .unwrap_err()
                .to_string()
                .starts_with("bash was not found")
        );
    }
}

#[test]
fn on_windows_bash_is_git_bash_and_never_the_first_bash_on_the_path() {
    let dir = tempfile::tempdir().unwrap();
    let system32 = dir.path().join("System32");
    program(system32.join("bash.exe"));
    let git = dir.path().join("Git");
    program(git.join("cmd/git.exe"));
    let bash = program(git.join("bin/bash.exe"));
    let mut found = lookup(true, &[&system32, &git.join("cmd")]);
    assert_eq!(found.bash().unwrap().program, bash);
    let variable = program(dir.path().join("other/bash.exe"));
    found.git_bash_variable = Some(variable.clone().into());
    assert_eq!(found.bash().unwrap().program, variable);
}

#[test]
fn relative_folders_of_the_path_are_skipped() {
    // `src` exists under the crate, the tests' folder.
    let found = lookup(false, &[Path::new(""), Path::new("src")]);
    assert!(found.python().is_err());
    assert!(found.bash().is_err());
}

#[cfg(unix)]
#[test]
fn a_file_that_cannot_be_executed_is_not_an_interpreter() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("bash"), "").unwrap();
    assert!(lookup(false, &[dir.path()]).bash().is_err());
    let bash = program(dir.path().join("bash"));
    assert_eq!(lookup(false, &[dir.path()]).bash().unwrap().program, bash);
}
