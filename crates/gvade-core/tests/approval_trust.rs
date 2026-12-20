//! T8 E3 (Q-232): a workspace settings file whose content differs from what the trust dialog recorded is not read
//! for approval rules, with a "not checked" notice and allow rules off, until it is trusted again; the personal file
//! is always read.
#![cfg_attr(not(unix), allow(dead_code, unused_imports))]

use std::fs;
use std::path::{Path, PathBuf};

use gvade_core::approval::{
    Decision, Notice, PersonReason, RuleSet, Source, ToolCall, personal_rules_path,
};
use gvade_core::trust::{FileRead, Gate, TrustStore, hash_path, read_file};
use serde_json::{Value, json};

struct Setup {
    _dir: tempfile::TempDir,
    root: PathBuf,
    config: PathBuf,
    store: TrustStore,
}

/// A workspace whose personal file allows `cargo` and denies `curl`.
fn setup() -> Setup {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("repo");
    let config = dir.path().join("config");
    fs::create_dir_all(&root).unwrap();
    let store = TrustStore::at(dir.path().join("trust.json"));
    write(
        &personal_rules_path(&config, &root),
        json!({"permissions": {"allow": ["Bash(cargo *)"], "deny": ["Bash(curl *)"]}}),
    );
    Setup {
        _dir: dir,
        root,
        config,
        store,
    }
}

fn write(path: &Path, value: Value) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, serde_json::to_vec(&value).unwrap()).unwrap();
}

fn allow(rule: &str) -> Value {
    json!({"permissions": {"allow": [rule]}})
}

/// What the trust dialog does when the person trusts the workspace.
fn trust(setup: &Setup) {
    match setup.store.gate(&setup.root).unwrap() {
        Gate::Ask(shown) => setup.store.record(&shown).unwrap(),
        Gate::Trusted => {}
    }
}

fn load(setup: &Setup) -> RuleSet {
    RuleSet::load_trusted(&setup.root, &setup.config, &setup.store)
}

fn bash(command: &str) -> ToolCall {
    ToolCall::Bash {
        command: command.to_owned(),
    }
}

fn repo(setup: &Setup) -> PathBuf {
    setup.root.join(".claude/settings.json")
}

fn local(setup: &Setup) -> PathBuf {
    setup.root.join(".claude/settings.local.json")
}

/// The sources skipped as not checked, each with its notice's text checked.
fn not_checked(set: &RuleSet) -> Vec<Source> {
    set.notices()
        .iter()
        .map(|notice| match notice {
            Notice::NotChecked { source, .. } => {
                assert!(notice.to_string().contains("(not checked)"), "{notice}");
                *source
            }
            other => panic!("unexpected {other:?}"),
        })
        .collect()
}

/// A request the rules leave to the person.
fn to_person(set: &RuleSet, command: &str) {
    assert_eq!(
        set.decide(&bash(command)),
        Decision::Person(PersonReason::NoRule),
        "{command}"
    );
}

/// The personal file's rules are read: its deny applies.
fn personal_read(set: &RuleSet) {
    assert!(matches!(set.decide(&bash("curl x")), Decision::Deny(_)));
}

#[test]
fn a_changed_workspace_file_is_skipped_until_trusted_again() {
    let setup = setup();
    write(&repo(&setup), allow("Bash(ls *)"));
    trust(&setup);
    assert!(matches!(
        load(&setup).decide(&bash("ls a")),
        Decision::Allow(_)
    ));

    write(&repo(&setup), allow("Bash(rm *)"));
    let set = load(&setup);
    assert_eq!(not_checked(&set), [Source::Repo]);
    to_person(&set, "rm x");
    personal_read(&set);

    trust(&setup);
    let set = load(&setup);
    assert!(set.notices().is_empty(), "{:?}", set.notices());
    assert!(matches!(set.decide(&bash("rm x")), Decision::Allow(_)));
}

/// Review of E3: a skipped file's deny rules are missing too, so a personal allow does not approve what it denied.
#[test]
fn a_skipped_file_turns_personal_allow_rules_off() {
    let setup = setup();
    write(
        &personal_rules_path(&setup.config, &setup.root),
        json!({"permissions": {"allow": ["Bash(*)"]}}),
    );
    write(
        &repo(&setup),
        json!({"permissions": {"deny": ["Bash(rm *)"]}}),
    );
    trust(&setup);
    assert!(matches!(
        load(&setup).decide(&bash("rm -rf x")),
        Decision::Deny(_)
    ));

    write(&repo(&setup), json!({"permissions": {"deny": []}}));
    let set = load(&setup);
    assert_eq!(not_checked(&set), [Source::Repo]);
    to_person(&set, "rm -rf x");
}

#[test]
fn content_changed_back_is_read_again() {
    let setup = setup();
    write(&repo(&setup), allow("Bash(ls *)"));
    trust(&setup);
    write(&repo(&setup), allow("Bash(rm *)"));
    assert_eq!(not_checked(&load(&setup)), [Source::Repo]);
    write(&repo(&setup), allow("Bash(ls *)"));
    let set = load(&setup);
    assert!(set.notices().is_empty(), "{:?}", set.notices());
    assert!(matches!(set.decide(&bash("ls a")), Decision::Allow(_)));
}

#[test]
fn a_file_added_after_the_dialog_is_skipped() {
    let setup = setup();
    trust(&setup);
    write(&local(&setup), allow("Bash(rm *)"));
    let set = load(&setup);
    assert_eq!(not_checked(&set), [Source::Local]);
    to_person(&set, "rm x");
    personal_read(&set);
}

#[test]
fn a_file_removed_after_the_dialog_is_noticed() {
    let setup = setup();
    write(
        &repo(&setup),
        json!({"permissions": {"deny": ["Bash(rm *)"]}}),
    );
    trust(&setup);
    fs::remove_file(repo(&setup)).unwrap();
    assert_eq!(not_checked(&load(&setup)), [Source::Repo]);
}

#[test]
fn missing_files_missing_from_the_trusted_list_are_fine() {
    let setup = setup();
    trust(&setup);
    let set = load(&setup);
    assert!(set.notices().is_empty(), "{:?}", set.notices());
    assert!(matches!(set.decide(&bash("cargo b")), Decision::Allow(_)));
}

#[test]
fn with_nothing_trusted_workspace_files_are_skipped() {
    let setup = setup();
    write(&repo(&setup), allow("Bash(rm *)"));
    let set = load(&setup);
    assert_eq!(not_checked(&set), [Source::Repo]);
    to_person(&set, "rm x");
    personal_read(&set);
}

/// A path the rules cannot read as a file (a folder here, unreadable whoever runs the test): once it differs from
/// the trusted file it is not checked; trusted as it is, it is skipped as unreadable with allow rules off.
#[test]
fn a_path_that_is_not_a_readable_file_is_not_used() {
    let setup = setup();
    write(&local(&setup), allow("Bash(rm *)"));
    trust(&setup);
    fs::remove_file(local(&setup)).unwrap();
    fs::create_dir_all(local(&setup).join("inner")).unwrap();
    let set = load(&setup);
    assert_eq!(not_checked(&set), [Source::Local]);
    to_person(&set, "rm x");

    trust(&setup);
    let set = load(&setup);
    assert!(
        matches!(
            set.notices(),
            [Notice::FileSkipped { source: Source::Local, reason, .. }] if reason.contains("not a readable file")
        ),
        "{:?}",
        set.notices()
    );
    to_person(&set, "cargo b");
}

/// Review of E3: a settings file that is a link leaving the workspace is not a source of rules, even trusted: its
/// target's content is not hashed.
#[cfg(unix)]
#[test]
fn a_settings_link_leaving_the_workspace_is_not_checked() {
    let setup = setup();
    let outside = setup.root.parent().unwrap().join("outside.json");
    write(&outside, allow("Bash(rm *)"));
    fs::create_dir_all(setup.root.join(".claude")).unwrap();
    std::os::unix::fs::symlink(&outside, repo(&setup)).unwrap();
    trust(&setup);
    let set = load(&setup);
    assert_eq!(not_checked(&set), [Source::Repo]);
    to_person(&set, "rm x");
}

/// The single read hashes as the trust list does.
#[test]
fn a_file_read_once_hashes_as_the_trust_list() {
    let setup = setup();
    write(&repo(&setup), allow("Bash(ls *)"));
    let root = fs::canonicalize(&setup.root).unwrap();
    let path = root.join(".claude/settings.json");
    let read = read_file(&root, &path).unwrap();
    assert!(matches!(&read, FileRead::File { bytes, .. } if *bytes == fs::read(&path).unwrap()));
    assert_eq!(
        read.sha256().map(str::to_owned),
        hash_path(&root, &path).unwrap()
    );
}
