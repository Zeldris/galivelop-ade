//! The GPU view (T18), headless, against a fake `grun`: a shell script, so Unix only.
#![cfg(unix)]
#![allow(dead_code)]

#[path = "../../gvade-core/tests/common/mod.rs"]
mod common;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use common::*;
use freya::prelude::*;
use freya_testing::prelude::*;
use gvade::model::{Model, SharedGit};
use gvade::strings;
use gvade::views::gpu_dialog::GpuDialog;
use gvade::views::header::Header;
use gvade_core::git::GitCli;
use gvade_core::gpu::{Holder, Wait};
use gvade_core::state::StateFile;

const REPORT: &str = r#"{"schema":"grun.status/0","resources":{"gpu":{"busy":true,
    "holder":{"app":"painter","pid":41,"entry":"7","since":"10:00"},
    "waits":[{"app":"speaker","pid":42}]}}}"#;

fn git_cli() -> SharedGit {
    Arc::new(GitCli::default())
}

/// The header and the view over a model that runs the fake `grun`.
struct Alone {
    state_file: StateFile,
    grun: PathBuf,
}

impl PartialEq for Alone {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Component for Alone {
    fn render(&self) -> impl IntoElement {
        let mut model = gvade::use_model(&git_cli(), Some(&self.state_file));
        let grun = self.grun.clone();
        use_hook(move || model.write().set_gpu_program(grun));
        let open = model.read().gpu().is_some();
        rect()
            .expanded()
            .child(Header)
            .maybe_child(open.then_some(GpuDialog))
    }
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

#[test]
fn a_held_gpu_lists_holder_and_waiter_with_its_warning() {
    let dir = scratch();
    let state_file = StateFile::at(dir.path().join("config").join("recent.json"));
    let root = repo(dir.path(), "alpha");
    Model::load(git_cli(), Some(state_file.clone()))
        .open(&root)
        .expect("opens");
    let grun = dir.path().join("grun");
    fs::write(&grun, format!("#!/bin/sh\ncat <<'END'\n{REPORT}\nEND\n")).unwrap();
    fs::set_permissions(&grun, fs::Permissions::from_mode(0o755)).unwrap();
    let app = move || Alone {
        state_file: state_file.clone(),
        grun: grun.clone(),
    };
    let (mut runner, ()) = TestingRunner::new(
        move || app().into_element(),
        (1280., 800.).into(),
        |_| {},
        1.,
    );
    runner.sync_and_update();
    runner.sync_and_update();
    let button = runner
        .find(|node, element| {
            (element.accessibility().builder.label() == Some(strings::GPU_TITLE())).then(|| {
                let area = node.layout().area;
                (
                    f64::from((area.min_x() + area.max_x()) / 2.),
                    f64::from((area.min_y() + area.max_y()) / 2.),
                )
            })
        })
        .expect("the header's button");
    runner.click_cursor(button);
    let started = Instant::now();
    while labels(&runner, strings::GPU_HELD()) == 0 {
        assert!(started.elapsed() < Duration::from_secs(10), "no answer");
        runner.poll_n(Duration::from_millis(5), 1);
        runner.sync_and_update();
    }
    let holder = Holder {
        app: Some("painter".into()),
        pid: Some(41),
        entry: Some("7".into()),
        since: Some("10:00".into()),
    };
    let waiter = Wait {
        app: Some("speaker".into()),
        pid: Some(42),
        ..Wait::default()
    };
    assert_eq!(
        labels(&runner, &strings::gpu_held_warning(&holder)),
        1,
        "the held GPU has no warning with its holder"
    );
    assert_eq!(labels(&runner, &strings::gpu_wait(&waiter)), 1);
    assert_eq!(labels(&runner, strings::GPU_FREE()), 0);
}
