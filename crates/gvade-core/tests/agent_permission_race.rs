//! A cancel against a policy that answers from another thread (done-when 3 and 13 of T6).

use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use gvade_core::agent::acp::{RequestPermissionRequest, ToolCallUpdate, ToolCallUpdateFields};
use gvade_core::agent::permission::{PermissionDesk, PermissionReply};

const WAIT: Duration = Duration::from_secs(10);

/// How long a cancel that does not wait is given to show it.
const GRACE: Duration = Duration::from_millis(500);

/// A desk whose policy keeps its replies for later.
fn desk() -> (PermissionDesk, Receiver<PermissionReply>) {
    let (asked, replies) = mpsc::channel();
    let asked = Mutex::new(asked);
    let policy = move |_: &RequestPermissionRequest, reply: PermissionReply| {
        let _ = asked.lock().expect("the sender").send(reply);
    };
    (PermissionDesk::new(Arc::new(policy)), replies)
}

fn request() -> RequestPermissionRequest {
    let call = ToolCallUpdate::new("call", ToolCallUpdateFields::new());
    RequestPermissionRequest::new("session", call, Vec::new())
}

#[test]
fn an_answer_being_written_is_done_before_the_agent_is_told_of_the_cancel() {
    let (desk, replies) = desk();
    let written = Arc::new(Mutex::new(Vec::new()));
    let (started, writing) = mpsc::channel();
    let (release, released) = mpsc::channel::<()>();
    let log = written.clone();
    // An answer that is in the middle of its write until released.
    desk.ask(&request(), move |_| {
        let _ = started.send(());
        let _ = released.recv_timeout(WAIT);
        log.lock().expect("the log").push("allow");
    });
    let reply = replies.recv_timeout(WAIT).expect("the reply");
    let policy = thread::spawn(move || reply.select("allow"));
    writing.recv_timeout(WAIT).expect("the answer started");
    let (told, telling) = mpsc::channel();
    let log = written.clone();
    let cancel = thread::spawn(move || {
        desk.cancel_turn_after(|| {
            log.lock().expect("the log").push("interrupt");
            let _ = told.send(());
        });
    });
    assert_eq!(
        telling.recv_timeout(GRACE),
        Err(RecvTimeoutError::Timeout),
        "told while an allow was still being written"
    );
    release.send(()).expect("the answer waits");
    telling.recv_timeout(WAIT).expect("told");
    assert!(policy.join().expect("the policy"));
    cancel.join().expect("the cancel");
    assert_eq!(*written.lock().expect("the log"), ["allow", "interrupt"]);
}

#[test]
fn an_answer_that_cancels_the_turn_does_not_wait_for_itself() {
    let (desk, replies) = desk();
    let inner = desk.clone();
    let (done, finished) = mpsc::channel();
    desk.ask(&request(), move |_| {
        inner.cancel_turn();
        let _ = done.send(());
    });
    let reply = replies.recv_timeout(WAIT).expect("the reply");
    thread::spawn(move || reply.select("allow"));
    finished.recv_timeout(WAIT).expect("no deadlock");
}
