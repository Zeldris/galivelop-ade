//! The local providers view (T20), headless, against a fake Ollama on a port the system picks: no test touches the
//! real ports.
#![allow(dead_code)]

#[path = "../../gvade-core/tests/common/mod.rs"]
mod common;

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use common::*;
use freya::prelude::*;
use freya_testing::prelude::*;
use gvade::model::{Model, SharedGit};
use gvade::strings;
use gvade::views::header::Header;
use gvade::views::providers_dialog::ProvidersDialog;
use gvade_core::git::GitCli;
use gvade_core::providers::{ProviderState, SESSION_CONTEXT};
use gvade_core::state::StateFile;

fn git_cli() -> SharedGit {
    Arc::new(GitCli::default())
}

/// An Ollama with one model loaded with 4096 tokens of context.
fn fake_ollama() -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut request = [0; 1024];
            let read = stream.read(&mut request).unwrap_or(0);
            let body = if request[..read].starts_with(b"GET /api/version") {
                r#"{"version":"0.9.0"}"#
            } else {
                r#"{"models":[{"name":"tiny","context_length":4096}]}"#
            };
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    address
}

/// A port nothing listens on.
fn nobody() -> SocketAddr {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
}

/// The header and the view over a model whose providers are the fake ones.
struct Alone {
    state_file: StateFile,
    ollama: SocketAddr,
    llama_server: SocketAddr,
}

impl PartialEq for Alone {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Component for Alone {
    fn render(&self) -> impl IntoElement {
        let mut model = gvade::use_model(&git_cli(), Some(&self.state_file));
        let (ollama, llama_server) = (self.ollama, self.llama_server);
        use_hook(move || model.write().set_provider_addresses(ollama, llama_server));
        let open = model.read().providers().is_some();
        rect()
            .expanded()
            .child(Header)
            .maybe_child(open.then_some(ProvidersDialog))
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
fn a_short_context_is_listed_with_its_warning() {
    let dir = scratch();
    let state_file = StateFile::at(dir.path().join("config").join("recent.json"));
    let root = repo(dir.path(), "alpha");
    Model::load(git_cli(), Some(state_file.clone()))
        .open(&root)
        .expect("opens");
    let (ollama, llama_server) = (fake_ollama(), nobody());
    let app = move || Alone {
        state_file: state_file.clone(),
        ollama,
        llama_server,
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
            (element.accessibility().builder.label() == Some(strings::PROVIDERS_TITLE())).then(
                || {
                    let area = node.layout().area;
                    (
                        f64::from((area.min_x() + area.max_x()) / 2.),
                        f64::from((area.min_y() + area.max_y()) / 2.),
                    )
                },
            )
        })
        .expect("the header's button");
    runner.click_cursor(button);
    let started = Instant::now();
    while labels(&runner, "tiny") == 0 || labels(&runner, strings::PROVIDER_NOT_RUNNING()) == 0 {
        assert!(started.elapsed() < Duration::from_secs(10), "no answer");
        runner.poll_n(Duration::from_millis(5), 1);
        runner.sync_and_update();
    }
    assert_eq!(labels(&runner, &strings::model_context(4096)), 1);
    assert_eq!(
        labels(&runner, &strings::context_short(SESSION_CONTEXT)),
        1,
        "the short context has no warning"
    );
}

#[test]
fn an_older_refresh_does_not_overwrite_a_newer_one() {
    let mut model = Model::load(git_cli(), None);
    drop(model.take_jobs());
    model.set_provider_addresses(nobody(), nobody());
    model.open_providers();
    let old = model.take_jobs();
    model.set_provider_addresses(fake_ollama(), nobody());
    model.refresh_providers();
    for job in model.take_jobs().into_iter().chain(old) {
        let outcome = job.run();
        model.apply(outcome);
    }
    let view = model.providers().expect("open");
    assert!(
        matches!(view.ollama, Some(ProviderState::Running { .. })),
        "{:?}",
        view.ollama
    );
    model.close_providers();
    assert!(model.providers().is_none());
}
