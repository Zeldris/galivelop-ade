//! Reading files of a workspace (T4, done-when 7).
#![cfg_attr(not(unix), allow(dead_code, unused_imports))]

mod common;

use std::fs;
use std::path::Path;

use common::scratch;
use gvade_core::content::{BINARY_PROBE, Content, ReadError, TEXT_LIMIT, Text, read};

fn read_bytes(bytes: &[u8]) -> Content {
    let dir = scratch();
    fs::write(dir.path().join("file"), bytes).expect("the file");
    read(dir.path(), Path::new("file")).expect("the file is read")
}

fn text(bytes: &[u8]) -> Text {
    match read_bytes(bytes) {
        Content::Text(text) => text,
        other => panic!("not text: {other:?}"),
    }
}

#[test]
fn text_is_split_in_lines() {
    let text = text("one\ntwo\n\nñandú\n".as_bytes());
    assert_eq!(text.lines, ["one", "two", "", "ñandú"]);
    assert!(!text.truncated && !text.lossy);
}

#[test]
fn crlf_endings_are_removed() {
    assert_eq!(text(b"one\r\ntwo\r\n").lines, ["one", "two"]);
}

#[test]
fn a_last_line_without_newline_is_kept() {
    assert_eq!(text(b"one\ntwo").lines, ["one", "two"]);
}

#[test]
fn an_empty_file_has_no_lines() {
    let text = text(b"");
    assert!(text.lines.is_empty());
    assert!(!text.truncated && !text.lossy);
}

#[test]
fn a_utf8_byte_order_mark_is_not_part_of_the_text() {
    let text = text(b"\xef\xbb\xbfone\n");
    assert_eq!(text.lines, ["one"]);
    assert!(!text.lossy);
}

#[test]
fn a_nul_byte_in_the_probe_makes_the_file_binary_with_its_size() {
    let mut bytes = vec![b'a'; BINARY_PROBE + 100];
    bytes[BINARY_PROBE - 1] = 0;
    assert_eq!(
        read_bytes(&bytes),
        Content::Binary {
            size: bytes.len() as u64
        }
    );
}

#[test]
fn a_nul_byte_past_the_probe_does_not_make_the_file_binary() {
    let mut bytes = vec![b'a'; BINARY_PROBE + 100];
    bytes[BINARY_PROBE] = 0;
    assert_eq!(text(&bytes).lines.len(), 1);
}

#[test]
fn a_big_binary_file_reports_its_whole_size() {
    let bytes = vec![0; TEXT_LIMIT + 10];
    assert_eq!(
        read_bytes(&bytes),
        Content::Binary {
            size: TEXT_LIMIT as u64 + 10
        }
    );
}

#[test]
fn a_file_of_the_limit_is_whole() {
    let text = text(&vec![b'a'; TEXT_LIMIT]);
    assert_eq!(text.lines[0].len(), TEXT_LIMIT);
    assert!(!text.truncated);
}

#[test]
fn a_file_over_the_limit_gives_its_start_and_says_so() {
    let text = text(&vec![b'a'; TEXT_LIMIT + 1]);
    assert_eq!(text.lines[0].len(), TEXT_LIMIT);
    assert!(text.truncated && !text.lossy);
}

#[test]
fn a_character_cut_by_the_limit_is_dropped_and_is_not_lossy() {
    for (character, before) in [("é", 1), ("€", 1), ("€", 2), ("🦀", 3)] {
        let mut bytes = vec![b'a'; TEXT_LIMIT - before];
        bytes.extend_from_slice(character.as_bytes());
        bytes.extend_from_slice(b"tail");
        let text = text(&bytes);
        assert_eq!(text.lines[0].len(), TEXT_LIMIT - before, "{character}");
        assert!(text.truncated && !text.lossy, "{character} {before}");
    }
}

#[test]
fn a_crlf_cut_by_the_limit_leaves_no_carriage_return() {
    let mut bytes = vec![b'a'; TEXT_LIMIT - 1];
    bytes.extend_from_slice(b"\r\ntail");
    assert_eq!(text(&bytes).lines[0].len(), TEXT_LIMIT - 1);
}

#[test]
fn bytes_that_are_not_utf8_are_decoded_lossy_and_say_so() {
    let text = text(b"caf\xe9\nok\n");
    assert_eq!(text.lines, ["caf\u{fffd}", "ok"]);
    assert!(text.lossy && !text.truncated);
}

#[test]
fn invalid_bytes_in_a_truncated_file_are_still_lossy() {
    for at in [10, TEXT_LIMIT - 1] {
        let mut bytes = vec![b'a'; TEXT_LIMIT + 10];
        bytes[at] = 0xff;
        let text = text(&bytes);
        assert!(text.lossy && text.truncated, "at {at}");
    }
}

#[test]
fn a_missing_file_is_its_own_error() {
    let dir = scratch();
    let error = read(dir.path(), Path::new("gone/file")).expect_err("nothing there");
    assert!(matches!(error, ReadError::NotFound { .. }), "{error:?}");
}

#[test]
fn a_folder_is_refused_as_a_folder() {
    let dir = scratch();
    fs::create_dir(dir.path().join("folder")).expect("the folder");
    let error = read(dir.path(), Path::new("folder")).expect_err("a folder");
    assert!(matches!(error, ReadError::IsFolder { .. }), "{error:?}");
}

#[test]
fn a_path_climbing_out_of_the_workspace_is_refused() {
    let dir = scratch();
    let root = dir.path().join("root");
    fs::create_dir(&root).expect("the root");
    fs::write(dir.path().join("secret"), "secret").expect("the file");
    let error = read(&root, Path::new("../secret")).expect_err("outside");
    assert!(
        matches!(error, ReadError::OutsideWorkspace { .. }),
        "{error:?}"
    );
}

#[cfg(unix)]
mod unix {
    use super::*;
    use std::io;
    use std::os::unix::fs::{PermissionsExt, symlink};
    use std::process::Command;
    use std::sync::mpsc;
    use std::thread;
    use std::time::Duration;

    #[test]
    fn a_symlink_leaving_the_workspace_is_refused() {
        let dir = scratch();
        let root = dir.path().join("root");
        let outside = dir.path().join("outside");
        fs::create_dir(&root).expect("the root");
        fs::create_dir(&outside).expect("outside");
        fs::write(outside.join("secret"), "secret").expect("the file");
        symlink(outside.join("secret"), root.join("link")).expect("a link");
        symlink(&outside, root.join("folder")).expect("a link");
        for path in ["link", "folder/secret"] {
            let error = read(&root, Path::new(path)).expect_err("outside");
            assert!(
                matches!(error, ReadError::OutsideWorkspace { .. }),
                "{path}: {error:?}"
            );
        }
    }

    #[test]
    fn a_symlink_staying_inside_the_workspace_is_followed() {
        let dir = scratch();
        fs::write(dir.path().join("real"), "inside\n").expect("the file");
        symlink("real", dir.path().join("link")).expect("a link");
        // The root itself may be reached through a link.
        let alias = scratch();
        let root = alias.path().join("root");
        symlink(dir.path(), &root).expect("a link");
        let content = read(&root, Path::new("link")).expect("read");
        assert!(matches!(content, Content::Text(text) if text.lines == ["inside"]));
    }

    #[test]
    fn a_broken_symlink_is_not_found() {
        let dir = scratch();
        symlink("nothing", dir.path().join("link")).expect("a link");
        let error = read(dir.path(), Path::new("link")).expect_err("broken");
        assert!(matches!(error, ReadError::NotFound { .. }), "{error:?}");
    }

    #[test]
    fn a_pipe_is_refused_without_blocking() {
        let dir = scratch();
        let status = Command::new("mkfifo")
            .arg(dir.path().join("pipe"))
            .status()
            .expect("mkfifo runs");
        assert!(status.success());
        let root = dir.path().to_path_buf();
        let (sender, receiver) = mpsc::channel();
        thread::spawn(move || sender.send(read(&root, Path::new("pipe"))));
        let result = receiver
            .recv_timeout(Duration::from_secs(5))
            .expect("the read returns");
        let error = result.expect_err("a pipe");
        assert!(
            matches!(error, ReadError::NotARegularFile { .. }),
            "{error:?}"
        );
    }

    #[test]
    fn a_file_without_read_permission_is_unreadable() {
        let dir = scratch();
        let path = dir.path().join("locked");
        fs::write(&path, "x").expect("the file");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o0)).expect("locked");
        let error = read(dir.path(), Path::new("locked")).expect_err("run the tests without root");
        assert!(
            matches!(&error, ReadError::Unreadable { source, .. }
                if source.kind() == io::ErrorKind::PermissionDenied),
            "{error:?}"
        );
    }
}
