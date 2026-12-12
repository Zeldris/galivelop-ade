//! Answering a workflow question (T37, done-when 1-5).
#![cfg_attr(not(unix), allow(dead_code, unused_imports))]

mod common;

use std::fs::{self, File, OpenOptions};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

use common::{git, init, scratch};
use gvade_core::questions::{AnswerError, Date, answer_question};
use gvade_core::workflow::SOURCE_LIMIT;
use tempfile::TempDir;

const DATE: &str = "2026-01-02";
const FILE: &str = "docs/questions.md";
const OPEN: &str = "# Questions\n\n## Q-1\n- Status: open\n- Question: Which?\n";

fn put(root: &Path, path: &str, bytes: &[u8]) {
    let full = root.join(path);
    fs::create_dir_all(full.parent().expect("a parent")).expect("the folders");
    fs::write(full, bytes).expect("the file");
}

/// A plain folder whose questions file holds `text`.
fn workspace(text: &str) -> TempDir {
    let dir = scratch();
    put(dir.path(), FILE, text.as_bytes());
    dir
}

fn answer(root: &Path, number: u64, text: &str) -> Result<(), AnswerError> {
    answer_question(root, number, text, DATE.parse().expect("a date"))
}

/// The file as the script writes it on this platform.
fn native(text: &str) -> String {
    if cfg!(windows) {
        text.replace('\n', "\r\n")
    } else {
        text.to_owned()
    }
}

fn read(root: &Path, path: &str) -> Vec<u8> {
    fs::read(root.join(path)).expect("the file")
}

/// Answers Q-`number` of a file holding `bytes`, which must be refused and left as it was.
fn refused(bytes: &[u8], number: u64) -> AnswerError {
    let dir = scratch();
    put(dir.path(), FILE, bytes);
    let error = answer(dir.path(), number, "ok").expect_err("a refusal");
    assert!(read(dir.path(), FILE) == bytes, "the file changed: {error}");
    assert_eq!(names(&dir.path().join("docs")), ["questions.md"]);
    error
}

fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(folder)
        .expect("the folder")
        .map(|entry| {
            let name = entry.expect("an entry").file_name();
            name.to_string_lossy().into_owned()
        })
        .collect();
    names.sort();
    names
}

/// [`OPEN`] once its question is answered with `text`.
fn answered(text: &str) -> String {
    native(&format!(
        "# Questions\n\n## Q-1\n- Status: answered\n- Question: Which?\n- Answer: {text}\n- Answered: {DATE}\n"
    ))
}

// ---- Done-when 1 and 3: the write, against what questions.py did

#[test]
fn the_golden_pairs_match_what_questions_py_wrote_byte_for_byte() {
    // The answers as given to the script; see the README next to the fixtures.
    let cases: [(&str, u64, &str); 7] = [
        ("middle", 2, "  use   the\tfirst\n one , or both ,; "),
        ("existing", 5, "ok,"),
        ("end", 2, "ok"),
        ("noheader", 1, "s\u{ed}: keep `it` | as **is**."),
        ("blankheader", 1, "ok"),
        ("crlf", 1, "two\r\nlines;"),
        (
            "separators",
            7,
            "a\x1cb\u{a0}c\u{3000}d\u{2028}e\u{85}f\u{200b}g ;, ;",
        ),
    ];
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/answer");
    let pairs = names(&fixtures)
        .iter()
        .filter(|name| name.ends_with(".before.md"))
        .count();
    assert_eq!(pairs, cases.len(), "a fixture is not in the table");
    for (case, number, text) in cases {
        let before = fs::read(fixtures.join(format!("{case}.before.md"))).expect("before");
        let after = fs::read_to_string(fixtures.join(format!("{case}.after.md"))).expect("after");
        let dir = scratch();
        put(dir.path(), FILE, &before);
        answer(dir.path(), number, text).unwrap_or_else(|error| panic!("{case}: {error}"));
        let written = String::from_utf8(read(dir.path(), FILE)).expect("UTF-8");
        assert_eq!(written, native(&after), "{case}");
        assert_eq!(names(&dir.path().join("docs")), ["questions.md"], "{case}");
    }
}

#[test]
fn the_configured_path_is_the_one_rewritten() {
    let dir = workspace(OPEN);
    let config = br#"{"questions": {"path": "notes/q.md"}}"#;
    put(dir.path(), ".claude/gw.json", config);
    put(dir.path(), "notes/q.md", OPEN.as_bytes());
    answer(dir.path(), 1, "ok").expect("written");
    assert_eq!(read(dir.path(), "notes/q.md"), answered("ok").as_bytes());
    assert_eq!(read(dir.path(), FILE), OPEN.as_bytes());
}

#[test]
fn absolute_paths_and_parent_steps_are_refused() {
    let outer = scratch();
    let root = outer.path().join("repo");
    put(outer.path(), "outside.md", OPEN.as_bytes());
    put(&root, FILE, OPEN.as_bytes());
    let absolute = outer.path().join("outside.md");
    let absolute = absolute.to_str().expect("UTF-8");
    for path in [absolute, "../outside.md", "docs/../docs/questions.md"] {
        let config = serde_json::json!({"questions": {"path": path}}).to_string();
        put(&root, ".claude/gw.json", config.as_bytes());
        let error = answer(&root, 1, "ok").expect_err("a refusal");
        assert!(
            matches!(error, AnswerError::OutsideRoot { .. }),
            "{path}: {error:?}"
        );
    }
    assert_eq!(read(outer.path(), "outside.md"), OPEN.as_bytes());
    assert_eq!(read(&root, FILE), OPEN.as_bytes());
}

#[cfg(unix)]
#[test]
fn a_link_that_leaves_the_workspace_is_refused() {
    let outer = scratch();
    let root = outer.path().join("repo");
    put(outer.path(), "outside.md", OPEN.as_bytes());
    fs::create_dir_all(root.join("docs")).expect("docs");
    std::os::unix::fs::symlink(outer.path().join("outside.md"), root.join(FILE)).expect("a link");
    let error = answer(&root, 1, "ok").expect_err("a refusal");
    assert!(
        matches!(error, AnswerError::OutsideRoot { .. }),
        "{error:?}"
    );
    assert_eq!(read(outer.path(), "outside.md"), OPEN.as_bytes());
}

#[cfg(unix)]
#[test]
fn a_link_inside_the_workspace_stays_a_link_and_its_target_is_written() {
    let dir = scratch();
    put(dir.path(), "notes/real.md", OPEN.as_bytes());
    fs::create_dir_all(dir.path().join("docs")).expect("docs");
    std::os::unix::fs::symlink("../notes/real.md", dir.path().join(FILE)).expect("a link");
    answer(dir.path(), 1, "ok").expect("written");
    let link = fs::symlink_metadata(dir.path().join(FILE)).expect("metadata");
    assert!(link.file_type().is_symlink());
    assert_eq!(read(dir.path(), "notes/real.md"), answered("ok").as_bytes());
}

#[test]
fn unusable_settings_are_refused_instead_of_writing_the_default_file() {
    for config in ["{", "[]", r#"{"questions": {"path": 3}}"#] {
        let dir = workspace(OPEN);
        put(dir.path(), ".claude/gw.json", config.as_bytes());
        let error = answer(dir.path(), 1, "ok").expect_err("a refusal");
        assert!(
            matches!(error, AnswerError::Config(_)),
            "{config}: {error:?}"
        );
        assert_eq!(read(dir.path(), FILE), OPEN.as_bytes());
    }
}

// ---- Done-when 2: the answer text

#[test]
fn an_empty_answer_is_refused() {
    for text in ["", "  \r\n\t ", ",", " ;,; ", "\u{a0}\x1c;"] {
        let dir = workspace(OPEN);
        let error = answer(dir.path(), 1, text).expect_err("a refusal");
        assert!(
            matches!(error, AnswerError::EmptyAnswer),
            "{text:?}: {error:?}"
        );
        assert_eq!(read(dir.path(), FILE), OPEN.as_bytes());
    }
}

#[test]
fn only_the_last_run_of_commas_and_semicolons_is_removed() {
    let dir = workspace(OPEN);
    answer(dir.path(), 1, " ,a;, ,;, ").expect("written");
    assert_eq!(read(dir.path(), FILE), answered(",a;,").as_bytes());
}

// ---- Done-when 5: refusals

#[test]
fn a_number_that_is_not_there_is_refused() {
    let error = refused(OPEN.as_bytes(), 2);
    assert!(
        matches!(&error, AnswerError::UnknownQuestion { id } if id == "Q-2"),
        "{error:?}"
    );
}

#[test]
fn an_entry_hidden_behind_a_byte_order_mark_is_not_there_as_for_the_script() {
    let error = refused("\u{feff}## Q-1\n- Status: open\n".as_bytes(), 1);
    assert!(
        matches!(error, AnswerError::UnknownQuestion { .. }),
        "{error:?}"
    );
}

#[test]
fn a_question_that_is_no_longer_open_is_refused() {
    for state in ["answered", "accepted-risk"] {
        let text = format!("## Q-0\n- Status: open\n## Q-1\n- Status: {state}\n");
        let error = refused(text.as_bytes(), 1);
        assert!(
            matches!(&error, AnswerError::NotOpen { id, status } if id == "Q-1" && status == state),
            "{error:?}"
        );
    }
}

#[test]
fn a_missing_file_is_refused_and_not_created() {
    let dir = scratch();
    let error = answer(dir.path(), 1, "ok").expect_err("a refusal");
    assert!(matches!(error, AnswerError::Missing { .. }), "{error:?}");
    assert!(!dir.path().join("docs").exists());
}

#[test]
fn a_file_that_cannot_be_read_is_refused() {
    let dir = scratch();
    fs::create_dir_all(dir.path().join(FILE)).expect("a folder in its place");
    let error = answer(dir.path(), 1, "ok").expect_err("a refusal");
    assert!(matches!(error, AnswerError::Unreadable { .. }), "{error:?}");
    assert!(dir.path().join(FILE).is_dir());
}

#[test]
fn a_file_that_is_not_utf_8_is_refused() {
    let error = refused(b"## Q-1\n- Status: open\n- Question: \xff\n", 1);
    assert!(matches!(error, AnswerError::NotUtf8 { .. }), "{error:?}");
}

#[test]
fn a_file_over_the_limit_is_refused() {
    let mut text = OPEN.to_owned();
    text.push_str(&"x".repeat(SOURCE_LIMIT + 1 - text.len()));
    let error = refused(text.as_bytes(), 1);
    assert!(matches!(error, AnswerError::TooLarge { .. }), "{error:?}");
}

/// The limit holds for the file as written, line endings of the platform included, so the card can read it again.
#[test]
fn an_answer_that_takes_the_file_over_the_limit_is_refused_and_one_that_reaches_it_is_written() {
    let padded = |length: usize| format!("{OPEN}{}", "x".repeat(length));
    let dir = workspace(&padded(1));
    answer(dir.path(), 1, "ok").expect("written");
    let longest = SOURCE_LIMIT - (read(dir.path(), FILE).len() - 1);

    let dir = workspace(&padded(longest));
    answer(dir.path(), 1, "ok").expect("up to the limit");
    assert_eq!(read(dir.path(), FILE).len(), SOURCE_LIMIT);

    let error = refused(padded(longest + 1).as_bytes(), 1);
    assert!(matches!(error, AnswerError::TooLarge { .. }), "{error:?}");
}

#[test]
fn a_repeated_id_is_refused_even_when_another_question_is_answered() {
    let text = "## Q-1\n- Status: open\n## Q-2\n- Status: open\n## Q-01\n- Status: open\n";
    let error = refused(text.as_bytes(), 2);
    assert!(
        matches!(&error, AnswerError::RepeatedId { id } if id == "Q-1"),
        "{error:?}"
    );
}

#[test]
fn an_unknown_or_absent_status_is_refused_even_when_another_question_is_answered() {
    for (line, found) in [("- Status: Open\n", "Open"), ("- Status:\n", ""), ("", "")] {
        let text = format!("## Q-1\n- Status: open\n## Q-2\n{line}");
        let error = refused(text.as_bytes(), 1);
        assert!(
            matches!(&error, AnswerError::BadStatus { id, status } if id == "Q-2" && status == found),
            "{line:?}: {error:?}"
        );
    }
}

// ---- Done-when 6: the date

#[test]
fn a_date_that_is_not_a_day_written_yyyy_mm_dd_is_refused() {
    for text in [
        "2026-01-02\n## Q-9\n- Status: open",
        "2026-01-02\n",
        " 2026-01-02",
        "2026-1-2",
        "2026/01/02",
        "+002026-01-02",
        "20260102",
        "2026-13-01",
        "2026-02-29",
        "\u{662}\u{660}\u{662}\u{666}-01-02",
        "",
    ] {
        let error = text.parse::<Date>().expect_err("a refusal");
        assert!(
            matches!(&error, AnswerError::BadDate { date } if date == text),
            "{text:?}: {error:?}"
        );
    }
}

#[test]
fn a_date_is_written_as_it_was_read() {
    for text in ["2026-01-02", "2028-02-29", "0999-12-31"] {
        assert_eq!(text.parse::<Date>().expect("a date").to_string(), text);
    }
}

/// Fourteen hours ahead of UTC and twelve behind are never on the same day, so a UTC date fails this. The test runs
/// itself again, as the time zone of a running test cannot be changed.
#[test]
fn today_is_the_day_of_the_local_time_zone() {
    const CHILD: &str = "GVADE_PRINT_TODAY";
    if std::env::var_os(CHILD).is_some() {
        println!("today={}", Date::today());
        return;
    }
    let today = |zone: &str| {
        let output = Command::new(std::env::current_exe().expect("this test"))
            .args(["--exact", "today_is_the_day_of_the_local_time_zone"])
            .arg("--nocapture")
            .env(CHILD, "1")
            .env("TZ", zone)
            .output()
            .expect("the test again");
        let said = String::from_utf8_lossy(&output.stdout).into_owned();
        let at = said.find("today=").unwrap_or_else(|| panic!("{said}")) + "today=".len();
        said[at..at + 10].parse::<Date>().expect("a date")
    };
    let ahead = today("Pacific/Kiritimati");
    let behind = today("Etc/GMT+12");
    assert!(
        ahead.to_string() > behind.to_string(),
        "{ahead} and {behind}"
    );
}

// ---- Done-when 4: atomic and locked

/// A repository whose questions file holds [`OPEN`], with the given `handoff.lockWait`.
fn locked_repo(parent: &Path, wait: u64) -> PathBuf {
    let root = init(parent, "repo");
    put(&root, FILE, OPEN.as_bytes());
    let config = format!(r#"{{"handoff": {{"lockWait": {wait}}}}}"#);
    put(&root, ".claude/gw.json", config.as_bytes());
    root
}

/// Takes the lock `questions.py` takes in the working tree at `root`.
fn hold_lock(root: &Path) -> File {
    let path = root.join(git(root, &["rev-parse", "--git-path", "gw/questions.lock"]));
    fs::create_dir_all(path.parent().expect("a parent")).expect("the folder");
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
        .expect("the lock file");
    file.try_lock().expect("the lock is free");
    file
}

fn assert_locked(root: &Path, wait: u64) {
    let started = Instant::now();
    let error = answer(root, 1, "ok").expect_err("a refusal");
    assert!(
        matches!(error, AnswerError::Locked { seconds } if seconds == wait),
        "{error:?}"
    );
    assert!(started.elapsed() >= Duration::from_secs(wait));
    assert_eq!(read(root, FILE), OPEN.as_bytes());
    assert_eq!(names(&root.join("docs")), ["questions.md"]);
}

#[test]
fn a_lock_still_held_after_the_wait_is_refused() {
    for wait in [0, 1] {
        let parent = scratch();
        let root = locked_repo(parent.path(), wait);
        let _lock = hold_lock(&root);
        assert_locked(&root, wait);
    }
}

#[test]
fn a_linked_worktree_locks_its_own_git_path() {
    let parent = scratch();
    let main = common::repo(parent.path(), "main");
    git(
        &main,
        &["worktree", "add", "--quiet", "-b", "other", "../linked"],
    );
    let linked = parent.path().join("linked");
    put(&linked, FILE, OPEN.as_bytes());
    put(
        &linked,
        ".claude/gw.json",
        br#"{"handoff": {"lockWait": 0}}"#,
    );
    let _lock = hold_lock(&linked);
    assert_locked(&linked, 0);
}

#[test]
fn a_lock_released_during_the_wait_lets_the_write_through() {
    let parent = scratch();
    let root = locked_repo(parent.path(), 30);
    let lock = hold_lock(&root);
    let writer = thread::spawn({
        let root = root.clone();
        move || answer(&root, 1, "ok")
    });
    thread::sleep(Duration::from_millis(400));
    assert!(!writer.is_finished(), "it did not wait");
    lock.unlock().expect("unlocked");
    writer.join().expect("no panic").expect("written");
    assert_eq!(read(&root, FILE), answered("ok").as_bytes());
}

#[test]
fn the_file_is_read_under_the_lock_so_a_change_made_while_waiting_is_seen() {
    let parent = scratch();
    let root = locked_repo(parent.path(), 30);
    let lock = hold_lock(&root);
    let writer = thread::spawn({
        let root = root.clone();
        move || answer(&root, 1, "mine")
    });
    thread::sleep(Duration::from_millis(500));
    let theirs = "## Q-1\n- Status: answered\n- Answer: theirs\n";
    put(&root, FILE, theirs.as_bytes());
    lock.unlock().expect("unlocked");
    let error = writer.join().expect("no panic").expect_err("a refusal");
    assert!(matches!(error, AnswerError::NotOpen { .. }), "{error:?}");
    assert_eq!(read(&root, FILE), theirs.as_bytes());
}

#[test]
fn a_lock_file_that_cannot_be_made_does_not_stop_the_write() {
    let parent = scratch();
    let root = locked_repo(parent.path(), 0);
    put(&root, ".git/gw", b"a file where the folder goes");
    answer(&root, 1, "ok").expect("written without a lock");
    assert_eq!(read(&root, FILE), answered("ok").as_bytes());
}

/// The lock is the same one the script takes, with Python's own call.
#[cfg(unix)]
#[test]
fn a_lock_taken_by_python_holds_the_write_back() {
    use std::io::{BufRead, BufReader};
    use std::process::Stdio;

    let parent = scratch();
    let root = locked_repo(parent.path(), 0);
    let path = root.join(".git/gw/questions.lock");
    fs::create_dir_all(path.parent().expect("a parent")).expect("the folder");
    let script = "import fcntl, os, sys\n\
                  fd = os.open(sys.argv[1], os.O_RDWR | os.O_CREAT, 0o644)\n\
                  fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)\n\
                  print('held', flush=True)\n\
                  sys.stdin.read()\n";
    let mut holder = Command::new("python3")
        .args(["-I", "-c", script])
        .arg(&path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("python3, which runs the workflow's scripts");
    let mut said = String::new();
    BufReader::new(holder.stdout.take().expect("a pipe"))
        .read_line(&mut said)
        .expect("a line");
    assert_eq!(said, "held\n");
    assert_locked(&root, 0);
    drop(holder.stdin.take());
    assert!(holder.wait().expect("it ends").success());
}
