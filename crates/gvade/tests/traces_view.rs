//! The trace view (T19), headless, over trace files in a temporary folder.
#![allow(dead_code)]

#[path = "../../gvade-core/tests/common/mod.rs"]
mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use common::*;
use freya::prelude::*;
use freya_testing::prelude::*;
use gvade::model::{Model, SharedGit};
use gvade::strings;
use gvade::views::header::Header;
use gvade::views::traces_dialog::TracesDialog;
use gvade_core::git::GitCli;
use gvade_core::state::StateFile;

fn git_cli() -> SharedGit {
    Arc::new(GitCli::default())
}

/// The header and the view over a model that reads the traces of `data`.
struct Alone {
    state_file: StateFile,
    data: PathBuf,
}

impl PartialEq for Alone {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Component for Alone {
    fn render(&self) -> impl IntoElement {
        let mut model = gvade::use_model(&git_cli(), Some(&self.state_file));
        let data = self.data.clone();
        use_hook(move || model.write().set_traces_data(data));
        let open = model.read().traces().is_some();
        rect()
            .expanded()
            .child(Header)
            .maybe_child(open.then_some(TracesDialog))
    }
}

/// An action and a check that exits with `code`; an end too when it passed.
fn trace(data: &Path, code: i64) {
    let folder = data.join("tasks").join("alpha").join("one");
    fs::create_dir_all(&folder).unwrap();
    let mut lines = vec![
        r#""type":"action","turn":1,"action":{"action":"read","path":"src/a.rs"}"#.to_owned(),
        format!(r#""type":"check","turn":1,"exit_code":{code}"#),
    ];
    if code == 0 {
        lines.push(r#""type":"end","turn":0,"passed":true"#.to_owned());
    }
    let text: String = lines
        .iter()
        .map(|line| format!("{{\"schema\":\"gdev.event/1\",{line}}}\n"))
        .collect();
    fs::write(folder.join("trace.jsonl"), text).unwrap();
}

fn labels(runner: &TestingRunner, text: &str) -> usize {
    runner
        .find_many(|_, element| {
            Label::try_downcast(element)
                .filter(|label| label.text == text)
                .map(|_| ())
        })
        .len()
}

/// Clicks what assistive technology calls `name`.
fn press(runner: &mut TestingRunner, name: &str) {
    let at = runner
        .find(|node, element| {
            (element.accessibility().builder.label() == Some(name)).then(|| {
                let area = node.layout().area;
                (
                    f64::from((area.min_x() + area.max_x()) / 2.),
                    f64::from((area.min_y() + area.max_y()) / 2.),
                )
            })
        })
        .unwrap_or_else(|| panic!("nothing named {name}"));
    runner.click_cursor(at);
    runner.sync_and_update();
}

/// Waits for the work off the UI thread until `text` shows.
fn wait(runner: &mut TestingRunner, text: &str) {
    let started = Instant::now();
    while labels(runner, text) == 0 {
        assert!(started.elapsed() < Duration::from_secs(10), "no {text}");
        runner.poll_n(Duration::from_millis(5), 1);
        runner.sync_and_update();
    }
}

#[test]
fn a_task_shows_its_action_and_check_and_refresh_the_changed_file() {
    let dir = scratch();
    let state_file = StateFile::at(dir.path().join("config").join("recent.json"));
    let root = repo(dir.path(), "alpha");
    Model::load(git_cli(), Some(state_file.clone()))
        .open(&root)
        .expect("opens");
    let data = dir.path().join("data");
    trace(&data, 1);
    let files = data.clone();
    let app = move || Alone {
        state_file: state_file.clone(),
        data: files.clone(),
    };
    let (mut runner, ()) = TestingRunner::new(
        move || app().into_element(),
        (1280., 800.).into(),
        |_| {},
        1.,
    );
    runner.sync_and_update();
    runner.sync_and_update();

    press(&mut runner, strings::TRACES_TITLE());
    let row = strings::traces_task("one", "alpha");
    wait(&mut runner, &row);
    press(&mut runner, &row);
    let action = strings::traces_action(Some("read src/a.rs"));
    wait(&mut runner, &action);
    assert_eq!(labels(&runner, &strings::traces_check(Some(1), false)), 1);
    assert_eq!(labels(&runner, &strings::traces_ending(None)), 1);

    trace(&data, 0);
    press(&mut runner, strings::PROVIDERS_REFRESH());
    wait(&mut runner, &strings::traces_check(Some(0), false));
    assert_eq!(labels(&runner, &strings::traces_check(Some(1), false)), 0);
    let passed = strings::traces_ending(Some((Some(true), None)));
    assert_eq!(labels(&runner, &passed), 1, "the ending is the trace's own");

    press(&mut runner, strings::TRACES_BACK());
    assert_eq!(labels(&runner, &action), 0);
    assert_eq!(labels(&runner, &row), 1);
}
