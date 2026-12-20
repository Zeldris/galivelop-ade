//! The ADE sends nothing home (T16): `Cargo.lock` holds no HTTP client or telemetry crate.

use std::path::PathBuf;

const DENIED_EXACT: &[&str] = &["reqwest", "ureq", "hyper", "isahc", "curl", "attohttpc"];
const DENIED_PREFIX: &[&str] = &["sentry", "opentelemetry", "posthog", "segment"];

fn package_names(lock: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut in_package = false;
    for line in lock.lines() {
        if line.starts_with("[[") {
            in_package = line.trim() == "[[package]]";
        } else if in_package && let Some(rest) = line.strip_prefix("name = \"") {
            names.push(rest.trim_end_matches('"').to_string());
        }
    }
    names
}

fn denied(names: &[String], exact: &[&str], prefix: &[&str]) -> Vec<String> {
    names
        .iter()
        .filter(|n| exact.contains(&n.as_str()) || prefix.iter().any(|p| n.starts_with(p)))
        .cloned()
        .collect()
}

fn check(names: &[String], exact: &[&str], prefix: &[&str]) {
    let found = denied(names, exact, prefix);
    assert!(
        found.is_empty(),
        "Cargo.lock has a denied HTTP client or telemetry crate: {}",
        found.join(", ")
    );
}

#[test]
fn the_lock_has_no_http_client_or_telemetry_crate() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../Cargo.lock");
    let lock = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let names = package_names(&lock);
    assert!(
        names.len() > 50,
        "the lock parse found {} packages",
        names.len()
    );
    check(&names, DENIED_EXACT, DENIED_PREFIX);
}

#[test]
#[should_panic(expected = "denied HTTP client or telemetry crate: reqwest")]
fn a_denied_crate_fails_naming_it() {
    let lock =
        "[[package]]\nname = \"serde\"\n\n[[package]]\nname = \"reqwest\"\nversion = \"1\"\n";
    check(&package_names(lock), DENIED_EXACT, DENIED_PREFIX);
}

#[test]
#[should_panic(expected = "sentry-core")]
fn a_denied_prefix_fails_naming_it() {
    let lock = "[[package]]\nname = \"sentry-core\"\n";
    check(&package_names(lock), DENIED_EXACT, DENIED_PREFIX);
}
