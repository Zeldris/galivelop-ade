//! The checked-in recordings of `claude` (T6, done-when 14): their form and that they hold no private data.
//! They are made by `tools/record-claude.py`.

use std::fs;
use std::path::PathBuf;

use serde_json::Value;

const CASES: [&str; 7] = [
    "text",
    "read",
    "edit_allowed",
    "write_denied",
    "bash",
    "todo",
    "interrupt",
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
    None
}

fn current_user() -> Option<String> {
    std::env::var("USER")
        .or_else(|_| std::env::var("USERNAME"))
        .ok()
        .filter(|name| name.len() > 2 && name != "user" && name != "root")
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
    ] {
        assert_eq!(leak(sample, Some("alice")), Some(why), "{sample}");
    }
}

#[test]
fn the_privacy_scan_passes_placeholders() {
    for sample in [
        "/home/user/.config",
        "/work/repo/notes.txt",
        "C:\\\\Users\\\\user\\\\repo",
        "00000000-0000-4000-8000-000000000012",
        "@types/node and a @ alone",
        "malice is not the name",
    ] {
        assert_eq!(leak(sample, Some("alice")), None, "{sample}");
    }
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
    let mut seen = 0;
    for entry in fs::read_dir(folder()).expect("the fixtures folder") {
        let path = entry.expect("an entry").path();
        let text = fs::read_to_string(&path).expect("a text file");
        for (n, line) in text.lines().enumerate() {
            let why = leak(line, user.as_deref());
            assert_eq!(why, None, "{} line {}", path.display(), n + 1);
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
