//! Work on an OS thread of its own, awaited from async code: the one spelling of it for the shell and the domain crates.
//!
//! Crate ports and engine ops drive a runtime of their own and refuse a thread that carries a tokio runtime context.
//! Every runtime worker and every blocking-pool thread carries one; a plain thread carries none.

use std::future::Future;

/// Why [`on_plain_thread`] has no answer. Each caller maps it to its own fixed words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlainThreadError {
    /// The OS did not start the thread; the work never ran.
    NotStarted,
    /// The work panicked.
    Panicked,
}

/// Runs `work` on a plain OS thread named `name` and answers a future of its result.
///
/// The thread starts at the call, not at the first poll. The future parks no thread, needs no runtime, and always
/// resolves: a panic drops the sending half, which wakes it. Whatever `work` captured is dropped before the answer is
/// sent, so a shutdown registrant moved into it is gone by the time the caller has the answer. Dropping the future does
/// not end the work: `work` brings its own bound, and holds its own registrant where exit must wait for it.
pub fn on_plain_thread<T, F>(
    name: &str,
    work: F,
) -> impl Future<Output = Result<T, PlainThreadError>> + Send + 'static
where
    F: FnOnce() -> T + Send + 'static,
    T: Send + 'static,
{
    let (tx, rx) = tokio::sync::oneshot::channel();
    let started = std::thread::Builder::new()
        .name(name.to_string())
        .spawn(move || {
            // A caller that stopped waiting has dropped the receiver; its answer goes nowhere.
            drop(tx.send(work()));
        })
        .is_ok();
    async move {
        if !started {
            return Err(PlainThreadError::NotStarted);
        }
        rx.await.map_err(|_| PlainThreadError::Panicked)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shutdown::Shutdown;
    use std::sync::mpsc;
    use std::sync::Arc;
    use std::task::{Context, Poll, Wake, Waker};
    use std::time::{Duration, Instant};

    struct Unpark(std::thread::Thread);

    impl Wake for Unpark {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }

    /// Polls only when woken, so an answer that forgot its wake fails here instead of passing on a re-poll.
    fn block_on<T>(future: impl Future<Output = T>) -> T {
        let waker = Waker::from(Arc::new(Unpark(std::thread::current())));
        let mut cx = Context::from_waker(&waker);
        let mut future = Box::pin(future);
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if let Poll::Ready(out) = future.as_mut().poll(&mut cx) {
                return out;
            }
            std::thread::park_timeout(deadline.saturating_duration_since(Instant::now()));
            assert!(Instant::now() < deadline, "the future was never woken");
        }
    }

    #[test]
    fn the_work_runs_on_a_named_thread_of_its_own() {
        let ran_on = block_on(on_plain_thread("core-plain-test", || {
            let me = std::thread::current();
            (me.id(), me.name().map(str::to_string))
        }))
        .expect("the work ran");
        assert_ne!(ran_on.0, std::thread::current().id());
        assert_eq!(ran_on.1.as_deref(), Some("core-plain-test"));
    }

    #[test]
    fn the_thread_starts_at_the_call_and_the_caller_is_not_blocked() {
        let (started_tx, started_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel::<()>();
        let future = on_plain_thread("core-plain-eager", move || {
            started_tx.send(()).ok();
            release_rx.recv_timeout(Duration::from_secs(10)).is_ok()
        });
        started_rx
            .recv_timeout(Duration::from_secs(10))
            .expect("the work started without a poll");
        release_tx.send(()).unwrap();
        assert_eq!(block_on(future), Ok(true));
    }

    #[test]
    fn a_panic_wakes_the_caller_with_an_error() {
        let (release_tx, release_rx) = mpsc::channel::<()>();
        let future = on_plain_thread("core-plain-panic", move || -> u8 {
            release_rx.recv_timeout(Duration::from_secs(10)).ok();
            panic!("work that fails")
        });
        let releaser = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            release_tx.send(()).ok();
        });
        assert_eq!(block_on(future), Err(PlainThreadError::Panicked));
        releaser.join().unwrap();
    }

    #[test]
    fn a_captured_registrant_is_gone_before_the_answer() {
        let shutdown = Shutdown::new();
        for _ in 0..200 {
            let registrant = shutdown.register("core-plain-registrant");
            let answered = block_on(on_plain_thread("core-plain-reg", move || {
                let _registrant = registrant;
            }));
            assert_eq!(answered, Ok(()));
            assert!(shutdown.held().is_empty());
        }
    }

    #[test]
    fn a_caller_that_stopped_waiting_does_not_end_the_work() {
        let (release_tx, release_rx) = mpsc::channel::<()>();
        let (done_tx, done_rx) = mpsc::channel();
        drop(on_plain_thread("core-plain-dropped", move || {
            release_rx.recv_timeout(Duration::from_secs(10)).ok();
            done_tx.send(()).ok();
        }));
        release_tx.send(()).unwrap();
        done_rx
            .recv_timeout(Duration::from_secs(10))
            .expect("the work ran to its end");
    }
}
