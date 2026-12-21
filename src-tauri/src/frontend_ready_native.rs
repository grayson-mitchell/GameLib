//! Whether the renderer is ready, and the pushes held until it is (98.4-07).
//!
//! The renderer reports `frontendReady` once its listeners are up; a push sent to it before that is lost. A link that arrives
//! with a starting GameLib (a cold link) may decide, before the renderer exists, that it wants the renderer to open an install
//! dialog. That push is handed to [`FrontendReady::when_ready`], which runs it at once when the renderer is ready and otherwise
//! holds it, in order, until [`FrontendReady::mark_ready`] releases every held push exactly once.
//!
//! The flag is also the "is this a cold link" signal (`gamelib_app::links::is_cold`): a link is cold while it is unset.
//!
//! Bounded: at most [`HELD_CAP`] pushes are held; one more is dropped with a fixed log line, so a link storm before the renderer
//! is up cannot grow memory without bound (T-98.4-20). No thread, timer or process starts here, and nothing waits.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use crate::shell_log;

/// A push held until the renderer is ready.
pub(crate) type HeldPush = Box<dyn FnOnce() + Send>;

/// The most pushes held at once.
pub(crate) const HELD_CAP: usize = 16;

/// The renderer-ready flag and the queue of pushes held until it is set.
pub(crate) struct FrontendReady {
    ready: AtomicBool,
    held: Mutex<VecDeque<HeldPush>>,
}

impl FrontendReady {
    pub(crate) fn new() -> FrontendReady {
        FrontendReady {
            ready: AtomicBool::new(false),
            held: Mutex::new(VecDeque::new()),
        }
    }

    /// Whether the renderer has reported ready.
    pub(crate) fn is_ready(&self) -> bool {
        self.ready.load(Ordering::SeqCst)
    }

    /// Marks the renderer ready and runs every held push, in the order they were held. Calling it again runs nothing: each push
    /// runs once.
    pub(crate) fn mark_ready(&self) {
        // The flag is set under the queue's lock, so a push that checks the flag then queues cannot slip between the two.
        let released = {
            let mut held = self
                .held
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            self.ready.store(true, Ordering::SeqCst);
            std::mem::take(&mut *held)
        };
        for push in released {
            push();
        }
    }

    /// Runs `push` now when the renderer is ready, otherwise holds it until [`FrontendReady::mark_ready`]. A push that does not
    /// fit in the queue is dropped and logged.
    pub(crate) fn when_ready(&self, push: HeldPush) {
        let mut held = self
            .held
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if self.ready.load(Ordering::SeqCst) {
            drop(held);
            push();
            return;
        }
        if held.len() >= HELD_CAP {
            drop(held);
            shell_log("frontend ready: the queue of held pushes is full, dropping one");
            return;
        }
        held.push_back(push);
    }
}

/// The process's one flag and queue.
pub(crate) fn global() -> &'static Arc<FrontendReady> {
    static GLOBAL: OnceLock<Arc<FrontendReady>> = OnceLock::new();
    GLOBAL.get_or_init(|| Arc::new(FrontendReady::new()))
}

/// The renderer reported `frontendReady`: releases the held pushes of the process's queue.
pub(crate) fn mark_ready() {
    global().mark_ready();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    fn recorder() -> (Arc<Mutex<Vec<usize>>>, impl Fn(usize) -> HeldPush) {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let make = {
            let seen = Arc::clone(&seen);
            move |n: usize| -> HeldPush {
                let seen = Arc::clone(&seen);
                Box::new(move || seen.lock().unwrap().push(n))
            }
        };
        (seen, make)
    }

    #[test]
    fn is_ready_is_false_then_true() {
        let ready = FrontendReady::new();
        assert!(!ready.is_ready());
        ready.mark_ready();
        assert!(ready.is_ready());
    }

    #[test]
    fn when_ready_runs_at_once_after_ready() {
        let ready = FrontendReady::new();
        let (seen, push) = recorder();
        ready.mark_ready();
        ready.when_ready(push(1));
        assert_eq!(*seen.lock().unwrap(), vec![1]);
    }

    #[test]
    fn held_pushes_keep_order_and_run_once() {
        let ready = FrontendReady::new();
        let (seen, push) = recorder();
        ready.when_ready(push(1));
        ready.when_ready(push(2));
        ready.when_ready(push(3));
        assert!(seen.lock().unwrap().is_empty(), "nothing runs before ready");
        ready.mark_ready();
        assert_eq!(*seen.lock().unwrap(), vec![1, 2, 3]);
        ready.mark_ready();
        assert_eq!(
            *seen.lock().unwrap(),
            vec![1, 2, 3],
            "a second ready runs nothing"
        );
    }

    #[test]
    fn the_queue_is_bounded_and_drops_the_overflow() {
        let ready = FrontendReady::new();
        let ran = Arc::new(AtomicUsize::new(0));
        for _ in 0..(HELD_CAP + 5) {
            let ran = Arc::clone(&ran);
            ready.when_ready(Box::new(move || {
                ran.fetch_add(1, Ordering::SeqCst);
            }));
        }
        ready.mark_ready();
        assert_eq!(ran.load(Ordering::SeqCst), HELD_CAP);
    }
}
