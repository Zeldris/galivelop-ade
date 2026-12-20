//! The job runner: one job per workspace, lines, cancel of the whole process group.
#![cfg_attr(not(unix), allow(dead_code, unused_imports))]

use std::process::Command;

use gvade_core::job::{JobError, Jobs};

#[test]
fn a_process_that_cannot_start_names_the_job_and_frees_the_workspace() {
    let dir = tempfile::tempdir().unwrap();
    let jobs = Jobs::new();
    let command = Command::new(dir.path().join("missing"));
    let error = jobs
        .start(dir.path(), "fetch", command, |_| {})
        .err()
        .unwrap();
    assert!(matches!(error, JobError::Spawn { .. }), "{error}");
    assert!(error.to_string().starts_with("could not start `fetch`: "));
    assert_eq!(jobs.running(dir.path()), None);
}

#[cfg(unix)]
mod unix {
    use std::path::Path;
    use std::sync::mpsc::{self, Receiver};
    use std::thread;
    use std::time::{Duration, Instant};

    use gvade_core::job::{Job, JobEvent, JobResult, LAST_LINES, MAX_LINE_BYTES};

    use super::*;

    fn sh(script: &str) -> Command {
        let mut command = Command::new("/bin/sh");
        command.args(["-c", script]);
        command
    }

    fn start(jobs: &Jobs, dir: &Path, script: &str) -> (Job, Receiver<JobEvent>) {
        let (sender, events) = mpsc::channel();
        let job = jobs
            .start(dir, "fetch", sh(script), move |event| {
                let _ = sender.send(event);
            })
            .unwrap();
        (job, events)
    }

    /// The lines and the result of a script run to its end.
    fn run(script: &str) -> (Vec<String>, JobResult) {
        let dir = tempfile::tempdir().unwrap();
        let (job, events) = start(&Jobs::new(), dir.path(), script);
        let result = job.wait();
        let lines = events
            .iter()
            .filter_map(|event| match event {
                JobEvent::Line(line) => Some(line),
                JobEvent::Done(done) => {
                    assert_eq!(done, result);
                    None
                }
            })
            .collect();
        (lines, result)
    }

    fn line(events: &Receiver<JobEvent>) -> String {
        match events.recv_timeout(Duration::from_secs(10)).unwrap() {
            JobEvent::Line(line) => line,
            other => panic!("not a line: {other:?}"),
        }
    }

    fn assert_dies(pid: &str) {
        let deadline = Instant::now() + Duration::from_secs(5);
        let alive = || {
            Command::new("/bin/sh")
                .args(["-c", &format!("kill -0 {pid} 2>/dev/null")])
                .status()
                .unwrap()
                .success()
        };
        while alive() {
            assert!(Instant::now() < deadline, "{pid} is still running");
            thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn stdout_and_stderr_keep_their_order_and_the_last_line_needs_no_newline() {
        let (lines, result) = run("echo one; echo two >&2; echo; printf three; exit 3");
        assert_eq!(lines, ["one", "two", "", "three"]);
        assert_eq!(result.last_lines, lines);
        assert_eq!(result.status.unwrap().code(), Some(3));
        assert!(!result.success() && !result.cancelled);
    }

    #[test]
    fn carriage_returns_end_progress_lines() {
        let (lines, result) = run(r"printf '10%%\r50%%\rdone\r\nnext\n'");
        assert_eq!(lines, ["10%", "50%", "done", "next"]);
        assert!(result.success());
    }

    #[test]
    fn ansi_escapes_are_stripped() {
        let (lines, _) = run(
            r"printf '\033[1;31mred\033[0m\033[K\n\033]0;title\007a\033]8;;u\033\\b\033(Bc\033=d\n\033[12'",
        );
        assert_eq!(lines, ["red", "abcd", ""]);
    }

    #[test]
    fn bytes_that_are_not_utf8_are_replaced() {
        let (lines, _) = run(r"printf 'a\377b\n'");
        assert_eq!(lines, ["a\u{fffd}b"]);
    }

    #[test]
    fn huge_output_keeps_the_last_lines_and_cuts_a_huge_line() {
        let (lines, result) = run("i=0; while [ $i -lt 3000 ]; do echo $i; i=$((i+1)); done");
        assert_eq!(lines.len(), 3000);
        assert_eq!(result.last_lines.len(), LAST_LINES);
        assert_eq!(result.last_lines.last().unwrap(), "2999");

        let (lines, _) = run("head -c 40000 /dev/zero | tr '\\0' x");
        assert_eq!(lines.concat().len(), 40000);
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0].len(), MAX_LINE_BYTES);
    }

    #[test]
    fn a_second_job_of_a_workspace_is_refused_saying_which_runs() {
        let dir = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let jobs = Jobs::new();
        let (job, _events) = start(&jobs, dir.path(), "exec sleep 30");
        // Another spelling of the same folder is the same workspace.
        let error = jobs
            .start(&dir.path().join("."), "push", sh("true"), |_| {})
            .err()
            .unwrap();
        assert!(matches!(error, JobError::Busy { .. }));
        assert_eq!(
            error.to_string(),
            "`fetch` is already running in this workspace"
        );
        assert_eq!(jobs.running(dir.path()).as_deref(), Some("fetch"));
        assert!(start(&jobs, other.path(), "true").0.wait().success());
        job.cancel();
        job.wait();
        assert!(start(&jobs, dir.path(), "true").0.wait().success());
    }

    #[test]
    fn the_done_event_can_start_the_next_job() {
        let dir = tempfile::tempdir().unwrap();
        let jobs = Jobs::new();
        let (sender, started) = mpsc::channel();
        let (next, path) = (jobs.clone(), dir.path().to_path_buf());
        jobs.start(dir.path(), "fetch", sh("true"), move |event| {
            if let JobEvent::Done(_) = event {
                sender
                    .send(next.start(&path, "merge", sh("true"), |_| {}).is_ok())
                    .unwrap();
            }
        })
        .unwrap();
        assert!(started.recv_timeout(Duration::from_secs(10)).unwrap());
    }

    #[test]
    fn cancel_kills_the_grandchildren_too() {
        let dir = tempfile::tempdir().unwrap();
        let (job, events) = start(&Jobs::new(), dir.path(), "sleep 30 & echo $!; wait");
        let grandchild = line(&events);
        job.cancel();
        let result = job.wait();
        assert!(result.cancelled && !result.success());
        assert_dies(&grandchild);
    }

    #[test]
    fn a_grandchild_holding_the_output_does_not_hold_the_job() {
        let began = Instant::now();
        let (lines, result) = run("sleep 8 & printf partial; exit 0");
        assert!(began.elapsed() < Duration::from_secs(6));
        assert_eq!(lines, ["partial"]);
        assert!(result.success());
    }

    #[test]
    fn cancel_after_the_exit_kills_what_was_left_and_changes_nothing_once_over() {
        let dir = tempfile::tempdir().unwrap();
        let (job, events) = start(&Jobs::new(), dir.path(), "sleep 30 & echo $!; exit 0");
        let grandchild = line(&events);
        // The shell has exited; the job still waits for the output the grandchild holds.
        thread::sleep(Duration::from_millis(300));
        job.cancel();
        let result = job.wait();
        assert!(result.success(), "{result:?}");
        assert_dies(&grandchild);
        job.cancel();
        assert_eq!(job.wait(), result);
    }
}
