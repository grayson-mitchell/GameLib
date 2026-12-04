//! The helper-run port the golden/helper, golden/uninstall and golden/validate replays share (90.1-13).
//!
//! It sits in front of [`Scripted`]'s [`HelperRun`], which checks each run's argv and timeout against
//! the step's recorded `spawns`, and adds the three things the shell's port does that a recorded reply
//! only describes:
//!
//! - [`HelperRun::helper_path`]: the bundled helper, here `<HOME>/<relative>` of the case's fake HOME
//!   (present or not as the case seeded it), spelled exactly as the recording spells it;
//! - the HelperRun contract on a run that did not end normally (`ports.rs`): a recorded `timedOut` or
//!   `truncated` reply answers `code: None`, and a spawn that threw (`reject`) answers empty output with
//!   `code: None`, as the TS `createSteamInstallAppRun` seam mapped them;
//! - a cancel during a `--wait` run: when armed with [`HelperPort::abort_on_next_run`], the run's
//!   cancel token fires as the run starts, as the oracle aborted the game's controller mid-wait.
//!
//! Lives in a sub-directory so cargo does not build it as a test binary of its own.
#![allow(dead_code)]

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gamelib_steaminstall::plan::CancelToken;
use gamelib_steaminstall::ports::{HelperOutput, HelperRun};
use serde_json::Value;

use crate::common::{FakeHome, Scripted, Step};

pub struct HelperPort {
    inner: Arc<Scripted>,
    helper: PathBuf,
    replies: Mutex<VecDeque<Value>>,
    abort_next: AtomicBool,
}

impl HelperPort {
    /// The port over `inner`, with the helper at `<HOME>/<relative>` (`relative` uses `/`).
    pub fn new(inner: Arc<Scripted>, home: &FakeHome, relative: &str) -> Arc<HelperPort> {
        Arc::new(HelperPort {
            inner,
            helper: PathBuf::from(home.expand_text(&format!("<HOME>/{relative}"))),
            replies: Mutex::new(VecDeque::new()),
            abort_next: AtomicBool::new(false),
        })
    }

    /// Loads `step`'s recorded replies; call beside [`Scripted::begin`].
    pub fn begin(&self, step: &Step) {
        let replies = step
            .spawns()
            .iter()
            .map(|spawn| spawn["reply"].clone())
            .collect();
        *self.replies.lock().unwrap_or_else(|e| e.into_inner()) = replies;
    }

    /// The next cancellable run cancels its token as it starts.
    pub fn abort_on_next_run(&self) {
        self.abort_next.store(true, Ordering::SeqCst);
    }
}

impl HelperRun for HelperPort {
    fn run(&self, argv: Vec<String>, timeout: Duration) -> HelperOutput {
        let reply = self
            .replies
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .pop_front()
            .unwrap_or(Value::Null);
        let mut out = self.inner.run(argv, timeout);
        if reply.get("reject").is_some() {
            return HelperOutput::default();
        }
        if reply["timedOut"] == Value::Bool(true) || reply["truncated"] == Value::Bool(true) {
            out.code = None;
        }
        out
    }

    fn helper_path(&self) -> Option<PathBuf> {
        Some(self.helper.clone())
    }

    fn run_cancellable(
        &self,
        argv: Vec<String>,
        timeout: Duration,
        cancel: &CancelToken,
    ) -> HelperOutput {
        if self.abort_next.swap(false, Ordering::SeqCst) {
            cancel.cancel();
        }
        self.run(argv, timeout)
    }
}
