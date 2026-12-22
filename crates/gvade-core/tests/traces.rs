//! Reading a `gdev.event/1` trace (T19).

use std::fs;
use std::io::ErrorKind;

use gvade_core::traces::{Event, Kind, MAX_BYTES, ReadError, Round, Trace, read};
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
