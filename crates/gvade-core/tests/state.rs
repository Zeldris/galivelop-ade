//! The app state file (`gvade.recent/2`, reading `/1`).
#![cfg_attr(not(unix), allow(dead_code, unused_imports))]

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use common::*;
use gvade_core::git::Head;
#[cfg(unix)]
use gvade_core::state::StateError;
use gvade_core::state::{AppState, RECENT_LIMIT, StateFile};
use gvade_core::workspace::Workspace;

fn at(seconds: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(seconds)
}

fn workspace(root: impl Into<PathBuf>, name: &str) -> Workspace {
    Workspace {
        root: root.into(),
        name: name.into(),
        head: Head::Branch("main".into()),
        uses_workflow: false,
    }
}

fn sample() -> AppState {
    let mut state = AppState::default();
    state.remember(&workspace("/work/uno", "uno"), at(10));
    let mut flow = workspace("/work/mi proyecto ñ 日本", "mi proyecto ñ 日本");
    flow.uses_workflow = true;
    state.remember(&flow, at(20));
    state.add_repos_folder("/work".into());
    state.add_repos_folder("/other place".into());
    state.open_workspace("/work/uno".into());
    state.open_workspace("/work/mi proyecto ñ 日本".into());
    state.activate(Path::new("/work/uno"));
    state
}

fn recent_names(state: &AppState) -> Vec<&str> {
    state.recent().iter().map(|e| e.name.as_str()).collect()
}

fn file_in(folder: &Path) -> StateFile {
    StateFile::at(folder.join("recent.json"))
}

fn entries(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(folder)
        .expect("the folder")
        .map(|e| {
            e.expect("an entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    names
}

#[test]
fn recent_entries_are_newest_first_and_reopening_moves_one_to_the_top() {
    let mut state = sample();
    assert_eq!(recent_names(&state), ["mi proyecto ñ 日本", "uno"]);
    state.remember(&workspace("/work/uno", "uno"), at(30));
    assert_eq!(recent_names(&state), ["uno", "mi proyecto ñ 日本"]);
    assert_eq!(state.recent()[0].last_opened, at(30));
}

#[test]
fn recent_keeps_at_most_twenty_entries() {
    assert_eq!(RECENT_LIMIT, 20);
    let mut state = AppState::default();
    for n in 0..25 {
        state.remember(&workspace(format!("/r/{n}"), &n.to_string()), at(n));
    }
    assert_eq!(state.recent().len(), 20);
    assert_eq!(state.recent()[0].name, "24");
    assert_eq!(state.recent()[19].name, "5");
}

#[test]
fn open_workspaces_keep_their_order_and_one_is_active() {
    let mut state = AppState::default();
    assert_eq!(state.active_workspace(), None);
    for path in ["/a", "/b", "/c", "/b"] {
        state.open_workspace(path.into());
    }
    assert_eq!(
        state.open_workspaces(),
        ["/a", "/b", "/c"].map(PathBuf::from)
    );
    assert_eq!(state.active_workspace(), Some(Path::new("/b")));
    state.activate(Path::new("/not-open"));
    assert_eq!(state.active_workspace(), Some(Path::new("/b")));
    // Closing the active one activates the next, or else the previous.
    state.close_workspace(Path::new("/b"));
    assert_eq!(state.active_workspace(), Some(Path::new("/c")));
    state.close_workspace(Path::new("/c"));
    assert_eq!(state.active_workspace(), Some(Path::new("/a")));
    state.close_workspace(Path::new("/a"));
    assert_eq!(state.active_workspace(), None);
}

#[test]
fn closing_another_workspace_leaves_the_active_one_and_recent() {
    let mut state = sample();
    state.close_workspace(Path::new("/work/mi proyecto ñ 日本"));
    assert_eq!(state.active_workspace(), Some(Path::new("/work/uno")));
    assert_eq!(state.recent().len(), 2);
}

#[test]
fn repos_folders_are_added_once_and_removed() {
    let mut state = sample();
    state.add_repos_folder("/work".into());
    assert_eq!(
        state.repos_folders(),
        ["/work", "/other place"].map(PathBuf::from)
    );
    state.remove_repos_folder(Path::new("/work"));
    assert_eq!(state.repos_folders(), [PathBuf::from("/other place")]);
}

#[test]
fn a_missing_file_is_an_empty_state_and_creates_nothing() {
    let scratch = scratch();
    let file = file_in(&scratch.path().join("config/gvade"));
    let loaded = file.load().expect("a state");
    assert_eq!(loaded.state, AppState::default());
    assert!(loaded.set_aside.is_none());
    assert!(entries(scratch.path()).is_empty());
}

#[test]
fn saving_creates_the_config_folder_and_loading_gives_the_state_back() {
    let scratch = scratch();
    let folder = scratch.path().join("config ñ/gvade");
    let file = file_in(&folder);
    assert!(file.save(&sample()).expect("saved").is_none());
    let loaded = file.load().expect("a state");
    assert_eq!(loaded.state, sample());
    assert!(loaded.set_aside.is_none());
    assert_eq!(entries(&folder), ["recent.json"]);
}

#[test]
fn the_file_has_the_schema_and_its_fields() {
    let scratch = scratch();
    let file = file_in(scratch.path());
    file.save(&sample()).expect("saved");
    let json: serde_json::Value =
        serde_json::from_slice(&fs::read(file.path()).expect("the file")).expect("JSON");
    assert_eq!(json["schema"], "gvade.recent/2");
    assert_eq!(json["recent"][0]["path"], "/work/mi proyecto ñ 日本");
    assert_eq!(json["recent"][0]["name"], "mi proyecto ñ 日本");
    assert_eq!(json["recent"][0]["last_opened"], 20);
    assert_eq!(json["recent"][0]["uses_workflow"], true);
    assert_eq!(json["repos_folders"][0], "/work");
    assert_eq!(json["open_workspaces"][1], "/work/mi proyecto ñ 日本");
    assert_eq!(json["active_workspace"], "/work/uno");
}

#[test]
fn saving_replaces_the_file_by_renaming_over_it() {
    let scratch = scratch();
    let file = file_in(scratch.path());
    file.save(&AppState::default()).expect("saved");
    let before = fs::read(file.path()).expect("the file");
    // A second name of the old file keeps its content only if the file is replaced, not rewritten.
    let link = scratch.path().join("old");
    fs::hard_link(file.path(), &link).expect("a hard link");
    file.save(&sample()).expect("saved again");
    assert_eq!(fs::read(&link).expect("the old file"), before);
    assert_eq!(file.load().expect("a state").state, sample());
    assert_eq!(entries(scratch.path()), ["old", "recent.json"]);
}

fn assert_set_aside(content: &[u8], reason: &str) {
    let scratch = scratch();
    let file = file_in(scratch.path());
    fs::write(file.path(), content).expect("the file");
    let loaded = file.load().expect("a state");
    assert_eq!(loaded.state, AppState::default());
    let aside = loaded.set_aside.expect("a report");
    assert_eq!(aside.moved_to, scratch.path().join("recent.json.bad"));
    assert!(aside.reason.contains(reason), "{}", aside.reason);
    assert!(aside.to_string().contains("recent.json.bad"), "{aside}");
    assert_eq!(fs::read(&aside.moved_to).expect("kept"), content);
    assert!(!file.path().exists());
}

#[test]
fn a_file_that_is_not_json_is_kept_aside_and_reported() {
    assert_set_aside(b"{not json", "line 1");
    assert_set_aside(b"\xff\xfe", "line 1");
    assert_set_aside(b"", "line 1");
}

#[test]
fn a_file_of_another_schema_is_kept_aside_and_reported() {
    assert_set_aside(
        br#"{"schema":"gvade.recent/3","things":[]}"#,
        "gvade.recent/3",
    );
    assert_set_aside(br#"{"recent":[]}"#, "schema");
}

#[test]
fn a_file_of_this_schema_with_wrong_content_is_kept_aside() {
    assert_set_aside(br#"{"schema":"gvade.recent/1","recent":7}"#, "invalid type");
}

#[test]
fn an_active_workspace_that_is_not_open_gives_way_to_the_first() {
    let scratch = scratch();
    write(
        scratch.path(),
        "recent.json",
        r#"{"schema":"gvade.recent/1","recent":[],"repos_folders":[],"open_workspaces":["/a","/b"],"active_workspace":"/z"}"#,
    );
    let loaded = file_in(scratch.path()).load().expect("a state");
    assert_eq!(loaded.state.active_workspace(), Some(Path::new("/a")));
}

#[test]
fn a_time_past_what_the_clock_holds_is_kept_aside_without_a_panic() {
    assert_set_aside(
        br#"{"schema":"gvade.recent/1","recent":[{"path":"/a","name":"a","last_opened":18446744073709551615,"uses_workflow":false}],"repos_folders":[],"open_workspaces":[],"active_workspace":null}"#,
        "time",
    );
}

#[test]
fn something_that_cannot_be_read_is_kept_aside() {
    let scratch = scratch();
    let file = file_in(scratch.path());
    fs::create_dir(file.path()).expect("a folder in the way");
    let loaded = file.load().expect("a state");
    assert!(loaded.set_aside.is_some());
    assert!(scratch.path().join("recent.json.bad").is_dir());
}

#[test]
fn an_earlier_bad_file_is_never_overwritten() {
    let scratch = scratch();
    let file = file_in(scratch.path());
    write(scratch.path(), "recent.json.bad", "first");
    write(scratch.path(), "recent.json", "second");
    let aside = file.load().expect("a state").set_aside.expect("a report");
    assert_eq!(aside.moved_to, scratch.path().join("recent.json.bad.1"));
    write(scratch.path(), "recent.json", "third");
    let aside = file.load().expect("a state").set_aside.expect("a report");
    assert_eq!(aside.moved_to, scratch.path().join("recent.json.bad.2"));
    for (name, content) in [
        ("recent.json.bad", "first"),
        ("recent.json.bad.1", "second"),
        ("recent.json.bad.2", "third"),
    ] {
        assert_eq!(
            fs::read_to_string(scratch.path().join(name)).expect("kept"),
            content
        );
    }
}

#[test]
fn saving_over_a_file_it_cannot_read_keeps_it_aside_and_says_so() {
    let scratch = scratch();
    let file = file_in(scratch.path());
    write(scratch.path(), "recent.json", r#"{"schema":"other/9"}"#);
    let aside = file.save(&sample()).expect("saved").expect("a report");
    assert_eq!(
        fs::read_to_string(&aside.moved_to).expect("kept"),
        r#"{"schema":"other/9"}"#
    );
    assert_eq!(file.load().expect("a state").state, sample());
}

#[cfg(unix)]
#[test]
fn a_folder_that_cannot_be_written_fails_and_leaves_the_files_as_they_were() {
    use std::os::unix::fs::PermissionsExt;
    let scratch = scratch();
    let file = file_in(scratch.path());
    file.save(&sample()).expect("saved");
    let good = fs::read(file.path()).expect("the file");
    let lock = |mode| fs::set_permissions(scratch.path(), fs::Permissions::from_mode(mode));

    lock(0o500).expect("locked");
    let saved = file.save(&AppState::default());
    let after = fs::read(file.path());
    lock(0o700).expect("unlocked");
    let error = saved.expect_err("read-only");
    assert!(matches!(error, StateError::Write { .. }), "{error:?}");
    assert_eq!(after.expect("the file"), good);

    write(scratch.path(), "recent.json", "junk");
    lock(0o500).expect("locked");
    let loaded = file.load();
    let saved = file.save(&sample());
    lock(0o700).expect("unlocked");
    for error in [loaded.expect_err("stuck"), saved.expect_err("stuck")] {
        assert!(matches!(error, StateError::SetAside { .. }), "{error:?}");
        assert!(error.to_string().contains("keep"), "{error}");
    }
    assert_eq!(fs::read_to_string(file.path()).expect("kept"), "junk");
}

fn round_trip(path: PathBuf) {
    let scratch = scratch();
    let file = file_in(scratch.path());
    let mut state = AppState::default();
    // Kept in whole seconds, as the file holds it.
    state.remember(
        &workspace(path.clone(), "odd"),
        at(1) + Duration::from_millis(500),
    );
    assert_eq!(state.recent()[0].last_opened, at(1));
    state.add_repos_folder(path.clone());
    state.open_workspace(path.clone());
    file.save(&state).expect("saved");
    let loaded = file.load().expect("a state");
    assert!(loaded.set_aside.is_none(), "{:?}", loaded.set_aside);
    assert_eq!(loaded.state, state);
    assert_eq!(loaded.state.active_workspace(), Some(path.as_path()));
}

#[cfg(unix)]
#[test]
fn a_path_that_is_not_utf8_survives_the_file() {
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt;
    round_trip(OsString::from_vec(b"/work/odd-\xff".to_vec()).into());
}

#[cfg(windows)]
#[test]
fn a_path_that_is_not_unicode_survives_the_file() {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    // An unpaired surrogate, which NTFS accepts in a name.
    let wide = [u16::from(b'C'), u16::from(b':'), u16::from(b'\\'), 0xd800];
    round_trip(OsString::from_wide(&wide).into());
}

#[test]
fn a_path_with_spaces_and_non_ascii_survives_the_file() {
    round_trip("/work/mi carpeta ñ 日本".into());
}

#[test]
fn the_default_location_is_in_the_config_folder() {
    let file = StateFile::in_config_dir().expect("a config folder");
    let expected = dirs::config_dir()
        .expect("a config folder")
        .join("gvade")
        .join("recent.json");
    assert_eq!(file.path(), expected);
}

#[test]
fn the_next_and_previous_open_workspace_wrap_around() {
    let mut state = AppState::default();
    for root in ["/a", "/b", "/c"] {
        state.open_workspace(root.into());
    }
    let mut seen = Vec::new();
    for _ in 0..4 {
        state.activate_next();
        seen.push(state.active_workspace().expect("active").to_path_buf());
    }
    assert_eq!(seen, ["/a", "/b", "/c", "/a"].map(PathBuf::from));
    seen.clear();
    for _ in 0..3 {
        state.activate_previous();
        seen.push(state.active_workspace().expect("active").to_path_buf());
    }
    assert_eq!(seen, ["/c", "/b", "/a"].map(PathBuf::from));
    assert_eq!(
        state.open_workspaces(),
        ["/a", "/b", "/c"].map(PathBuf::from)
    );
}

#[test]
fn cycling_with_one_workspace_or_none_active_changes_nothing() {
    let mut empty = AppState::default();
    empty.activate_next();
    empty.activate_previous();
    assert_eq!(empty, AppState::default());
    assert_eq!(empty.active_workspace(), None);
    let mut one = AppState::default();
    one.open_workspace("/a".into());
    let before = one.clone();
    one.activate_next();
    one.activate_previous();
    assert_eq!(one, before);
}

#[test]
fn the_terminal_height_survives_a_save_and_a_file_without_it_still_loads() {
    let dir = tempfile::tempdir().expect("temp");
    let file = gvade_core::state::StateFile::at(dir.path().join("recent.json"));
    std::fs::write(
        file.path(),
        r#"{"schema":"gvade.recent/2","recent":[],"repos_folders":[],"open_workspaces":[],"active_workspace":null}"#,
    )
    .expect("written");
    let loaded = file.load().expect("loads");
    assert!(loaded.set_aside.is_none());
    let mut state = loaded.state;
    assert_eq!(state.terminal_height(), None);

    state.set_terminal_height(300);
    assert!(file.save(&state).expect("saves").is_none());
    assert_eq!(file.load().expect("loads").state, state);
    assert_eq!(state.terminal_height(), Some(300));
}
