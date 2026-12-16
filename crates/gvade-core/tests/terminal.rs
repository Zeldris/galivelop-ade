//! The shell choice and the command of a place's terminal (T10, done-when 6-7). Both systems run on any machine.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use gvade_core::terminal::{
    Os, Place, TerminalError, path_lookup, shell_command, shell_command_from_env, shell_program,
};

fn vars<'a>(set: &'a [(&str, &str)]) -> impl Fn(&str) -> Option<OsString> + 'a {
    move |name| {
        set.iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| OsString::from(value))
    }
}

fn found<'a>(names: &'a [&str]) -> impl Fn(&str) -> Option<PathBuf> + 'a {
    move |name| {
        names
            .contains(&name)
            .then(|| Path::new("found").join(format!("{name}.exe")))
    }
}

#[test]
fn unix_runs_shell_else_sh() {
    let run = |set: &[(&str, &str)]| shell_program(Os::Unix, vars(set), found(&[])).unwrap();
    assert_eq!(
        run(&[("SHELL", "/usr/bin/fish")]),
        Path::new("/usr/bin/fish")
    );
    assert_eq!(run(&[("SHELL", "")]), Path::new("/bin/sh"));
    assert_eq!(run(&[]), Path::new("/bin/sh"));
}

#[test]
fn windows_prefers_pwsh_then_powershell_then_comspec() {
    let set: &[(&str, &str)] = &[("COMSPEC", "cmd.exe"), ("SHELL", "/usr/bin/fish")];
    let run = |names: &[&str]| shell_program(Os::Windows, vars(set), found(names)).unwrap();
    assert_eq!(run(&["powershell", "pwsh"]), Path::new("found/pwsh.exe"));
    assert_eq!(run(&["powershell"]), Path::new("found/powershell.exe"));
    assert_eq!(run(&[]), Path::new("cmd.exe"));
}

#[test]
fn windows_without_any_shell_is_an_error() {
    for set in [&[][..], &[("COMSPEC", "")][..]] {
        assert_eq!(
            shell_program(Os::Windows, vars(set), found(&[])),
            Err(TerminalError::NoShell)
        );
    }
}

#[test]
fn path_lookup_finds_exe_names_and_nothing_without_path() {
    let dir = tempfile::tempdir().unwrap();
    let program = dir.path().join("pwsh.exe");
    fs::write(&program, "").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let on_path = path_lookup(Os::Windows, Some(dir.path().into()));
    assert_eq!(on_path("pwsh"), Some(program));
    assert_eq!(on_path("powershell"), None);
    assert_eq!(path_lookup(Os::Windows, None)("pwsh"), None);
}

#[test]
fn command_starts_in_the_place_with_the_terminal_variables() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().to_path_buf();
    for place in [
        Place::Workspace(folder.clone()),
        Place::Session(folder.clone()),
    ] {
        let command = shell_command(&place, Os::Unix, vars(&[]), found(&[])).unwrap();
        assert_eq!(command.program, Path::new("/bin/sh"));
        assert!(command.args.is_empty());
        assert_eq!(command.cwd, folder);
        assert_eq!(
            command.env,
            [("TERM", "xterm-256color"), ("COLORTERM", "truecolor")]
                .map(|(name, value)| (OsString::from(name), OsString::from(value)))
        );
    }
    let command = shell_command_from_env(&Place::Workspace(folder.clone())).unwrap();
    assert_eq!(command.cwd, folder);
}

#[test]
fn a_missing_folder_or_a_file_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("file");
    fs::write(&file, "").unwrap();
    let run = |path: &Path| {
        shell_command(
            &Place::Session(path.to_path_buf()),
            Os::Unix,
            vars(&[]),
            found(&[]),
        )
    };
    for path in [dir.path().join("gone"), file.join("below")] {
        // Windows names a path below a file as not found too.
        assert_eq!(run(&path), Err(TerminalError::FolderNotFound { path }));
    }
    assert_eq!(
        run(&file),
        Err(TerminalError::NotAFolder { path: file.clone() })
    );
}

/// Ending a terminal's process on Windows (T10 done-when 15): the whole tree, before the backend is dropped.
#[cfg(windows)]
#[test]
fn ending_a_windows_shell_leaves_it_gone() {
    use std::io::Read;
    use std::process::{Command, Stdio};
    use std::time::Duration;

    // `ping` runs below the shell for about a minute and holds its output open.
    let mut shell = Command::new("cmd")
        .args(["/c", "ping -n 60 127.0.0.1 & rem"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawns");
    let mut output = shell.stdout.take().expect("piped");
    let mut byte = [0];
    output.read_exact(&mut byte).expect("the child runs");
    assert!(shell.try_wait().expect("looks").is_none(), "alive");
    let ended = gvade_core::terminal::end(shell.id(), Duration::from_secs(5));
    let status = shell.try_wait().expect("looks");
    // Whatever happened, nothing is left running (no panic before this).
    let _ = shell.kill();
    assert!(ended, "told as gone");
    assert!(status.is_some(), "the shell is gone");
    // Its end comes once the child is gone too.
    output.read_to_end(&mut Vec::new()).expect("reads");
    // The handle is still held, as the backend does: an ended shell is told as gone.
    assert!(gvade_core::terminal::end(shell.id(), Duration::ZERO));
}

/// Ending a terminal's process (T10 done-when 14). Unix only: the group, the hang-up and `kill -0` are unix; the
/// Windows teardown of the ConPTY is not tested here.
#[cfg(unix)]
mod ending {
    use std::io::{BufRead, BufReader};
    use std::os::unix::process::CommandExt;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    use gvade_core::terminal::end;

    /// A zombie is gone, as `end` counts it: on a loaded machine init takes a while to reap an orphan.
    fn alive(pid: u32) -> bool {
        // The state follows the name, which is in parentheses and can hold any byte.
        if let Ok(stat) = std::fs::read(format!("/proc/{pid}/stat"))
            && let Some(name_end) = stat.iter().rposition(|byte| *byte == b')')
            && let Some(b'Z' | b'X') = stat.get(name_end + 2)
        {
            return false;
        }
        // SAFETY: signal 0 only looks.
        unsafe { libc::kill(pid as libc::pid_t, 0) == 0 }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn an_ended_process_nobody_reaped_yet_is_not_alive() {
        let mut shell = Command::new("sleep")
            .arg("60")
            .process_group(0)
            .spawn()
            .expect("spawns");
        let before = alive(shell.id());
        let ended = end(shell.id(), Duration::from_secs(5));
        let after = alive(shell.id());
        let _ = shell.kill();
        let _ = shell.wait();
        assert!(before, "it ran");
        assert!(ended, "told as gone");
        assert!(!after, "a zombie is gone");
    }

    /// A shell leading its own group with a child `sleep`; `script` runs first. Returns both pids; the shell is reaped
    /// by a thread, as the terminal's reader thread does.
    fn group(script: &str) -> (u32, u32) {
        let mut shell = Command::new("sh")
            .arg("-c")
            .arg(format!("{script} sleep 60 & echo $!; wait"))
            .process_group(0)
            .stdout(Stdio::piped())
            .spawn()
            .expect("spawns");
        let mut line = String::new();
        BufReader::new(shell.stdout.take().expect("piped"))
            .read_line(&mut line)
            .expect("reads");
        let child = line.trim().parse().expect("the pid of the child");
        let pid = shell.id();
        std::thread::spawn(move || shell.wait());
        (pid, child)
    }

    #[test]
    fn the_hang_up_ends_the_shell_and_its_children_before_the_grace_is_over() {
        let (shell, child) = group("");
        let started = Instant::now();
        assert!(end(shell, Duration::from_secs(5)), "gone");
        assert!(started.elapsed() < Duration::from_secs(4), "no kill needed");
        assert!(!alive(shell), "the shell is gone");
        assert!(!alive(child), "its child is gone");
    }

    #[test]
    fn what_ignores_the_hang_up_is_killed_after_the_grace() {
        let (shell, child) = group("trap '' HUP;");
        let started = Instant::now();
        assert!(end(shell, Duration::from_millis(400)), "gone");
        assert!(started.elapsed() >= Duration::from_millis(400), "waited");
        assert!(!alive(shell), "the shell is gone");
        assert!(!alive(child), "its child is gone");
    }

    /// The kernel cuts a process name at 15 bytes: here inside the last character, so it is not UTF-8.
    #[test]
    fn a_process_whose_name_is_not_utf_8_is_ended_too() {
        let dir = tempfile::tempdir().unwrap();
        let program = dir.path().join("\u{e9}".repeat(8));
        let find = Command::new("sh").args(["-c", "command -v sleep"]).output();
        let sleep = String::from_utf8(find.expect("runs").stdout).expect("a path");
        std::os::unix::fs::symlink(sleep.trim(), &program).expect("linked");
        let mut shell = Command::new(&program)
            .arg0("sleep")
            .arg("60")
            .process_group(0)
            .spawn()
            .expect("spawns");
        let ended = end(shell.id(), Duration::from_secs(5));
        let status = shell.try_wait().expect("looks");
        let _ = shell.kill();
        let _ = shell.wait();
        assert!(ended, "told as gone");
        assert!(status.is_some(), "the oddly named process is gone");
    }

    /// An interactive shell with job control gives each job a group of its own; a job that ignores the hang-up
    /// must still be ended, as the worktree goes next.
    #[test]
    fn a_job_in_its_own_group_that_ignores_the_hang_up_is_ended_too() {
        if Command::new("bash").arg("--version").output().is_err() {
            return;
        }
        let mut command = Command::new("bash");
        command
            .arg("-c")
            .arg("set -m; trap '' HUP; (trap '' HUP; exec sleep 60) & echo $!; wait")
            .stdout(Stdio::piped());
        // SAFETY: `setsid` in the child before exec, as `portable-pty` does for the shell of a terminal.
        unsafe {
            command.pre_exec(|| {
                libc::setsid();
                Ok(())
            });
        }
        let mut shell = command.spawn().expect("spawns");
        let mut line = String::new();
        BufReader::new(shell.stdout.take().expect("piped"))
            .read_line(&mut line)
            .expect("reads");
        let job: u32 = line.trim().parse().expect("the pid of the job");
        let pid = shell.id();
        std::thread::spawn(move || shell.wait());
        assert!(alive(job), "the job runs");
        assert!(end(pid, Duration::from_millis(300)), "gone");
        std::thread::sleep(Duration::from_millis(100));
        assert!(!alive(pid), "the shell is gone");
        assert!(!alive(job), "the job is gone");
    }
}
