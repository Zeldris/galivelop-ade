//! T8 E3 (Q-232): a workspace settings file whose content differs from what the trust dialog recorded is not read
//! for approval rules, with a "not checked" notice, until it is trusted again; the personal file is always read.

use std::fs;
use std::path::{Path, PathBuf};

use gvade_core::approval::{
    Decision, Notice, PersonReason, RuleSet, Source, ToolCall, personal_rules_path,
};
use gvade_core::trust::{Gate, TrustStore};
use serde_json::{Value, json};

struct Setup {
    _dir: tempfile::TempDir,
    root: PathBuf,
    config: PathBuf,
    store: TrustStore,
}

fn setup() -> Setup {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("repo");
    let config = dir.path().join("config");
    fs::create_dir_all(&root).unwrap();
    let store = TrustStore::at(dir.path().join("trust.json"));
    write(
        &personal_rules_path(&config, &root),
        json!({"permissions": {"allow": ["Bash(cargo *)"]}}),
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
    assert_eq!(
        set.decide(&bash("rm x")),
        Decision::Person(PersonReason::NoRule)
    );
    // The personal file is always read.
    assert!(matches!(set.decide(&bash("cargo b")), Decision::Allow(_)));

    trust(&setup);
    let set = load(&setup);
    assert!(set.notices().is_empty(), "{:?}", set.notices());
    assert!(matches!(set.decide(&bash("rm x")), Decision::Allow(_)));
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
    assert_eq!(
        set.decide(&bash("rm x")),
        Decision::Person(PersonReason::NoRule)
    );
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
    assert!(matches!(set.decide(&bash("cargo b")), Decision::Allow(_)));
}

#[cfg(unix)]
#[test]
fn a_file_made_unreadable_after_the_dialog_is_skipped() {
    use std::os::unix::fs::PermissionsExt;
    let setup = setup();
    write(&local(&setup), allow("Bash(rm *)"));
    trust(&setup);
    fs::set_permissions(local(&setup), fs::Permissions::from_mode(0o000)).unwrap();
    if fs::read(local(&setup)).is_ok() {
        return; // Running as a user that reads anything (root): nothing to check.
    }
    let set = load(&setup);
    assert_eq!(not_checked(&set), [Source::Local]);
    assert_eq!(
        set.decide(&bash("rm x")),
        Decision::Person(PersonReason::NoRule)
    );
}
