//! The state file written from its own thread (T44), on the real disk.

use std::fs::{self, File};
use std::time::Duration;

use gvade_core::state::{AppState, StateError, StateFile};
use gvade_core::state_writer::StateWriter;

/// How long a test waits for something that must happen.
const DEADLINE: Duration = Duration::from_secs(20);

fn state(name: &str) -> AppState {
    let mut state = AppState::default();
    state.add_repos_folder(name.into());
    state
}

#[test]
fn a_good_write_is_on_disk_and_reported() {
    let dir = tempfile::tempdir().unwrap();
    let file = StateFile::at(dir.path().join("state.json"));
    let writer = StateWriter::new(file.clone());
    let number = writer.write(state("a"));
    assert!(writer.flush(DEADLINE));
    let results = writer.take_results();
    assert!(
        matches!(results.as_slice(), [(n, Ok(None))] if *n == number),
        "{results:?}"
    );
    assert_eq!(file.load().unwrap().state, state("a"));
}

#[test]
fn a_set_aside_notice_waits_until_it_is_taken() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.json");
    fs::write(&path, "not json").unwrap();
    let writer = StateWriter::new(StateFile::at(&path));
    writer.write(state("a"));
    assert!(writer.flush(DEADLINE));
    writer.write(state("b"));
    assert!(writer.flush(DEADLINE));
    let results = writer.take_results();
    let [(1, Ok(Some(set_aside))), (2, Ok(None))] = results.as_slice() else {
        panic!("{results:?}");
    };
    assert_eq!(set_aside.moved_to, dir.path().join("state.json.bad"));
    assert_eq!(fs::read_to_string(&set_aside.moved_to).unwrap(), "not json");
}

#[test]
fn a_failed_write_is_reported_with_its_reason() {
    let dir = tempfile::tempdir().unwrap();
    // The name fits, but not with the suffix of the temporary file, on Linux and on Windows.
    let path = dir.path().join("x".repeat(250));
    let too_long = File::create(dir.path().join("x".repeat(300))).unwrap_err();
    let writer = StateWriter::new(StateFile::at(&path));
    writer.write(state("a"));
    assert!(writer.flush(DEADLINE), "a failed write is a tried one");
    let results = writer.take_results();
    let [(1, Err(StateError::Write { source, .. }))] = results.as_slice() else {
        panic!("{results:?}");
    };
    assert_eq!(source.kind(), too_long.kind(), "{source}");
    assert!(!path.exists());
}

#[test]
fn dropping_writes_the_last_state() {
    let dir = tempfile::tempdir().unwrap();
    let file = StateFile::at(dir.path().join("state.json"));
    let writer = StateWriter::new(file.clone());
    for name in ["a", "b", "c"] {
        writer.write(state(name));
    }
    drop(writer);
    assert_eq!(file.load().unwrap().state, state("c"));
}
