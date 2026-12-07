//! The trust gate over temporary workspaces: the list per agent, folder hashes, the store and the comparison.

use std::fs;
use std::path::Path;

use gvade_core::agent::offered::offered_with;
use gvade_core::trust::{
    self, AgentFiles, Change, Status, TrustError, TrustStore, flatten, hash_path, list,
};

fn write(root: &Path, relative: &str, content: &str) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().expect("a parent")).expect("a folder");
    fs::write(path, content).expect("a file");
}

fn paths(files: &AgentFiles) -> Vec<&str> {
    files.files.iter().map(|file| file.path.as_str()).collect()
}

const ALL: [&str; 4] = ["claude", "gemini", "opencode", "codex"];

#[test]
fn every_offered_agent_has_repo_paths() {
    let offered = offered_with(|program| Some(Path::new("/bin").join(program)));
    for agent in offered {
        assert!(!trust::agent_paths(agent.id).is_empty(), "{}", agent.id);
    }
}

#[test]
fn the_list_holds_each_agents_files_that_exist() {
    let workspace = tempfile::tempdir().expect("a folder");
    let root = workspace.path();
    write(root, "CLAUDE.md", "claude");
    write(root, ".claude/settings.json", "{}");
    write(root, ".claude/skills/a/SKILL.md", "skill");
    write(root, "AGENTS.md", "agents");
    write(root, ".codex/config.toml", "x = 1");
    write(root, "README.md", "not loaded");
    let listed = list(root, &ALL).expect("a list");
    let ids: Vec<_> = listed.iter().map(|files| files.agent.as_str()).collect();
    assert_eq!(ids, ALL);
    assert_eq!(
        paths(&listed[0]),
        ["CLAUDE.md", ".claude/settings.json", ".claude/skills"]
    );
    assert!(paths(&listed[1]).is_empty());
    assert_eq!(
        paths(&listed[2]),
        ["AGENTS.md", "CLAUDE.md", ".claude/skills"]
    );
    assert_eq!(paths(&listed[3]), [".codex", "AGENTS.md"]);
    let claude_md = hash_path(root, &root.join("CLAUDE.md")).expect("a hash");
    assert_eq!(Some(listed[0].files[0].sha256.clone()), claude_md);
}

#[test]
fn a_file_is_hashed_with_sha256() {
    let workspace = tempfile::tempdir().expect("a folder");
    write(workspace.path(), "CLAUDE.md", "abc");
    let hash = hash_path(workspace.path(), &workspace.path().join("CLAUDE.md")).expect("a hash");
    assert_eq!(
        hash.as_deref(),
        Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
    );
    assert_eq!(
        hash_path(workspace.path(), &workspace.path().join("none")).expect("no error"),
        None
    );
}

#[test]
fn a_folder_hash_does_not_depend_on_the_order_files_were_written() {
    let one = tempfile::tempdir().expect("a folder");
    let two = tempfile::tempdir().expect("a folder");
    let names = ["b.md", "a/z.md", "c.md", "a/b.md", "aa.md"];
    for name in names {
        write(one.path(), name, name);
    }
    for name in names.iter().rev() {
        write(two.path(), name, name);
    }
    let first = hash_path(one.path(), one.path()).expect("a hash");
    assert_eq!(first, hash_path(two.path(), two.path()).expect("a hash"));
    // The path is part of the hash: the same content under another name differs.
    fs::rename(two.path().join("c.md"), two.path().join("d.md")).expect("a rename");
    assert_ne!(first, hash_path(two.path(), two.path()).expect("a hash"));
}

#[test]
fn a_folder_hash_covers_its_files_sorted_by_slash_separated_path() {
    use sha2::{Digest, Sha256};
    let hex = |bytes: &[u8]| -> String { bytes.iter().map(|b| format!("{b:02x}")).collect() };
    let folder = tempfile::tempdir().expect("a folder");
    // Written in an order the directory may well keep; the hash must not.
    for name in ["z.md", "a/y.md", "b.md", "a/c.md"] {
        write(folder.path(), name, name);
    }
    let mut expected = Sha256::new();
    for name in ["a/c.md", "a/y.md", "b.md", "z.md"] {
        expected.update(format!(
            "{name}\0{}\n",
            hex(&Sha256::digest(name.as_bytes()))
        ));
    }
    assert_eq!(
        hash_path(folder.path(), folder.path()).expect("a hash"),
        Some(hex(&expected.finalize()))
    );
}

#[test]
fn a_workspace_never_trusted_is_not_trusted() {
    let config = tempfile::tempdir().expect("a folder");
    let workspace = tempfile::tempdir().expect("a folder");
    write(workspace.path(), "CLAUDE.md", "claude");
    let store = TrustStore::in_config_dir(config.path());
    assert_eq!(store.path(), config.path().join("gvade").join("trust.json"));
    let current = list(workspace.path(), &ALL).expect("a list");
    let checked = store.check(workspace.path(), &current);
    assert_eq!(checked.status, Status::NotTrusted);
    assert!(checked.error.is_none());
}

#[test]
fn a_recorded_list_is_trusted_through_another_path_to_the_same_workspace() {
    let config = tempfile::tempdir().expect("a folder");
    let workspace = tempfile::tempdir().expect("a folder");
    write(workspace.path(), "CLAUDE.md", "claude");
    write(workspace.path(), ".codex/config.toml", "x = 1");
    let store = TrustStore::in_config_dir(config.path());
    let current = list(workspace.path(), &ALL).expect("a list");
    store.record(workspace.path(), &current).expect("recorded");
    // Read back by a new store: the file round-trips.
    let again = TrustStore::in_config_dir(config.path());
    let roundabout = workspace.path().join(".codex").join("..");
    assert_eq!(
        again.trusted(&roundabout).expect("a list"),
        Some(flatten(&current))
    );
    let checked = again.check(&roundabout, &current);
    assert_eq!(checked.status, Status::Trusted);
    // No temporary file is left beside it.
    let left: Vec<_> = fs::read_dir(config.path().join("gvade"))
        .expect("a folder")
        .map(|entry| entry.expect("an entry").file_name())
        .collect();
    assert_eq!(left, ["trust.json"]);
}

#[test]
fn a_changed_list_marks_each_file_new_changed_or_gone() {
    let config = tempfile::tempdir().expect("a folder");
    let workspace = tempfile::tempdir().expect("a folder");
    let root = workspace.path();
    write(root, "CLAUDE.md", "claude");
    write(root, ".mcp.json", "{}");
    write(root, "AGENTS.md", "agents");
    let store = TrustStore::in_config_dir(config.path());
    store
        .record(root, &list(root, &ALL).expect("a list"))
        .expect("recorded");
    write(root, ".mcp.json", r#"{"mcpServers":{}}"#);
    fs::remove_file(root.join("AGENTS.md")).expect("removed");
    write(root, ".claude/agents/x.md", "agent");
    let checked = store.check(root, &list(root, &ALL).expect("a list"));
    assert_eq!(
        checked.status,
        Status::Changed(vec![
            (".claude/agents".to_owned(), Change::New),
            (".mcp.json".to_owned(), Change::Changed),
            ("AGENTS.md".to_owned(), Change::Gone),
        ])
    );
}

#[test]
fn a_corrupt_trust_file_counts_as_not_trusted_with_its_error() {
    let config = tempfile::tempdir().expect("a folder");
    let workspace = tempfile::tempdir().expect("a folder");
    write(workspace.path(), "CLAUDE.md", "claude");
    let store = TrustStore::in_config_dir(config.path());
    write(config.path(), "gvade/trust.json", "{ not json");
    let current = list(workspace.path(), &ALL).expect("a list");
    let checked = store.check(workspace.path(), &current);
    assert_eq!(checked.status, Status::NotTrusted);
    let error = checked.error.expect("an error");
    assert!(matches!(error, TrustError::Unusable { .. }), "{error:?}");
    assert!(error.to_string().contains("could not be used"), "{error}");
    // Another schema is not read either.
    write(
        config.path(),
        "gvade/trust.json",
        r#"{"schema":"other/1","workspaces":{}}"#,
    );
    let error = store
        .check(workspace.path(), &current)
        .error
        .expect("an error");
    assert!(error.to_string().contains("schema `other/1`"), "{error}");
    // Trusting again sets the bad file aside and works.
    store.record(workspace.path(), &current).expect("recorded");
    assert!(config.path().join("gvade/trust.json.bad").exists());
    assert_eq!(
        store.check(workspace.path(), &current).status,
        Status::Trusted
    );
}

#[test]
fn a_file_under_a_folder_that_is_a_file_counts_as_absent() {
    let workspace = tempfile::tempdir().expect("a folder");
    write(workspace.path(), ".claude", "a file, not a folder");
    write(workspace.path(), "AGENTS.md", "agents");
    let listed = list(workspace.path(), &ALL).expect("a list");
    assert!(paths(&listed[0]).is_empty());
    assert_eq!(paths(&listed[3]), ["AGENTS.md"]);
}

#[cfg(unix)]
mod unix {
    use std::os::unix::fs::symlink;
    use std::process::Command;

    use super::*;

    fn hash_of(listed: &[AgentFiles], path: &str) -> String {
        flatten(listed).remove(path).expect(path)
    }

    #[test]
    fn editing_the_target_of_a_linked_file_changes_the_list() {
        let config = tempfile::tempdir().expect("a folder");
        let workspace = tempfile::tempdir().expect("a folder");
        let root = workspace.path();
        write(root, "docs/x.md", "first");
        symlink("docs/x.md", root.join("CLAUDE.md")).expect("a link");
        let store = TrustStore::in_config_dir(config.path());
        let before = list(root, &["claude"]).expect("a list");
        assert_eq!(
            Some(hash_of(&before, "CLAUDE.md")),
            hash_path(root, &root.join("docs/x.md")).expect("a hash")
        );
        store.record(root, &before).expect("recorded");
        write(root, "docs/x.md", "second");
        let after = list(root, &["claude"]).expect("a list");
        assert_eq!(
            store.check(root, &after).status,
            Status::Changed(vec![("CLAUDE.md".to_owned(), Change::Changed)])
        );
    }

    #[test]
    fn a_link_inside_a_hashed_folder_is_followed_and_a_loop_is_marked() {
        let workspace = tempfile::tempdir().expect("a folder");
        let root = workspace.path();
        write(root, "shared/SKILL.md", "first");
        write(root, ".claude/skills/own.md", "own");
        symlink("../../shared", root.join(".claude/skills/linked")).expect("a link");
        symlink("..", root.join(".claude/skills/up")).expect("a loop");
        let before = hash_of(&list(root, &["claude"]).expect("a list"), ".claude/skills");
        write(root, "shared/SKILL.md", "second");
        let after = hash_of(&list(root, &["claude"]).expect("a list"), ".claude/skills");
        assert_ne!(before, after);
    }

    #[test]
    fn a_link_leaving_the_workspace_is_marked_with_its_target() {
        let outside = tempfile::tempdir().expect("a folder");
        let workspace = tempfile::tempdir().expect("a folder");
        write(outside.path(), "CLAUDE.md", "elsewhere");
        let target = outside.path().join("CLAUDE.md");
        symlink(&target, workspace.path().join("CLAUDE.md")).expect("a link");
        let listed = list(workspace.path(), &["claude"]).expect("a list");
        assert_eq!(
            hash_of(&listed, "CLAUDE.md"),
            format!("outside:{}", target.display())
        );
    }

    #[test]
    fn a_link_to_the_workspace_is_the_same_workspace() {
        let config = tempfile::tempdir().expect("a folder");
        let workspace = tempfile::tempdir().expect("a folder");
        let links = tempfile::tempdir().expect("a folder");
        write(workspace.path(), "CLAUDE.md", "claude");
        let link = links.path().join("ws");
        symlink(workspace.path(), &link).expect("a link");
        let store = TrustStore::in_config_dir(config.path());
        let current = list(&link, &ALL).expect("a list");
        store.record(&link, &current).expect("recorded");
        assert_eq!(
            store.check(workspace.path(), &current).status,
            Status::Trusted
        );
    }

    #[test]
    fn a_fifo_is_marked_without_being_opened() {
        let workspace = tempfile::tempdir().expect("a folder");
        let root = workspace.path();
        write(root, ".codex/config.toml", "x = 1");
        let made = Command::new("mkfifo")
            .arg(root.join(".codex/pipe"))
            .status();
        if !made.is_ok_and(|status| status.success()) {
            eprintln!("skipped: no mkfifo");
            return;
        }
        Command::new("mkfifo")
            .arg(root.join("AGENTS.md"))
            .status()
            .expect("a fifo");
        // Opening a fifo with no writer would block here for ever.
        let listed = list(root, &["codex"]).expect("a list");
        assert_eq!(hash_of(&listed, "AGENTS.md"), "special:fifo");
        assert_eq!(paths(&listed[0]), [".codex", "AGENTS.md"]);
    }
}
