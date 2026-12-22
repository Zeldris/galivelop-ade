//! Writing the state file from its own thread (T44), so that a slow disk does not hold its caller.

use std::io;
use std::panic::{self, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use crate::state::{AppState, SetAside, StateError, StateFile};

/// How long dropping a [`StateWriter`] waits for the last write before leaving it to its thread.
const DROP_TIMEOUT: Duration = Duration::from_secs(5);

/// What one write gave.
pub type WriteResult = Result<Option<SetAside>, StateError>;

/// One thread that owns the [`StateFile`] and writes one state at a time. Only the newest waiting state is kept.
/// A failed write is not retried.
///
/// Dropping it still writes the last waiting state: the drop waits for the thread up to five seconds and then
/// returns, leaving the thread writing on its own, so a stuck disk does not hang it. If the process ends before that
/// write does, no half-written file is left, since `save` renames a temporary file into place. Results not taken by
/// then are lost, set-aside notices included: call [`flush`](Self::flush) and [`take_results`](Self::take_results)
/// first.
///
/// Use one writer per file and process: after a drop that timed out, the old thread can still write its state over
/// that of a second writer.
#[derive(Debug)]
pub struct StateWriter {
    shared: Arc<Shared>,
    drop_timeout: Duration,
}

#[derive(Debug, Default)]
struct Shared {
    inner: Mutex<Inner>,
    changed: Condvar,
}

#[derive(Debug, Default)]
struct Inner {
    waiting: Option<(u64, AppState)>,
    /// The number of the last state given.
    given: u64,
    /// The number of the last state written (tried).
    settled: u64,
    results: Vec<(u64, WriteResult)>,
    closed: bool,
    done: bool,
}

impl Shared {
    // Nothing that can panic runs under the lock, so a poisoned one still holds sound data.
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn wait_while(
        &self,
        timeout: Duration,
        condition: impl FnMut(&mut Inner) -> bool,
    ) -> MutexGuard<'_, Inner> {
        self.changed
            .wait_timeout_while(self.lock(), timeout, condition)
            .unwrap_or_else(PoisonError::into_inner)
            .0
    }

    fn run(&self, path: PathBuf, mut save: impl FnMut(&AppState) -> WriteResult) {
        loop {
            let mut inner = self
                .changed
                .wait_while(self.lock(), |inner| {
                    inner.waiting.is_none() && !inner.closed
                })
                .unwrap_or_else(PoisonError::into_inner);
            let Some((number, state)) = inner.waiting.take() else {
                inner.done = true;
                self.changed.notify_all();
                return;
            };
            drop(inner);
            let result =
                panic::catch_unwind(AssertUnwindSafe(|| save(&state))).unwrap_or_else(|_| {
                    Err(StateError::Write {
                        path: path.clone(),
                        source: io::Error::other("the state writer panicked"),
                        set_aside: None,
                    })
                });
            let mut inner = self.lock();
            inner.settled = number;
            inner.results.push((number, result));
            self.changed.notify_all();
        }
    }
}

impl StateWriter {
    /// Starts the thread that writes `file`.
    pub fn new(file: StateFile) -> Self {
        let path = file.path().to_path_buf();
        Self::start(path, move |state| file.save(state), DROP_TIMEOUT)
    }

    fn start(
        path: PathBuf,
        save: impl FnMut(&AppState) -> WriteResult + Send + 'static,
        drop_timeout: Duration,
    ) -> Self {
        let shared = Arc::new(Shared::default());
        let worker = Arc::clone(&shared);
        thread::spawn(move || worker.run(path, save));
        Self {
            shared,
            drop_timeout,
        }
    }

    /// Gives a state to write, replacing one still waiting, without waiting for the disk. Returns its number, which
    /// grows with each call.
    pub fn write(&self, state: AppState) -> u64 {
        let mut inner = self.shared.lock();
        inner.given += 1;
        let number = inner.given;
        inner.waiting = Some((number, state));
        self.shared.changed.notify_all();
        number
    }

    /// The writes finished since the last call, oldest first, without waiting. A replaced state has no result: the
    /// result of number `n` settles every number up to `n`.
    pub fn take_results(&self) -> Vec<(u64, WriteResult)> {
        std::mem::take(&mut self.shared.lock().results)
    }

    /// Waits until everything given so far was written (tried), up to `timeout`; whether it was. The results say
    /// whether it succeeded.
    pub fn flush(&self, timeout: Duration) -> bool {
        let given = self.shared.lock().given;
        self.shared
            .wait_while(timeout, |inner| inner.settled < given)
            .settled
            >= given
    }
}

impl Drop for StateWriter {
    fn drop(&mut self) {
        self.shared.lock().closed = true;
        self.shared.changed.notify_all();
        drop(
            self.shared
                .wait_while(self.drop_timeout, |inner| !inner.done),
        );
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{Receiver, Sender, channel};

    use super::*;

    /// How long a test waits for something that must happen.
    const DEADLINE: Duration = Duration::from_secs(20);

    fn state(name: &str) -> AppState {
        let mut state = AppState::default();
        state.add_repos_folder(name.into());
        state
    }

    /// A writer on a disk that holds each save until the test releases it.
    struct Blocked {
        writer: StateWriter,
        entered: Receiver<AppState>,
        release: Sender<()>,
    }

    fn blocked(drop_timeout: Duration) -> Blocked {
        let (enter, entered) = channel();
        let (release, released) = channel();
        let save = move |state: &AppState| {
            enter.send(state.clone()).unwrap();
            // A test that ends drops the sender, which frees the thread.
            let _ = released.recv();
            Ok(None)
        };
        Blocked {
            writer: StateWriter::start("state".into(), save, drop_timeout),
            entered,
            release,
        }
    }

    fn numbers(results: &[(u64, WriteResult)]) -> Vec<u64> {
        results.iter().map(|(number, _)| *number).collect()
    }

    #[test]
    fn only_the_newest_waiting_state_is_written_one_at_a_time() {
        let disk = blocked(DEADLINE);
        assert_eq!(disk.writer.write(state("a")), 1);
        assert_eq!(disk.entered.recv_timeout(DEADLINE).unwrap(), state("a"));
        assert_eq!(disk.writer.write(state("b")), 2);
        assert_eq!(disk.writer.write(state("c")), 3);
        assert!(disk.entered.try_recv().is_err(), "a second write at once");
        assert!(disk.writer.take_results().is_empty());
        disk.release.send(()).unwrap();
        assert_eq!(disk.entered.recv_timeout(DEADLINE).unwrap(), state("c"));
        disk.release.send(()).unwrap();
        assert!(disk.writer.flush(DEADLINE));
        assert_eq!(numbers(&disk.writer.take_results()), [1, 3]);
        assert!(disk.writer.take_results().is_empty());
    }

    #[test]
    fn flush_gives_up_on_a_slow_disk() {
        let disk = blocked(DEADLINE);
        assert!(
            disk.writer.flush(Duration::ZERO),
            "nothing given, nothing waits"
        );
        disk.writer.write(state("a"));
        disk.entered.recv_timeout(DEADLINE).unwrap();
        assert!(!disk.writer.flush(Duration::from_millis(20)));
        disk.release.send(()).unwrap();
        assert!(disk.writer.flush(DEADLINE));
    }

    #[test]
    fn dropping_does_not_hang_on_a_stuck_disk_and_the_last_state_is_still_written() {
        let Blocked {
            writer,
            entered,
            release,
        } = blocked(Duration::from_millis(20));
        writer.write(state("a"));
        entered.recv_timeout(DEADLINE).unwrap();
        writer.write(state("b"));
        let (dropped, done) = channel();
        thread::spawn(move || {
            drop(writer);
            dropped.send(()).unwrap();
        });
        done.recv_timeout(DEADLINE).expect("the drop hangs");
        release.send(()).unwrap();
        assert_eq!(entered.recv_timeout(DEADLINE).unwrap(), state("b"));
    }

    #[test]
    fn a_save_that_panics_is_a_failed_write_and_the_next_one_runs() {
        let mut first = true;
        let save = move |_: &AppState| {
            if std::mem::take(&mut first) {
                panic!("disk on fire");
            }
            Ok(None)
        };
        let writer = StateWriter::start("state".into(), save, DEADLINE);
        writer.write(state("a"));
        assert!(writer.flush(DEADLINE), "flush still waits");
        let results = writer.take_results();
        let [(1, Err(error))] = results.as_slice() else {
            panic!("{results:?}");
        };
        assert!(error.to_string().contains("panicked"), "{error}");
        writer.write(state("b"));
        assert!(writer.flush(DEADLINE));
        assert!(matches!(writer.take_results().as_slice(), [(2, Ok(None))]));
    }
}
