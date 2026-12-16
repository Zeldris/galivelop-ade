//! The repo of the `origin` remote.

use std::path::Path;
use std::process::Command;

use gvade_core::github::{OriginError, Repo, parse_remote_url, repo_from_origin};

fn repo(owner: &str, name: &str) -> Result<Repo, OriginError> {
    Ok(Repo {
        owner: owner.into(),
        name: name.into(),
    })
}

#[test]
fn every_github_form_gives_owner_and_name() {
    for url in [
        "https://github.com/o/r",
        "https://github.com/o/r.git",
        "https://github.com/o/r/",
        "https://me@github.com/o/r.git", // gw-allow-private
        "https://me:pw@github.com/o/r",  // gw-allow-private
        "https://GitHub.com/o/r",
        "ssh://git@github.com/o/r",
        "ssh://git@github.com/o/r.git",
        "ssh://git@github.com:22/o/r.git",
        "git@github.com:o/r",
        "git@github.com:o/r.git",
        "  git@github.com:o/r.git\n",
    ] {
        assert_eq!(parse_remote_url(url), repo("o", "r"), "{url}");
    }
    assert_eq!(
        parse_remote_url("git@github.com:a-b/c.d.git"),
        repo("a-b", "c.d")
    );
    assert_eq!(repo("o", "r").unwrap().to_string(), "o/r");
}

#[test]
fn another_host_says_which() {
    for url in [
        "https://gitlab.com/o/r.git",
        "git@ghe.example.com:o/r.git",
        "ssh://git@bitbucket.org/o/r",
    ] {
        assert!(
            matches!(parse_remote_url(url), Err(OriginError::OtherHost(_))),
            "{url}"
        );
    }
    assert_eq!(
        parse_remote_url("git@GitLab.com:o/r"),
        Err(OriginError::OtherHost("gitlab.com".into()))
    );
}

#[test]
fn what_is_not_a_repo_address_is_unparseable() {
    for url in [
        "https://github.com/o",
        "https://github.com/o/r/extra",
        "https://github.com/",
        "https://github.com",
        "git@github.com:o",
        "/srv/git/r.git",
        "../r",
        "C:\\repos\\r",
        "ftp://github.com/o/r",
    ] {
        assert!(
            matches!(parse_remote_url(url), Err(OriginError::Unparseable(_))),
            "{url}"
        );
    }
    assert_eq!(parse_remote_url(""), Err(OriginError::NoOrigin));
}

#[test]
fn an_unparseable_address_never_shows_its_password() {
    let url = "https://user:secret123@github.com/o"; // gw-allow-private
    let Err(OriginError::Unparseable(shown)) = parse_remote_url(url) else {
        panic!("not unparseable");
    };
    assert!(
        !shown.contains("secret") && !shown.contains("user"),
        "{shown}"
    );
}

fn git(dir: &Path, args: &[&str]) {
    let status = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .status()
        .unwrap();
    assert!(status.success(), "git {args:?}");
}

#[test]
fn origin_is_read_from_the_repository() {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q"]);
    assert_eq!(repo_from_origin(dir.path()), Err(OriginError::NoOrigin));
    git(
        dir.path(),
        &["remote", "add", "origin", "git@github.com:o/r.git"],
    );
    assert_eq!(repo_from_origin(dir.path()), repo("o", "r"));
    git(
        dir.path(),
        &["remote", "set-url", "origin", "https://example.org/o/r"],
    );
    assert_eq!(
        repo_from_origin(dir.path()),
        Err(OriginError::OtherHost("example.org".into()))
    );
    let outside = tempfile::tempdir().unwrap();
    assert_eq!(
        repo_from_origin(&outside.path().join("missing")),
        Err(OriginError::NoOrigin)
    );
}
