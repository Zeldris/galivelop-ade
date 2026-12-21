//! The provider probe (T20) against a fake server on an ephemeral loopback port.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::thread;
use std::time::{Duration, Instant};

use gvade_core::providers::{
    ContextVerdict, DEADLINE, LoadedModel, ProviderState, SESSION_CONTEXT, Unreadable,
    context_verdict, probe_llama_server, probe_ollama,
};

fn serve(answer: impl Fn(&str, &mut TcpStream) + Send + 'static) -> SocketAddr {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let address = listener.local_addr().unwrap();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut request = Vec::new();
            let mut byte = [0];
            while !request.ends_with(b"\r\n\r\n") && stream.read(&mut byte).unwrap_or(0) == 1 {
                request.push(byte[0]);
            }
            let request = String::from_utf8(request).unwrap();
            let path = request
                .strip_prefix("GET ")
                .expect("only GET is sent")
                .split(' ')
                .next()
                .unwrap();
            answer(path, &mut stream);
        }
    });
    address
}

fn sized(status: u16, body: &str) -> String {
    format!(
        "HTTP/1.1 {status} X\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )
}

fn chunked(body: &str) -> String {
    let (first, second) = body.split_at(body.len() / 2);
    format!(
        "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n{first}\r\n{:X};x=1\r\n{second}\r\n0\r\n\r\n",
        first.len(),
        second.len()
    )
}

fn ollama(ps: String) -> SocketAddr {
    serve(move |path, stream| {
        let response = match path {
            "/api/version" => sized(200, r#"{"version":"0.12.0"}"#),
            "/api/ps" => ps.clone(),
            _ => sized(404, ""),
        };
        stream.write_all(response.as_bytes()).unwrap();
    })
}

fn llama(health: String, props: String) -> SocketAddr {
    serve(move |path, stream| {
        let response = match path {
            "/health" => health.clone(),
            "/props" => props.clone(),
            _ => sized(404, ""),
        };
        stream.write_all(response.as_bytes()).unwrap();
    })
}

fn models(state: ProviderState) -> Vec<LoadedModel> {
    match state {
        ProviderState::Running { models, .. } => models,
        other => panic!("not running: {other:?}"),
    }
}

#[test]
fn nothing_listening_is_not_running() {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let address = listener.local_addr().unwrap();
    drop(listener);
    assert_eq!(probe_ollama(address), ProviderState::NotRunning);
    assert_eq!(probe_llama_server(address), ProviderState::NotRunning);
}

#[test]
fn ollama_lists_its_models_with_and_without_context() {
    let body = r#"{"models":[
        {"name":"cut:latest","size":5000,"size_vram":4000,"context_length":4096},
        {"name":"wide:latest","context_length":16384},
        {"name":"silent:latest"}]}"#;
    for response in [sized(200, body), chunked(body)] {
        let state = probe_ollama(ollama(response));
        let ProviderState::Running { version, models } = state else {
            panic!("not running: {state:?}");
        };
        assert_eq!(version.as_deref(), Some("0.12.0"));
        assert_eq!(
            models[0],
            LoadedModel {
                name: Some("cut:latest".into()),
                context: Some(4096),
                memory: Some(5000),
                gpu_memory: Some(4000),
            }
        );
        let verdicts: Vec<_> = models.iter().map(LoadedModel::verdict).collect();
        assert_eq!(
            verdicts,
            [
                ContextVerdict::Short,
                ContextVerdict::Ok,
                ContextVerdict::Unknown
            ]
        );
        assert_eq!(models[2].context, None);
    }
}

#[test]
fn ollama_with_nothing_loaded_is_running() {
    let state = probe_ollama(ollama(sized(200, r#"{"models":[]}"#)));
    assert_eq!(models(state), []);
}

#[test]
fn the_verdict_turns_at_the_session_context() {
    assert_eq!(
        context_verdict(Some(SESSION_CONTEXT - 1)),
        ContextVerdict::Short
    );
    assert_eq!(context_verdict(Some(SESSION_CONTEXT)), ContextVerdict::Ok);
}

#[test]
fn llama_server_loading_and_ready() {
    let busy = sized(503, r#"{"error":{"code":503,"message":"Loading model"}}"#);
    let loading = llama(busy.clone(), busy);
    assert_eq!(probe_llama_server(loading), ProviderState::Loading);

    let health = sized(200, r#"{"status":"ok"}"#);
    let props =
        r#"{"default_generation_settings":{"n_ctx":4096},"model_path":"/models/small.gguf"}"#;
    let ready = llama(health.clone(), sized(200, props));
    let model = models(probe_llama_server(ready)).remove(0);
    assert_eq!(model.name.as_deref(), Some("small.gguf"));
    assert_eq!(model.verdict(), ContextVerdict::Short);

    let props = r#"{"default_generation_settings":{},"model_alias":"mine","model_path":"/m.gguf"}"#;
    let silent = llama(health, sized(200, props));
    let model = models(probe_llama_server(silent)).remove(0);
    assert_eq!(model.name.as_deref(), Some("mine"));
    assert_eq!(model.verdict(), ContextVerdict::Unknown);
}

#[test]
fn a_wrong_answer_is_unreadable_with_its_reason() {
    let unreadable = |response: &str| probe_ollama(ollama(response.to_owned()));
    let malformed = ProviderState::Unreadable(Unreadable::Malformed);
    assert_eq!(unreadable(&sized(200, "{\"models\":")), malformed);
    assert_eq!(unreadable(&sized(200, "{}")), malformed);
    assert_eq!(unreadable("SSH-2.0-nope\r\n\r\n"), malformed);
    assert_eq!(
        unreadable(&sized(500, "")),
        ProviderState::Unreadable(Unreadable::Status(500))
    );
    let too_large = ProviderState::Unreadable(Unreadable::TooLarge);
    assert_eq!(
        unreadable("HTTP/1.1 200 OK\r\nContent-Length: 99999999\r\n\r\n"),
        too_large
    );
    assert_eq!(
        unreadable(&format!("HTTP/1.1 200 OK\r\n\r\n{}", " ".repeat(2 << 20))),
        too_large
    );
}

#[test]
fn a_server_that_never_answers_times_out() {
    let address = serve(|_, stream| {
        // Holds the connection until the probe gives up and closes it.
        let _ = stream.read(&mut [0]);
    });
    assert_eq!(
        probe_ollama(address),
        ProviderState::Unreadable(Unreadable::TimedOut)
    );
}

#[test]
fn a_server_that_drips_bytes_hits_the_overall_deadline() {
    let address = serve(|_, stream| {
        let _ = stream.write_all(b"HTTP/1.1 200 OK\r\n\r\n");
        while stream.write_all(b" ").is_ok() {
            thread::sleep(Duration::from_millis(100));
        }
    });
    let start = Instant::now();
    assert_eq!(
        probe_llama_server(address),
        ProviderState::Unreadable(Unreadable::TimedOut)
    );
    assert!(start.elapsed() < DEADLINE * 2);
}

#[test]
fn an_address_off_the_loopback_is_refused() {
    // TEST-NET-1: never routed, so a probe that did connect would not reach anyone.
    let address = SocketAddr::from(([192, 0, 2, 1], 11434));
    let refused = ProviderState::Unreadable(Unreadable::NotLoopback);
    assert_eq!(probe_ollama(address), refused);
    assert_eq!(probe_llama_server(address), refused);
}
