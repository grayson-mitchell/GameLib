//! A quit during an overlay attach watch ends it inside the exit budget, reads and logs nothing after the cancel, leaves no
//! registrant held, and refuses the next watch (97.2-03: the exit half of the attach watch, D-09, T-97.2-08, the Rust
//! shutdown convention).
//!
//! The watch is dark until 97.3, so what is proven is the mechanism `watch_overlay_attach` carries: it holds a
//! `steambridge-overlay-watch` registrant on the shutdown it is handed for as long as it is in flight, races every wait (the
//! one-second sleep and the tail read) against the shutdown's token, reads the tail on a blocking thread, and takes no watch
//! once the token is cancelled. The proof is driven the way the shell drives a quit: a watch whose scripted tail never
//! matches, with the longest timeout (60 s), is held after its first read; `global().drain(Duration::ZERO)` is the cancel (it
//! names what is held at that instant, as `shutdown_head.rs` does), and the watch is then expected to end by itself inside
//! `ExitBudget::DEFAULT`'s drain budget as `Aborted`.
//!
//! After the cancel the watch must not talk (a read or a log line after the quit began is a watch that ignored it), so the
//! scripted reader's count and the captured log are held where the cancel left them. A registrant left behind would stall
//! every quit until the deadline and be named as an overrun, so the final drain must hold nothing. A watch asked after the
//! quit began reads nothing and answers `Aborted`.
//!
//! The watch spawns no process itself (the tail is one bounded file read), so there is no stand-in process here. A cancelled
//! `global()` token cannot be reset, so this is the only test of the binary (the `shutdown_head.rs` shape).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gamelib_core::shutdown::{global, ExitBudget};
use gamelib_steambridge::bottled::waiting::LocalZone;
use gamelib_steambridge::overlay::attach_watch::{
    watch_overlay_attach, AttachOutcome, AttachWatchPorts, AttachWatchRequest, TAIL_BYTES,
    WATCH_REGISTRANT,
};

const WAIT: Duration = Duration::from_secs(15);

struct Utc;

impl LocalZone for Utc {
    fn offset_secs(&self, _unix_secs: i64) -> i64 {
        0
    }
}

/// A tail that never matches, and a count of the reads made.
struct NeverMatches {
    reads: AtomicUsize,
}

impl AttachWatchPorts for NeverMatches {
    fn read_tail(&self, _path: &Path, max: u64) -> String {
        assert_eq!(max, TAIL_BYTES, "a read asks for the bounded tail");
        self.reads.fetch_add(1, Ordering::SeqCst);
        String::new()
    }

    fn zone(&self) -> &dyn LocalZone {
        &Utc
    }
}

/// Every line this binary logs.
struct Capture;

static LINES: Mutex<Vec<String>> = Mutex::new(Vec::new());

impl log::Log for Capture {
    fn enabled(&self, _: &log::Metadata) -> bool {
        true
    }
    fn log(&self, record: &log::Record) {
        if let Ok(mut lines) = LINES.lock() {
            lines.push(record.args().to_string());
        }
    }
    fn flush(&self) {}
}

fn logged() -> Vec<String> {
    LINES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .filter(|l| l.contains("overlay attach"))
        .cloned()
        .collect()
}

fn request() -> AttachWatchRequest {
    AttachWatchRequest {
        app_id: "620".to_string(),
        console_log: PathBuf::from("/h/Library/Application Support/Steam/logs/console_log.txt"),
        launch_started_ms: 0,
        game_pid: None,
        timeout_ms: Some(60_000),
    }
}

#[test]
fn a_quit_during_a_watch_ends_it_inside_the_budget_silent_and_the_next_watch_is_refused() {
    log::set_logger(&Capture).expect("install the capturing logger");
    log::set_max_level(log::LevelFilter::Info);

    let ports = Arc::new(NeverMatches {
        reads: AtomicUsize::new(0),
    });
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("build the test runtime");

    runtime.block_on(async {
        let first = tokio::spawn(watch_overlay_attach(
            request(),
            ports.clone(),
            global().clone(),
        ));

        // Drive the watch past its first read: it is then in its one-second wait, in flight with its registrant held.
        let started = Instant::now();
        while ports.reads.load(Ordering::SeqCst) == 0 {
            tokio::time::sleep(Duration::from_millis(5)).await;
            assert!(started.elapsed() < WAIT, "the watch never made a read");
        }
        assert!(!first.is_finished(), "the watch ended before the quit");
        let reads_at_cancel = ports.reads.load(Ordering::SeqCst);
        assert_eq!(reads_at_cancel, 1, "one read so far");
        assert!(logged().is_empty(), "nothing is logged before the answer");

        // The quit begins: the token is cancelled, and the watch still holds its registrant.
        let held = global().drain(Duration::ZERO);
        assert!(
            held.contains(&WATCH_REGISTRANT),
            "the watch in flight is named at the quit: {held:?}"
        );

        // The watch ends by itself inside the drain budget, as aborted.
        let bound = ExitBudget::DEFAULT.drain_budget();
        let began = Instant::now();
        let outcome = tokio::time::timeout(bound, first)
            .await
            .expect("the watch did not end inside the exit budget")
            .expect("the watch task did not panic");
        let elapsed = began.elapsed();
        assert_eq!(outcome, AttachOutcome::Aborted);
        assert!(elapsed < bound, "{elapsed:?}");

        // Nothing is held at the deadline: the watch's registrant went with it.
        let left = global().drain(bound);
        assert!(
            left.is_empty(),
            "still registered at the deadline: {left:?}"
        );
        let still = global().drain(Duration::ZERO);
        assert!(still.is_empty(), "{still:?}");

        // The watch did nothing after the cancel: no read, and no log line (an aborted watch logs none).
        assert_eq!(
            ports.reads.load(Ordering::SeqCst),
            reads_at_cancel,
            "a read was made after the quit began"
        );
        assert_eq!(logged(), Vec::<String>::new());

        // A watch asked after the quit began reads nothing, logs nothing, and answers aborted.
        let after = watch_overlay_attach(request(), ports.clone(), global().clone()).await;
        assert_eq!(after, AttachOutcome::Aborted);
        assert_eq!(ports.reads.load(Ordering::SeqCst), reads_at_cancel);
        assert_eq!(logged(), Vec::<String>::new());
        let end = global().drain(Duration::ZERO);
        assert!(end.is_empty(), "{end:?}");
    });
}
