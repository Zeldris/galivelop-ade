//! The model state of the trace view (T19), over real `git` and trace files in temporary folders.
#![allow(dead_code)]

#[path = "../../gvade-core/tests/common/mod.rs"]
mod common;

use std::fs;
use std::path::Path;
use std::sync::Arc;

use common::*;
use gvade::model::{Job, Model, Outcome, SharedGit, TracesError};
use gvade_core::git::GitCli;
use gvade_core::state::StateFile;
use gvade_core::traces::ReadError;

/// A model with the repository `alpha` open and its traces in `<dir>/data`.
fn start(dir: &Path) -> Model {
    let git: SharedGit = Arc::new(GitCli::default());
    let state_file = StateFile::at(dir.join("config").join("recent.json"));
    let mut model = Model::load(git, Some(state_file));
    model.set_traces_data(dir.join("data"));
    model.open(&repo(dir, "alpha")).expect("opens");
    settle(&mut model);
    model
}

fn settle(model: &mut Model) {
    while model.has_jobs() {
        for job in model.take_jobs() {
            model.apply(job.run());
        }
    }
}

/// Runs the queued jobs and keeps their answers for later.
fn answers(model: &mut Model) -> Vec<Outcome> {
    model.take_jobs().into_iter().map(Job::run).collect()
}

/// Writes the trace of a task of `alpha` with `rounds` rounds of one event each.
fn trace(dir: &Path, task: &str, rounds: usize) {
    let folder = dir.join("data").join("tasks").join("alpha").join(task);
    fs::create_dir_all(&folder).unwrap();
    let lines: String = (1..=rounds)
        .map(|turn| format!("{{\"schema\":\"gdev.event/1\",\"type\":\"model\",\"turn\":{turn}}}\n"))
        .collect();
    fs::write(folder.join("trace.jsonl"), lines).unwrap();
}

/// The names listed; `None` while loading.
fn listed(model: &Model) -> Option<Vec<&str>> {
    let list = model.traces().expect("open").list.as_ref()?;
    let tasks = &list.as_ref().expect("listed").tasks;
    Some(tasks.iter().map(|task| task.name.as_str()).collect())
}

/// The open task and how many rounds its trace has, `None` while loading.
fn chosen(model: &Model) -> Option<(&str, Option<usize>)> {
    let open = model.traces().expect("open").open.as_ref()?;
    let rounds = open.trace.as_ref();
    let rounds = rounds.map(|trace| trace.as_ref().expect("read").rounds.len());
    Some((&open.task.name, rounds))
}

#[test]
fn open_choose_back_refresh_and_close() {
    let dir = scratch();
    let mut model = start(dir.path());
    trace(dir.path(), "one", 1);

    model.open_traces();
    assert_eq!(listed(&model), None);
    settle(&mut model);
    assert_eq!(listed(&model), Some(vec!["one"]));
    model.open_traces();
    assert!(!model.has_jobs(), "already open");

    model.open_trace(7);
    assert_eq!(chosen(&model), None);
    model.open_trace(0);
    assert_eq!(chosen(&model), Some(("one", None)));
    settle(&mut model);
    assert_eq!(chosen(&model), Some(("one", Some(1))));

    trace(dir.path(), "one", 2);
    model.refresh_traces();
    assert_eq!(chosen(&model), Some(("one", None)));
    settle(&mut model);
    assert_eq!(chosen(&model), Some(("one", Some(2))));

    model.back_to_traces();
    assert_eq!(chosen(&model), None);
    assert_eq!(listed(&model), Some(vec!["one"]));

    fs::remove_dir_all(dir.path().join("data")).unwrap();
    model.refresh_traces();
    assert_eq!(listed(&model), None);
    settle(&mut model);
    assert_eq!(listed(&model), Some(vec![]));

    model.close_traces();
    assert!(model.traces().is_none());
    model.refresh_traces();
    model.open_trace(0);
    assert!(!model.has_jobs() && model.traces().is_none());
}

#[test]
fn a_late_list_is_dropped() {
    let dir = scratch();
    let mut model = start(dir.path());
    trace(dir.path(), "old", 1);
    model.open_traces();
    let before_refresh = answers(&mut model);
    fs::remove_dir_all(dir.path().join("data")).unwrap();
    trace(dir.path(), "new", 1);
    model.refresh_traces();
    let after_refresh = answers(&mut model);

    for late in before_refresh {
        model.apply(late);
    }
    assert_eq!(listed(&model), None, "the older list");
    for outcome in after_refresh {
        model.apply(outcome);
    }
    assert_eq!(listed(&model), Some(vec!["new"]));

    model.refresh_traces();
    let before_close = answers(&mut model);
    model.close_traces();
    model.open_traces();
    for late in before_close {
        model.apply(late);
    }
    assert_eq!(listed(&model), None, "the list of the closed view");
}

#[test]
fn a_late_trace_is_dropped() {
    let dir = scratch();
    let mut model = start(dir.path());
    trace(dir.path(), "one", 1);
    model.open_traces();
    settle(&mut model);

    model.open_trace(0);
    let before_back = answers(&mut model);
    model.back_to_traces();
    trace(dir.path(), "one", 2);
    model.open_trace(0);
    let again = answers(&mut model);
    for late in before_back {
        model.apply(late);
    }
    assert_eq!(chosen(&model), Some(("one", None)), "the older trace");
    for outcome in again {
        model.apply(outcome);
    }
    assert_eq!(chosen(&model), Some(("one", Some(2))));

    model.refresh_traces();
    let pending = answers(&mut model);
    model.back_to_traces();
    for late in pending {
        model.apply(late);
    }
    assert_eq!(chosen(&model), None);
}

#[test]
fn what_could_not_be_read_keeps_its_reason() {
    let dir = scratch();
    let mut model = start(dir.path());
    trace(dir.path(), "one", 1);
    model.open_traces();
    settle(&mut model);
    let file = dir.path().join("data/tasks/alpha/one/trace.jsonl");
    fs::remove_file(file).unwrap();
    model.open_trace(0);
    settle(&mut model);
    let open = model.traces().and_then(|view| view.open.as_ref());
    let trace = open.and_then(|open| open.trace.as_ref()).expect("answered");
    assert!(matches!(
        trace,
        Err(ReadError::Io(std::io::ErrorKind::NotFound))
    ));

    fs::remove_dir_all(dir.path().join("data")).unwrap();
    fs::create_dir_all(dir.path().join("data")).unwrap();
    fs::write(dir.path().join("data/tasks"), "").unwrap();
    model.back_to_traces();
    model.refresh_traces();
    settle(&mut model);
    let list = model.traces().and_then(|view| view.list.as_ref());
    assert!(matches!(list, Some(Err(TracesError::List(_)))));
}

#[test]
fn the_view_belongs_to_one_workspace() {
    let dir = scratch();
    let git: SharedGit = Arc::new(GitCli::default());
    let mut empty = Model::load(git, None);
    empty.open_traces();
    assert!(empty.traces().is_none(), "no workspace");

    let mut model = start(dir.path());
    let alpha = model.active().expect("open").root.clone();
    model.open_traces();
    let pending = answers(&mut model);
    model.open(&repo(dir.path(), "beta")).expect("opens");
    assert!(model.traces().is_none(), "another workspace is shown");
    model.open_traces();
    for late in pending {
        model.apply(late);
    }
    assert_eq!(listed(&model), None, "the other workspace's list");

    model.switch(&alpha);
    assert!(model.traces().is_none(), "switched");
    model.open_traces();
    model.close(&alpha);
    assert!(model.traces().is_none(), "closed");
}

#[test]
fn the_welcome_screen_leaves_no_dialog_open() {
    let dir = scratch();
    let mut model = start(dir.path());
    model.open_traces();
    model.show_welcome();
    assert!(model.traces().is_none(), "the trace view");

    model.open_gpu();
    model.show_welcome();
    assert!(model.gpu().is_none(), "the GPU view");
}
