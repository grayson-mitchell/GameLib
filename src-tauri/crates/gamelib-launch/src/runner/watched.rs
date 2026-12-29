//! An output sink that reads a store helper's stream as it arrives (quick 261228-8i2). A result keeps only the last
//! [`super::stream::WINDOW_BYTES`] of each pipe, so a line printed early in a long download is not in it.

use std::sync::{Arc, Mutex};

use gamelib_core::helper_output::{Heard, Helper, OutputWatch};
use gamelib_core::process::Pipe;

use super::lock;
use super::stream::OutputSink;

/// Watches a run's output and passes everything on to the sink it wraps. For a run that observes: one that does not can
/// be joined to another run, and then this sink hears nothing.
pub struct WatchedSink {
    inner: Arc<dyn OutputSink>,
    watch: Mutex<OutputWatch>,
}

impl WatchedSink {
    pub fn new(helper: Helper, inner: Arc<dyn OutputSink>) -> Arc<WatchedSink> {
        Arc::new(WatchedSink {
            inner,
            watch: Mutex::new(OutputWatch::new(helper)),
        })
    }

    /// What the run has said so far.
    pub fn heard(&self) -> Heard {
        lock(&self.watch).heard()
    }

    /// Whether the run has printed nothing at all.
    pub fn silent(&self) -> bool {
        lock(&self.watch).silent()
    }
}

impl OutputSink for WatchedSink {
    fn chunk(&self, pipe: Pipe, text: &str) {
        lock(&self.watch).chunk(pipe, text);
        self.inner.chunk(pipe, text);
    }

    fn spawned(&self, pid: u32) {
        self.inner.spawned(pid);
    }

    fn helper_spawned(&self, pid: u32) {
        self.inner.helper_spawned(pid);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Kept(Mutex<Vec<String>>);

    impl OutputSink for Kept {
        fn chunk(&self, pipe: Pipe, text: &str) {
            lock(&self.0).push(format!("{pipe:?} {text}"));
        }

        fn spawned(&self, pid: u32) {
            lock(&self.0).push(format!("spawned {pid}"));
        }

        fn helper_spawned(&self, pid: u32) {
            lock(&self.0).push(format!("helper {pid}"));
        }
    }

    #[test]
    fn everything_is_passed_on_and_the_lines_are_heard() {
        let kept = Arc::new(Kept::default());
        let watched = WatchedSink::new(Helper::Gogdl, kept.clone());
        watched.spawned(1);
        watched.helper_spawned(2);
        assert!(watched.silent());
        watched.chunk(Pipe::Stderr, "[TASK_EXEC] CRITICAL: Task ");
        watched.chunk(Pipe::Stderr, "writer failed\n");
        assert!(watched.heard().failed);
        assert!(!watched.silent());
        assert_eq!(
            *lock(&kept.0),
            [
                "spawned 1",
                "helper 2",
                "Stderr [TASK_EXEC] CRITICAL: Task ",
                "Stderr writer failed\n",
            ]
        );
    }
}
