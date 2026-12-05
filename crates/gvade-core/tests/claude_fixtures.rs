//! The checked-in recordings of `claude` (T6, done-when 14): their form and that they hold no private data.
//! They are made by `tools/record-claude.py`.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

use serde_json::Value;

const CASES: [&str; 17] = [
    "text",
    "read",
    "edit_allowed",
    "write_denied",
    "bash",
    "todo",
    "interrupt",
    "write_over",
    "interrupt_permission",
    "policy_cancelled",
    "max_turns",
    "notebook_edit",
    "grep",
    "glob",
    "web_fetch",
    "web_search",
    "subagent",
];

const OUTSIDE: &str = "an absolute path outside the placeholders";
/// The only absolute paths a recording may hold.
const PLACEHOLDER_ROOTS: [&str; 3] = ["/work/repo", "/home/user", "/tmp/agent"];
const PATH_KEYS: [&str; 7] = [
    "cwd",
    "file_path",
    "filePath",
    "path",
    "blocked_path",
    "notebook_path",
    "directories",
];
const UUID_PLACEHOLDER: &str = "00000000-0000-4000-8000-";
const SIGNATURE_PLACEHOLDER: &str = "signature-placeholder";

fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/claude")
}

fn lines(case: &str) -> Vec<Value> {
    let path = folder().join(format!("{case}.jsonl"));
    let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    text.lines()
        .enumerate()
        .map(|(n, line)| {
            serde_json::from_str(line).unwrap_or_else(|e| panic!("{case} line {}: {e}", n + 1))
        })
        .collect()
}

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn has_word(text: &str, word: &str) -> bool {
    text.match_indices(word).any(|(at, _)| {
        !text[..at].chars().next_back().is_some_and(is_word)
            && !text[at + word.len()..].chars().next().is_some_and(is_word)
    })
}

/// Whether some occurrence of `prefix` is followed by a name that is not the placeholder user.
fn foreign_home(text: &str, prefix: &str) -> bool {
    text.match_indices(prefix).any(|(at, _)| {
        let rest = text[at + prefix.len()..].trim_start_matches('\\');
        let name: String = rest.chars().take_while(|c| is_word(*c)).collect();
        name != "user"
    })
}

fn has_email(text: &str) -> bool {
    text.match_indices('@').any(|(at, _)| {
        let local = text[..at].chars().next_back().is_some_and(is_word);
        let domain: String = text[at + 1..]
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '.')
            .collect();
        let parts = domain.trim_end_matches('.').rsplit_once('.');
        local
            && parts.is_some_and(|(host, end)| {
                !host.is_empty() && end.len() >= 2 && end.chars().all(|c| c.is_ascii_alphabetic())
            })
    })
}

fn has_real_uuid(text: &str) -> bool {
    text.as_bytes().windows(36).any(|w| {
        w.iter().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => *b == b'-',
            _ => b.is_ascii_hexdigit(),
        }) && !w.starts_with(UUID_PLACEHOLDER.as_bytes())
    })
}

/// Whether some id of the API is not a placeholder (eight digits).
fn has_api_id(text: &str) -> bool {
    ["msg_", "toolu_", "srvtoolu_", "req_"]
        .iter()
        .any(|prefix| {
            text.match_indices(prefix).any(|(at, _)| {
                if text[..at].chars().next_back().is_some_and(is_word) {
                    return false;
                }
                let mut rest = &text[at + prefix.len()..];
                if let Some((tag, after)) = rest.split_once('_')
                    && !tag.is_empty()
                    && tag.chars().all(|c| c.is_ascii_lowercase())
                {
                    rest = after;
                }
                let id: String = rest
                    .chars()
                    .take_while(char::is_ascii_alphanumeric)
                    .collect();
                let placeholder = id.len() == 8 && id.chars().all(|c| c.is_ascii_digit());
                id.len() >= 8 && !placeholder && id.chars().any(|c| !c.is_ascii_lowercase())
            })
        })
}

fn runs<'a>(text: &'a str, also: &'static str) -> impl Iterator<Item = &'a str> {
    text.split(move |c: char| !(c.is_ascii_alphanumeric() || also.contains(c)))
}

/// A long URL-safe run, or a standard base64 one with a part between slashes that is long and mixes cases and
/// digits, so that a long path is not one.
fn has_blob(text: &str) -> bool {
    runs(text, "+_-").any(|run| run.len() >= 80)
        || runs(text, "+/").any(|run| {
            run.len() >= 40
                && run.split('/').any(|part| {
                    part.len() >= 20
                        && part.chars().any(|c| c.is_ascii_uppercase())
                        && part.chars().any(|c| c.is_ascii_lowercase())
                        && part.chars().any(|c| c.is_ascii_digit())
                })
        })
}

fn outside_placeholders(path: &str) -> bool {
    !PLACEHOLDER_ROOTS.iter().any(|root| {
        path.strip_prefix(root)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    })
}

fn is_name(c: char) -> bool {
    is_word(c) || c == '.' || c == '-'
}

/// Whether the text holds a Windows path, or a POSIX one of two parts or more outside the placeholders.
fn has_foreign_path(text: &str) -> bool {
    let drive = text.match_indices(':').any(|(at, _)| {
        let mut before = text[..at].chars().rev();
        let letter = before.next().is_some_and(|c| c.is_ascii_alphabetic());
        let alone = !before.next().is_some_and(|c| c.is_ascii_alphanumeric());
        let rest = &text[at + 1..];
        let after = match rest.strip_prefix('/') {
            Some(after) => Some(after),
            None => rest
                .starts_with('\\')
                .then(|| rest.trim_start_matches('\\')),
        };
        let named = after
            .and_then(|a| a.chars().next())
            .is_some_and(|c| is_word(c) || c == '.' || c == '$');
        letter && alone && named
    });
    // An escaped line break of JSON source would hide the path after it.
    let text = text
        .replace("\\n", " ")
        .replace("\\r", " ")
        .replace("\\t", " ");
    drive
        || text.match_indices('/').any(|(at, _)| {
            let inside = text[..at]
                .chars()
                .next_back()
                .is_some_and(|c| is_name(c) || matches!(c, '~' | '/' | '\\'));
            let end = text[at..]
                .find(|c: char| !(is_name(c) || c == '/'))
                .map_or(text.len(), |n| at + n);
            let path = &text[at..end];
            let deep = path[1..]
                .split_once('/')
                .is_some_and(|(first, _)| !first.is_empty());
            !inside && deep && outside_placeholders(path)
        })
}

/// Why a text of a fixture is private, or `None`.
fn leak(text: &str, user: Option<&str>) -> Option<&'static str> {
    if foreign_home(text, "/home/") || text.contains("/Users/") {
        return Some("a home path");
    }
    if foreign_home(text, "\\Users\\") {
        return Some("a Windows home path");
    }
    if text.contains("/tmp/claude-") {
        return Some("a temporary path of the recording machine");
    }
    if has_email(text) {
        return Some("an e-mail address");
    }
    if has_real_uuid(text) {
        return Some("a real UUID");
    }
    if user.is_some_and(|name| has_word(text, name)) {
        return Some("the user name");
    }
    if has_api_id(text) {
        return Some("an API id");
    }
    if has_blob(text) {
        return Some("an opaque blob");
    }
    if has_foreign_path(text) {
        return Some(OUTSIDE);
    }
    None
}

fn current_user() -> Option<String> {
    std::env::var("USER")
        .or_else(|_| std::env::var("USERNAME"))
        .ok()
        .filter(|name| name.len() > 2 && name != "user" && name != "root")
}

const DELTA_FIELDS: [&str; 3] = ["text", "thinking", "partial_json"];

/// Every string of a value, keys included, with the key it sits under.
fn strings<'a>(value: &'a Value, key: &'a str, found: &mut Vec<(&'a str, &'a str)>) {
    match value {
        Value::Object(map) => {
            for (name, inner) in map {
                found.push(("", name));
                strings(inner, name, found);
            }
        }
        Value::Array(items) => items.iter().for_each(|v| strings(v, key, found)),
        Value::String(text) => found.push((key, text)),
        _ => {}
    }
}

/// Why the records of a fixture are private, or `None`. The decoded strings are judged, and the streamed deltas of
/// a block as one text, since a secret or a placeholder can be split between them.
fn record_leak(records: &[Value], user: Option<&str>) -> Option<&'static str> {
    let mut records = records.to_vec();
    let mut blocks: Vec<(&str, String)> = Vec::new();
    let mut open: Vec<(u64, usize)> = Vec::new();
    for record in &mut records {
        let Some(event) = record["line"].get_mut("event") else {
            continue;
        };
        let index = event["index"].as_u64().unwrap_or(0);
        if matches!(
            event["type"].as_str(),
            Some("content_block_start" | "content_block_stop")
        ) {
            open.retain(|(i, _)| *i != index);
        }
        let Some(delta) = event.get_mut("delta").and_then(Value::as_object_mut) else {
            continue;
        };
        for field in DELTA_FIELDS {
            if !delta.get(field).is_some_and(Value::is_string) {
                continue;
            }
            let Some(Value::String(piece)) = delta.remove(field) else {
                continue;
            };
            match open
                .iter()
                .find(|(i, b)| *i == index && blocks[*b].0 == field)
            {
                Some((_, block)) => blocks[*block].1.push_str(&piece),
                None => {
                    open.retain(|(i, _)| *i != index);
                    open.push((index, blocks.len()));
                    blocks.push((field, piece));
                }
            }
        }
    }
    let mut found = Vec::new();
    records.iter().for_each(|r| strings(r, "", &mut found));
    found.extend(blocks.iter().map(|(field, text)| (*field, text.as_str())));
    found.into_iter().find_map(|(key, text)| {
        let outside =
            PATH_KEYS.contains(&key) && text.starts_with('/') && outside_placeholders(text);
        leak(text, user).or(outside.then_some(OUTSIDE))
    })
}

fn signatures<'a>(value: &'a Value, found: &mut Vec<&'a str>) {
    match value {
        Value::Object(map) => {
            for (key, inner) in map {
                match inner.as_str() {
                    Some(text) if key == "signature" && !text.is_empty() => found.push(text),
                    _ => signatures(inner, found),
                }
            }
        }
        Value::Array(items) => items.iter().for_each(|v| signatures(v, found)),
        _ => {}
    }
}

#[test]
fn the_privacy_scan_flags_private_samples() {
    for (sample, why) in [
        ("/home/alice/repo", "a home path"),
        ("/Users/alice/repo", "a home path"),
        ("C:\\Users\\alice\\repo", "a Windows home path"),
        ("C:\\\\Users\\\\alice", "a Windows home path"),
        (
            "/tmp/claude-1000/s/1",
            "a temporary path of the recording machine",
        ),
        ("write to jane.doe@example.org.", "an e-mail address"),
        ("id 3f2b8c1a-9d4e-4f6a-b2c3-1a2b3c4d5e6f", "a real UUID"),
        ("owner: alice", "the user name"),
        ("id msg_01AbCdEfGhIjKlMnOpQrSt", "an API id"),
        ("toolu_vrtx_01AbCdEfGhIj", "an API id"),
        ("srvtoolu_01abcdefghij", "an API id"),
        (
            "\"data\":\"Zm9vYmFyQmF6UXV4MTIz/NDU2Nzg5MEFiQ2RFZkdoSWpL+bE1u\"",
            "an opaque blob",
        ),
        (
            "Zm9vYmFyQmF6UXV4MTIzNDU2Nzg5MEFiQ2RFZkdoSWpLbE1ub1BxUnM",
            "an opaque blob",
        ),
        (
            "in /tmp/read-k3j9/repo/notes.txt",
            "an absolute path outside the placeholders",
        ),
        (
            "/var/folders/ab/cd/T/x",
            "an absolute path outside the placeholders",
        ),
        (
            "D:\\AppData\\Local\\Temp\\x",
            "an absolute path outside the placeholders",
        ),
        (
            "a\\n/opt/tool/bin",
            "an absolute path outside the placeholders",
        ),
    ] {
        assert_eq!(leak(sample, Some("alice")), Some(why), "{sample}");
    }
}

#[test]
fn the_privacy_scan_passes_placeholders() {
    for sample in [
        "/home/user/.config",
        "/work/repo/notes.txt",
        "msg_00000001 toolu_00000012 req_2_interrupt msg_something",
        "d58466afe7d3d58466afe7d3d58466afe7d3d584",
        "/work/repo/crates/gvade/src/main/window/title/bar.rs",
        "../../../tools/record-claude.py and https://example.com/a/b",
        "00000000-0000-4000-8000-000000000012",
        "@types/node and a @ alone",
        "malice is not the name",
    ] {
        assert_eq!(leak(sample, Some("alice")), None, "{sample}");
    }
}

#[test]
fn a_path_key_and_split_deltas_are_scanned_whole() {
    let cwd = serde_json::json!({"line": {"cwd": "/srv"}});
    assert_eq!(
        record_leak(&[cwd], None),
        Some("an absolute path outside the placeholders")
    );
    let delta = |piece: &str| {
        serde_json::json!({"line": {"event": {"type": "content_block_delta", "index": 0,
            "delta": {"type": "input_json_delta", "partial_json": piece}}}})
    };
    let clean = [
        delta("{\"file_path\":\"/wo"),
        delta("rk/"),
        delta("repo/a\"}"),
    ];
    assert_eq!(record_leak(&clean, None), None);
    let private = [delta("msg_01AbCd"), delta("EfGhIjKlMn")];
    assert_eq!(record_leak(&private, None), Some("an API id"));
}

#[test]
fn the_recording_script_sanitizes_its_samples() {
    let test = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tools/test_record_claude.py");
    let python = if cfg!(windows) { "python" } else { "python3" };
    let output = Command::new(python)
        .arg("-B")
        .arg(&test)
        .output()
        .unwrap_or_else(|e| panic!("{python}: {e}"));
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn every_line_is_json_tagged_in_or_out() {
    for case in CASES {
        let lines = lines(case);
        for (n, line) in lines.iter().enumerate() {
            let dir = line["dir"].as_str();
            assert!(
                matches!(dir, Some("in" | "out")),
                "{case} line {}: dir is {dir:?}",
                n + 1
            );
            assert!(line["line"].is_object(), "{case} line {}: no line", n + 1);
        }
        assert!(
            lines
                .iter()
                .any(|l| l["dir"] == "out" && l["line"]["type"] == "result"),
            "{case}: no result"
        );
    }
}

#[test]
fn no_fixture_holds_private_data() {
    let user = current_user();
    for case in CASES {
        let why = record_leak(&lines(case), user.as_deref());
        assert_eq!(why, None, "{case}");
    }
    let mut seen = 0;
    for entry in fs::read_dir(folder()).expect("the fixtures folder") {
        let path = entry.expect("an entry").path();
        let name = path.file_stem().and_then(|n| n.to_str()).unwrap_or("");
        if path.extension().is_some_and(|e| e == "jsonl") {
            assert!(
                CASES.contains(&name),
                "{}: not a known case",
                path.display()
            );
        } else {
            let text = fs::read_to_string(&path).expect("a text file");
            for (n, line) in text.lines().enumerate() {
                let why = leak(line, user.as_deref());
                assert_eq!(why, None, "{} line {}", path.display(), n + 1);
            }
        }
        seen += 1;
    }
    assert!(seen > CASES.len(), "the recordings and their README");
}

#[test]
fn thinking_signatures_are_placeholders() {
    for case in CASES {
        for line in lines(case) {
            let mut found = Vec::new();
            signatures(&line, &mut found);
            for signature in found {
                assert_eq!(signature, SIGNATURE_PLACEHOLDER, "{case}");
            }
        }
    }
}
