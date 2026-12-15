//! A real stand-in process for the session's unit tests (96.2 WR-03 and WR-05): a `sleep` spawned through
//! gamelib-proc's spec runner, so it is a `SpawnClass::Helper` child in its own process group, registered in the
//! `ChildSet`, like every other spawn in this crate (the Rust shutdown contract; the crate source holds no bare
//! `Command`). A test reads its pid and start-time stamp, asks whether it is still running, and waits for it to end;
//! dropping it cancels the run, which kills the child.
//!
//! The run is driven on its own thread and current-thread runtime, so a test on a paused tokio clock neither drives it
//! nor is moved by it.

use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::Arc;
use std::time::Duration;

use gamelib_core::process::{PostExit, ProcSpec, SpecOutput, SpecRunner};
use gamelib_proc::spec::SpecProcRunner;
use tokio_util::sync::CancellationToken;

/// One stand-in child: a `sleep 30` that ends when the test signals it or drops the handle.
pub(crate) struct StandIn {
    /// The child's pid.
    pub pid: u32,
    cancel: CancellationToken,
    ended: Receiver<SpecOutput>,
    seen_end: bool,
}

impl StandIn {
    /// Spawns the child and waits (up to 5 s) for its pid.
    pub fn spawn(label: &'static str) -> StandIn {
        let (pid_tx, pid_rx) = mpsc::channel();
        let (end_tx, ended) = mpsc::channel();
        let cancel = CancellationToken::new();
        let run_cancel = cancel.clone();
        std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("a stand-in runtime");
            let mut spec = ProcSpec::new(label, "sleep");
            spec.argv = vec!["30".to_string()];
            spec.timeout = Some(Duration::from_secs(60));
            spec.cancel = Some(run_cancel);
            spec.post_exit = PostExit::Grace(Duration::ZERO);
            spec.on_spawn = Some(Arc::new(move |pid| {
                let _ = pid_tx.send(pid);
            }));
            let output = runtime.block_on(SpecProcRunner.run(spec, None));
            let _ = end_tx.send(output);
        });
        let pid = pid_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("the stand-in child started");
        StandIn {
            pid,
            cancel,
            ended,
            seen_end: false,
        }
    }

    /// `true` while the child has not ended.
    pub fn running(&mut self) -> bool {
        if self.seen_end {
            return false;
        }
        match self.ended.try_recv() {
            Err(TryRecvError::Empty) => true,
            Ok(_) | Err(TryRecvError::Disconnected) => {
                self.seen_end = true;
                false
            }
        }
    }

    /// Waits up to `within` for the child to end; `true` when it did.
    pub fn wait_ended(&mut self, within: Duration) -> bool {
        if self.seen_end {
            return true;
        }
        if self.ended.recv_timeout(within).is_ok() {
            self.seen_end = true;
        }
        self.seen_end
    }
}

impl Drop for StandIn {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}
