//! The one intake for every OS-delivered `gamelib://` URL (98.5-24).
//!
//! Every source of such a URL calls [`Intake::submit`]. It validates through the existing pure `deep_link_decision` (the
//! `protocol_url_arg` choke point), drops a URL already accepted within [`DEDUPE_WINDOW`], and hands the rest to the one
//! worker, so adding a delivery source can never start a link twice.
//!
//! The memory is a ring of at most [`RING_CAPACITY`] `(url, Instant)` entries, in process only, never logged and never
//! written. The window is checked against a clock at submit time and nothing sweeps it, so this module starts no thread, timer
//! or spawn of its own beyond the single FIFO worker that [`Intake::with_worker`] moved here from `main.rs`. The logic takes a
//! sink and a clock, so it is tested with a fake of each and no sleeping.
//!
//! A submit runs inside AppKit's Apple event handler on the macOS main thread (`.planning/debug/deep-link-open-url-abort.md`):
//! it validates, takes one short lock and sends on a channel. It never blocks and never panics (a poisoned lock is recovered).

use std::collections::VecDeque;
use std::sync::mpsc::channel as mpsc_channel;
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use crate::links_native;
use crate::single_instance::{deep_link_decision, DeepLinkDecision};

/// A URL accepted within this long ago is a repeat of the same delivery, not a new link.
pub(crate) const DEDUPE_WINDOW: Duration = Duration::from_secs(10);

/// The most URLs the memory holds; past it the oldest is forgotten.
pub(crate) const RING_CAPACITY: usize = 16;

/// The fixed line for a validated URL that could not be queued because the worker is gone.
pub(crate) const WORKER_GONE_LINE: &str =
    "deep-link dispatch worker is gone; dropping a validated URL";

/// The fixed line for a repeat inside the window.
pub(crate) const DUPLICATE_LINE: &str = "deep-link: dropped a repeated URL";

/// What one `submit` did. No variant holds the URL: a rejected or repeated payload is authored by whatever sent it.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum SubmitOutcome {
    /// Validated, new, and queued for the worker.
    Accepted,
    /// Validated but already accepted within the window; not queued.
    Duplicate,
    /// Failed validation; the byte count is all that is kept.
    Rejected { bytes: usize },
    /// Validated and new, but the worker's channel is closed.
    WorkerGone,
}

impl SubmitOutcome {
    /// The line the caller logs for this outcome, or `None` for an accepted URL (the link's own lines follow). Fixed strings and
    /// a count only.
    pub(crate) fn log_line(&self) -> Option<String> {
        match self {
            SubmitOutcome::Accepted => None,
            SubmitOutcome::Duplicate => Some(DUPLICATE_LINE.to_string()),
            SubmitOutcome::Rejected { bytes } => Some(format!(
                "rejected OS deep-link payload (failed protocol_url_arg validation), bytes={bytes}"
            )),
            SubmitOutcome::WorkerGone => Some(WORKER_GONE_LINE.to_string()),
        }
    }
}

type Sink = Box<dyn Fn(String) -> bool + Send + Sync>;
type Clock = Box<dyn Fn() -> Instant + Send + Sync>;

pub(crate) struct Intake {
    /// Queues a validated URL; `false` when the worker is gone.
    sink: Sink,
    clock: Clock,
    recent: Mutex<VecDeque<(String, Instant)>>,
}

impl Intake {
    /// An intake over a sink and a clock (the tests' seam).
    pub(crate) fn new(sink: Sink, clock: Clock) -> Self {
        Self {
            sink,
            clock,
            recent: Mutex::new(VecDeque::with_capacity(RING_CAPACITY)),
        }
    }

    /// The real intake: starts the single FIFO worker (the same thread and the same `dispatch_from_app` call the inline worker
    /// in `main.rs` made) and queues onto it. URLs stay FIFO; the thread ends when the sender drops, i.e. at process exit.
    pub(crate) fn with_worker(app: tauri::AppHandle) -> Self {
        let (tx, rx) = mpsc_channel::<String>();
        thread::spawn(move || {
            for url in rx {
                links_native::dispatch_from_app(&app, url, "OS deep link");
            }
        });
        // `SendError`'s Display is a fixed string and does not carry the payload, but it is not formatted at all, so no future
        // edit can turn this into a URL leak (T-34.5-G6-25 / T-35-26).
        Self::new(
            Box::new(move |url| tx.send(url).is_ok()),
            Box::new(Instant::now),
        )
    }

    /// Validate, drop a repeat, queue the rest. Never blocks beyond one short lock; never panics.
    pub(crate) fn submit(&self, candidate: &str) -> SubmitOutcome {
        let url = match deep_link_decision(candidate) {
            DeepLinkDecision::Dispatch(url) => url,
            DeepLinkDecision::Reject { bytes } => return SubmitOutcome::Rejected { bytes },
        };
        let now = (self.clock)();
        {
            let mut recent = self
                .recent
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            // Entries older than the window are dead weight: drop them from the front (the ring is in insertion order).
            while let Some((_, at)) = recent.front() {
                if now.saturating_duration_since(*at) >= DEDUPE_WINDOW {
                    recent.pop_front();
                } else {
                    break;
                }
            }
            if recent.iter().any(|(seen, _)| *seen == url) {
                return SubmitOutcome::Duplicate;
            }
            if recent.len() >= RING_CAPACITY {
                recent.pop_front();
            }
            recent.push_back((url.clone(), now));
        }
        if (self.sink)(url) {
            SubmitOutcome::Accepted
        } else {
            SubmitOutcome::WorkerGone
        }
    }
}

static INTAKE: OnceLock<Intake> = OnceLock::new();

/// Build the real intake once and keep it for the process. A second call keeps the first intake (and its worker) and returns it.
/// A later source that runs outside the setup closure (the run closure's `RunEvent::Opened` arm) would read `INTAKE` through a
/// getter added with that source; the evidence class for 98.5-24 (A) names none, so none is added.
pub(crate) fn install(app: tauri::AppHandle) -> &'static Intake {
    INTAKE.get_or_init(|| Intake::with_worker(app))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    const URL_A: &str = "gamelib://ping?probe=a";
    const URL_B: &str = "gamelib://ping?probe=b";

    struct Rig {
        intake: Intake,
        sent: Arc<Mutex<Vec<String>>>,
        offset_ms: Arc<Mutex<u64>>,
        worker_up: Arc<AtomicBool>,
    }

    fn rig() -> Rig {
        let sent = Arc::new(Mutex::new(Vec::new()));
        let offset_ms = Arc::new(Mutex::new(0u64));
        let worker_up = Arc::new(AtomicBool::new(true));
        let base = Instant::now();
        let intake = Intake::new(
            {
                let sent = sent.clone();
                let worker_up = worker_up.clone();
                Box::new(move |url| {
                    if !worker_up.load(Ordering::SeqCst) {
                        return false;
                    }
                    sent.lock().unwrap().push(url);
                    true
                })
            },
            {
                let offset_ms = offset_ms.clone();
                Box::new(move || base + Duration::from_millis(*offset_ms.lock().unwrap()))
            },
        );
        Rig {
            intake,
            sent,
            offset_ms,
            worker_up,
        }
    }

    impl Rig {
        fn advance(&self, ms: u64) {
            *self.offset_ms.lock().unwrap() += ms;
        }
        fn sent(&self) -> Vec<String> {
            self.sent.lock().unwrap().clone()
        }
    }

    #[test]
    fn deep_link_intake_drops_a_repeat_inside_the_window_and_accepts_it_after() {
        let rig = rig();
        assert_eq!(rig.intake.submit(URL_A), SubmitOutcome::Accepted);
        assert_eq!(rig.intake.submit(URL_A), SubmitOutcome::Duplicate);
        rig.advance(9_999);
        assert_eq!(rig.intake.submit(URL_A), SubmitOutcome::Duplicate);
        rig.advance(10_001);
        assert_eq!(rig.intake.submit(URL_A), SubmitOutcome::Accepted);
        assert_eq!(rig.sent().len(), 2);
    }

    #[test]
    fn deep_link_intake_accepts_two_different_urls_in_order() {
        let rig = rig();
        assert_eq!(rig.intake.submit(URL_A), SubmitOutcome::Accepted);
        assert_eq!(rig.intake.submit(URL_B), SubmitOutcome::Accepted);
        let sent = rig.sent();
        assert_eq!(sent.len(), 2);
        assert!(sent[0].contains("probe=a") && sent[1].contains("probe=b"));
    }

    #[test]
    fn deep_link_intake_rejects_an_invalid_url_with_its_byte_count_and_does_not_remember_it() {
        let rig = rig();
        let bad = "https://example.com/not-gamelib";
        assert_eq!(
            rig.intake.submit(bad),
            SubmitOutcome::Rejected { bytes: bad.len() }
        );
        // Not remembered: the same bad URL is rejected again, never reported as a duplicate.
        assert_eq!(
            rig.intake.submit(bad),
            SubmitOutcome::Rejected { bytes: bad.len() }
        );
        assert!(rig.sent().is_empty());
        assert!(rig.intake.recent.lock().unwrap().is_empty());
    }

    #[test]
    fn deep_link_intake_memory_is_bounded_and_no_log_line_holds_a_url() {
        let rig = rig();
        for k in 0..(RING_CAPACITY + 4) {
            let url = format!("gamelib://ping?probe=n{k}");
            let outcome = rig.intake.submit(&url);
            assert_eq!(outcome, SubmitOutcome::Accepted);
            if let Some(line) = outcome.log_line() {
                assert!(!line.contains("probe"));
            }
        }
        assert_eq!(rig.intake.recent.lock().unwrap().len(), RING_CAPACITY);
        // The oldest was forgotten, so it is accepted again; the newest is still remembered.
        assert_eq!(
            rig.intake.submit("gamelib://ping?probe=n0"),
            SubmitOutcome::Accepted
        );
        let newest = format!("gamelib://ping?probe=n{}", RING_CAPACITY + 3);
        assert_eq!(rig.intake.submit(&newest), SubmitOutcome::Duplicate);
        for outcome in [
            SubmitOutcome::Duplicate,
            SubmitOutcome::WorkerGone,
            SubmitOutcome::Rejected { bytes: 31 },
        ] {
            let line = outcome.log_line().expect("a line");
            assert!(!line.contains("gamelib://") && !line.contains("probe"));
        }
    }

    #[test]
    fn deep_link_intake_clock_is_injected_so_the_window_needs_no_sleep() {
        let rig = rig();
        let before = Instant::now();
        assert_eq!(rig.intake.submit(URL_A), SubmitOutcome::Accepted);
        rig.advance(DEDUPE_WINDOW.as_millis() as u64);
        assert_eq!(rig.intake.submit(URL_A), SubmitOutcome::Accepted);
        assert!(before.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn deep_link_intake_reports_a_gone_worker_with_the_fixed_line() {
        let rig = rig();
        rig.worker_up.store(false, Ordering::SeqCst);
        let outcome = rig.intake.submit(URL_A);
        assert_eq!(outcome, SubmitOutcome::WorkerGone);
        assert_eq!(
            outcome.log_line().as_deref(),
            Some("deep-link dispatch worker is gone; dropping a validated URL")
        );
    }

    #[test]
    fn deep_link_intake_duplicate_line_is_the_fixed_string() {
        assert_eq!(
            SubmitOutcome::Duplicate.log_line().as_deref(),
            Some("deep-link: dropped a repeated URL")
        );
        assert_eq!(SubmitOutcome::Accepted.log_line(), None);
    }
}
