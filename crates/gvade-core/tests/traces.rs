//! Listing and reading `gdev.event/1` traces (T19).

mod common;

use std::ffi::OsString;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use gvade_core::git::GitCli;
use gvade_core::traces::{
    End, Ending, Event, Kind, MAX_BYTES, MAX_TASKS, ReadError, Round, TAIL_BYTES, Tasks, Trace,
    checkout_names, data_dir_from, list, read,
};
use serde_json::json;

const TIME: &str = "2026-11-28T18:23:34.182+00:00";

/// One line of the trace, without its newline: the common fields and `rest`.
fn line(kind: &str, turn: u64, rest: &str) -> String {
    format!(
        r#"{{"schema":"gdev.event/1","type":"{kind}","model":"m","time":"{TIME}","turn":{turn}{rest}}}"#
    )
}

fn read_bytes(bytes: &[u8]) -> Result<Trace, ReadError> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("trace.jsonl");
    fs::write(&path, bytes).unwrap();
    read(&path)
}

fn read_lines(lines: &[String]) -> Trace {
    read_bytes(format!("{}\n", lines.join("\n")).as_bytes()).unwrap()
}

fn event(kind: Kind) -> Event {
    Event {
        model: Some("m".into()),
        time: Some(TIME.into()),
        kind,
    }
}

fn kinds(trace: &Trace) -> Vec<Kind> {
    trace
        .rounds
        .iter()
        .flat_map(|round| round.events.iter().map(|event| event.kind.clone()))
        .collect()
}

fn text(value: &str) -> Option<String> {
    Some(value.to_owned())
}

fn message(value: &str) -> Kind {
    Kind::Message { text: text(value) }
}

#[test]
fn every_event_type_is_read() {
    let trace = read_lines(&[
        line("message", 1, r#","text":"hi""#),
        line(
            "action",
            1,
            r#","action":{"action":"edit","path":"mod.py"},"denied":true,"reason":"policy","kind":"edit""#,
        ),
        line("permission_request", 1, r#","kind":"read","path":"a.py""#),
        line(
            "permission_response",
            1,
            r#","kind":"read","path":"a.py","allowed":false"#,
        ),
        line("diff", 1, r#","diff":"--- a/mod.py\n","paths":["mod.py"]"#),
        line(
            "check",
            1,
            r#","exit_code":1,"output":"boom","reason":"red""#,
        ),
        line("check", 1, r#","exit_code":null,"reason":"timeout""#),
        line(
            "end",
            1,
            r#","passed":false,"rounds":3,"reason":"not_found""#,
        ),
        line("error", 1, r#","text":"failed""#),
    ]);
    assert_eq!((trace.skipped, trace.partial), (0, false));
    assert_eq!(trace.rounds[0].events[0], event(message("hi")));
    let action = json!({"action": "edit", "path": "mod.py"});
    assert_eq!(
        kinds(&trace),
        vec![
            message("hi"),
            Kind::Action {
                action: action.as_object().cloned(),
                denied: Some(true),
                reason: text("policy"),
                kind: text("edit"),
            },
            Kind::PermissionRequest {
                kind: text("read"),
                path: text("a.py"),
            },
            Kind::PermissionResponse {
                kind: text("read"),
                path: text("a.py"),
                allowed: Some(false),
            },
            Kind::Diff {
                diff: text("--- a/mod.py\n"),
                paths: Some(vec!["mod.py".into()]),
            },
            Kind::Check {
                exit_code: Some(1),
                output: text("boom"),
                reason: text("red"),
            },
            Kind::Check {
                exit_code: None,
                output: None,
                reason: text("timeout"),
            },
            Kind::End {
                passed: Some(false),
                rounds: Some(3),
                reason: text("not_found"),
            },
            Kind::Error {
                text: text("failed")
            },
        ]
    );
    assert_eq!(
        kinds(&trace)[1].action_summary(),
        Some("edit mod.py".into())
    );
    assert_eq!(kinds(&trace)[0].action_summary(), None);
}

#[test]
fn consecutive_events_of_a_turn_form_a_round_in_file_order() {
    let trace = read_lines(&[
        line("message", 1, r#","text":"a""#),
        line("message", 1, r#","text":"b""#),
        line("message", 2, r#","text":"c""#),
        line("message", 0, r#","text":"d""#),
    ]);
    let round = |turn, texts: &[&str]| Round {
        turn,
        events: texts.iter().map(|t| event(message(t))).collect(),
    };
    assert_eq!(
        trace.rounds,
        vec![round(1, &["a", "b"]), round(2, &["c"]), round(0, &["d"])]
    );
}

#[test]
fn optional_fields_may_be_missing() {
    let trace = read_lines(&[
        r#"{"schema":"gdev.event/1","type":"action","model":null,"turn":1}"#.to_owned(),
        line("diff", 1, r#","diff":"","paths":[]"#),
        line("end", 1, ""),
    ]);
    assert_eq!(trace.skipped, 0);
    assert_eq!(
        trace.rounds[0].events[0],
        Event {
            model: None,
            time: None,
            kind: Kind::Action {
                action: None,
                denied: None,
                reason: None,
                kind: None,
            },
        }
    );
    assert_eq!(
        kinds(&trace)[1..],
        [
            Kind::Diff {
                diff: text(""),
                paths: Some(vec![]),
            },
            Kind::End {
                passed: None,
                rounds: None,
                reason: None,
            },
        ]
    );
}

#[test]
fn bad_lines_are_counted_and_the_rest_is_read() {
    let mut bytes = Vec::new();
    for bad in [
        &b"not json"[..],
        b"[1]",
        b"",
        br#"{"schema":"gdev.event/1","turn":1}"#,
        br#"{"schema":"gdev.event/1","type":7,"turn":1}"#,
        br#"{"schema":"gdev.event/1","type":"message"}"#,
        b"{\"schema\":\"gdev.event/1\",\"type\":\"message\",\"turn\":1,\"text\":\"\xff\"}",
    ] {
        bytes.extend_from_slice(bad);
        bytes.push(b'\n');
    }
    bytes.extend_from_slice(line("message", 1, r#","text":"ok""#).as_bytes());
    let trace = read_bytes(&bytes).unwrap();
    assert_eq!((trace.skipped, trace.partial), (7, false));
    assert_eq!(kinds(&trace), vec![message("ok")]);
}

#[test]
fn a_half_written_last_line_is_not_a_bad_line() {
    let whole = line("message", 1, r#","text":"ok""#);
    let trace = read_bytes(format!("{whole}\n{}", &whole[..30]).as_bytes()).unwrap();
    assert_eq!((trace.skipped, trace.partial), (0, true));
    assert_eq!(kinds(&trace), vec![message("ok")]);
}

#[test]
fn an_unknown_type_keeps_its_name() {
    let trace = read_lines(&[line("thought", 2, r#","text":"hm""#)]);
    assert_eq!(trace.skipped, 0);
    assert_eq!(
        kinds(&trace),
        vec![Kind::Unknown {
            name: "thought".into()
        }]
    );
}

#[test]
fn another_schema_is_skipped() {
    let other = line("message", 1, r#","text":"no""#).replace("gdev.event/1", "gdev.event/2");
    let trace = read_lines(&[other]);
    assert_eq!((trace.skipped, trace.rounds.len()), (1, 0));
}

#[test]
fn a_file_over_the_cap_is_not_read() {
    let mut bytes = vec![b'\n'; MAX_BYTES as usize];
    assert_eq!(read_bytes(&bytes).unwrap().skipped, MAX_BYTES as usize);
    bytes.push(b'\n');
    assert_eq!(read_bytes(&bytes), Err(ReadError::TooLarge));
}

#[test]
fn a_missing_file_and_a_folder_say_why() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(
        read(&dir.path().join("none")),
        Err(ReadError::Io(ErrorKind::NotFound))
    );
    assert_eq!(read(dir.path()), Err(ReadError::NotRegularFile));
}

#[cfg(unix)]
#[test]
fn a_link_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("trace.jsonl");
    fs::write(&target, format!("{}\n", line("message", 1, ""))).unwrap();
    let link = dir.path().join("link.jsonl");
    std::os::unix::fs::symlink(&target, &link).unwrap();
    assert_eq!(read(&target).map(|trace| trace.rounds.len()), Ok(1));
    assert_eq!(read(&link), Err(ReadError::NotRegularFile));
}

/// Writes the trace of `checkout/task` under `data`, modified `seconds` after the epoch.
fn trace_at(data: &Path, checkout: &str, task: &str, seconds: u64, content: &str) -> PathBuf {
    let folder = data.join("tasks").join(checkout).join(task);
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join("trace.jsonl");
    fs::write(&path, content).unwrap();
    let file = fs::File::options().write(true).open(&path).unwrap();
    file.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(seconds))
        .unwrap();
    path
}

fn names(tasks: &Tasks) -> Vec<String> {
    tasks
        .tasks
        .iter()
        .map(|task| format!("{}/{}", task.checkout, task.name))
        .collect()
}

fn checkouts(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

fn end(rest: &str) -> String {
    format!("{}\n", line("end", 1, rest))
}

#[test]
fn the_data_folder_is_the_first_one_set() {
    let base = std::env::temp_dir();
    let xdg = base.join("xdg").into_os_string();
    let home = base.join("home");
    let from = |gvc: &str, gdev: &str, xdg: OsString| {
        data_dir_from(
            Some(gvc.into()),
            Some(gdev.into()),
            Some(xdg),
            Some(home.clone()),
        )
    };
    assert_eq!(from("a", "b", xdg.clone()), Some("a".into()));
    assert_eq!(from("", "b", xdg.clone()), Some("b".into()));
    assert_eq!(
        from("", "", xdg),
        Some(base.join("xdg").join("galivelop-code"))
    );
    let fallback = Some(home.join(".local/share/galivelop-code"));
    assert_eq!(from("", "", "relative".into()), fallback);
    assert_eq!(
        data_dir_from(None, None, None, Some(home.clone())),
        fallback
    );
    assert_eq!(data_dir_from(None, None, None, None), None);
}

#[test]
fn only_the_given_checkouts_are_listed_newest_first() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path();
    let path = trace_at(data, "a", "old", 100, "");
    trace_at(data, "b", "new", 300, "");
    trace_at(data, "a", "mid", 200, "");
    trace_at(data, "b", "tie", 200, "");
    trace_at(data, "other", "newest", 400, "");
    fs::create_dir_all(data.join("tasks/a/empty")).unwrap();
    let tasks = list(data, &checkouts(&["b", "a", "a", "gone"])).unwrap();
    assert_eq!(names(&tasks), ["b/new", "a/mid", "b/tie", "a/old"]);
    assert!(!tasks.more);
    let old = &tasks.tasks[3];
    assert_eq!(old.path, path);
    assert_eq!(
        old.modified,
        SystemTime::UNIX_EPOCH + Duration::from_secs(100)
    );
}

#[test]
fn the_oldest_tasks_over_the_cap_are_left_out() {
    let dir = tempfile::tempdir().unwrap();
    for n in 0..MAX_TASKS as u64 {
        trace_at(dir.path(), "a", &format!("t{n}"), 1000 + n, "");
    }
    let all = list(dir.path(), &checkouts(&["a"])).unwrap();
    assert_eq!((all.tasks.len(), all.more), (200, false));
    trace_at(dir.path(), "a", "older", 1, "");
    let capped = list(dir.path(), &checkouts(&["a"])).unwrap();
    assert_eq!((capped.tasks.len(), capped.more), (200, true));
    assert_eq!(capped.tasks[0].name, "t199");
    assert_eq!(capped.tasks[199].name, "t0");
}

#[test]
fn each_task_says_how_it_ended() {
    let dir = tempfile::tempdir().unwrap();
    let message = format!("{}\n", line("message", 1, r#","text":"x""#));
    let passed = end(r#","passed":true"#);
    let failed = end(r#","passed":false,"reason":"not_found""#);
    let long = message.repeat(TAIL_BYTES as usize / message.len() + 10);
    for (seconds, task, content) in [
        (6, "passed", passed.clone()),
        (5, "failed", format!("{passed}{failed}{message}{{\"cut")),
        (4, "none", message.clone()),
        (3, "long", format!("{long}{failed}")),
        (2, "early", format!("{failed}{long}")),
    ] {
        trace_at(dir.path(), "a", task, seconds, &content);
    }
    let tasks = list(dir.path(), &checkouts(&["a"])).unwrap();
    let ends: Vec<_> = tasks.tasks.into_iter().map(|task| task.end).collect();
    let not_found = End::Said(Ending {
        passed: Some(false),
        reason: text("not_found"),
    });
    let green = End::Said(Ending {
        passed: Some(true),
        reason: None,
    });
    assert_eq!(
        ends,
        [
            green,
            not_found.clone(),
            End::Missing,
            not_found,
            End::Missing
        ]
    );
}

#[test]
fn an_action_is_summed_up_with_the_target_it_has() {
    for (action, summary) in [
        (r#"{"action":"read","path":"a.py","dir":"d"}"#, "read a.py"),
        (
            r#"{"action":"grep","pattern":"fn main","dir":"src"}"#,
            "grep fn main",
        ),
        (r#"{"action":"ls","dir":"src"}"#, "ls src"),
    ] {
        let trace = read_lines(&[line("action", 1, &format!(r#","action":{action}"#))]);
        assert_eq!(kinds(&trace)[0].action_summary().as_deref(), Some(summary));
    }
}

/// Takes every permission from `path`, runs `ask` and gives them back.
#[cfg(unix)]
fn without_permissions<T>(path: &Path, ask: impl FnOnce() -> T) -> T {
    use std::os::unix::fs::PermissionsExt;
    let before = fs::metadata(path).unwrap().permissions();
    fs::set_permissions(path, fs::Permissions::from_mode(0o0)).unwrap();
    let binds = fs::File::open(path).is_err();
    let answer = binds.then(ask);
    fs::set_permissions(path, before).unwrap();
    answer.expect("run as a user that file modes bind, not as root")
}

#[cfg(unix)]
#[test]
fn a_task_folder_that_cannot_be_looked_into_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let path = trace_at(dir.path(), "a", "closed", 1, "");
    let found = without_permissions(path.parent().unwrap(), || {
        list(dir.path(), &checkouts(&["a"]))
    });
    let error = found.expect_err("the task is not dropped");
    assert_eq!(
        (error.path, error.kind),
        (path, ErrorKind::PermissionDenied)
    );
}

#[cfg(unix)]
#[test]
fn a_trace_that_cannot_be_read_is_not_a_task_without_end() {
    let dir = tempfile::tempdir().unwrap();
    let path = trace_at(dir.path(), "a", "closed", 1, &end(r#","passed":true"#));
    let found = without_permissions(&path, || list(dir.path(), &checkouts(&["a"])));
    assert_eq!(found.unwrap().tasks[0].end, End::Unreadable);
}

#[test]
fn no_tasks_folder_is_an_empty_list_and_a_file_there_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(list(dir.path(), &checkouts(&["a"])), Ok(Tasks::default()));
    fs::write(dir.path().join("tasks"), "").unwrap();
    let error = list(dir.path(), &checkouts(&["a"])).unwrap_err();
    assert_eq!(
        (error.path, error.kind),
        (dir.path().join("tasks"), ErrorKind::NotADirectory)
    );
}

#[test]
fn a_checkout_name_that_is_not_one_folder_is_ignored() {
    let dir = tempfile::tempdir().unwrap();
    trace_at(dir.path(), "a", "t", 1, "");
    // What `..`, `.` and the empty name would reach.
    for folder in ["x", "tasks/y", "tasks"] {
        let folder = dir.path().join(folder);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("trace.jsonl"), "").unwrap();
    }
    let bad = checkouts(&["..", ".", "", "a/", "a/t"]);
    assert_eq!(list(dir.path(), &bad), Ok(Tasks::default()));
}

#[cfg(unix)]
#[test]
fn links_are_not_followed() {
    use std::os::unix::fs::symlink;
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path();
    let real = trace_at(data, "a", "real", 1, "");
    let tasks = data.join("tasks");
    symlink(tasks.join("a/real"), tasks.join("a/linked_task")).unwrap();
    fs::create_dir(tasks.join("a/linked_file")).unwrap();
    symlink(&real, tasks.join("a/linked_file/trace.jsonl")).unwrap();
    symlink(tasks.join("a"), tasks.join("linked")).unwrap();
    let found = list(data, &checkouts(&["a", "linked"])).unwrap();
    assert_eq!(names(&found), ["a/real"]);
}

#[test]
fn the_checkouts_are_the_root_and_its_worktrees() {
    let dir = common::scratch();
    let root = common::repo(dir.path(), "main-repo");
    let other = dir.path().join("elsewhere/feature");
    let again = dir.path().join("again/main-repo");
    for (branch, path) in [("one", &other), ("two", &again)] {
        common::git(
            &root,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                branch,
                path.to_str().unwrap(),
            ],
        );
    }
    let git = GitCli::default();
    assert_eq!(
        checkout_names(&git, &root).unwrap(),
        ["main-repo", "feature"]
    );
    assert_eq!(
        checkout_names(&git, &other).unwrap(),
        ["feature", "main-repo"]
    );
}

#[test]
fn a_bare_entry_is_not_a_checkout() {
    let dir = common::scratch();
    let root = common::repo(dir.path(), "source");
    common::git(
        dir.path(),
        &["clone", "-q", "--bare", root.to_str().unwrap(), "store.git"],
    );
    let tree = dir.path().join("tree");
    common::git(
        &dir.path().join("store.git"),
        &["worktree", "add", "-q", "--detach", tree.to_str().unwrap()],
    );
    assert_eq!(checkout_names(&GitCli::default(), &tree).unwrap(), ["tree"]);
}
