//! A quit with an in-process overlay session's grace timer and attach watch in flight ends both inside the exit budget, sends
//! and logs nothing after the cancel, leaves no registrant held, and arms no timer for a reaction that comes after it (97.2-09:
//! the exit half of the session reactions, D-09, T-97.2-32, the Rust shutdown convention).
//!
//! The reactions are dark until 97.3, so what is proven is the mechanism they carry. A `Reactions` over the production effects
//! (`ProdReactionEffects`) is driven the way a bridged session drives it: the game is seen (`first-match`, which starts the attach
//! watch on a scripted console log that never holds the attach line), then it is gone with no settle from the wrapper (`stopped`,
//! which arms the three-second grace timer). The watch holds a `steambridge-overlay-watch` registrant and the timer a
//! `steambridge-overlay-grace` one, both on `global()`; each races `global().token()`. `global().drain(Duration::ZERO)` is the
//! cancel (it names what is held at that instant, as `shutdown_overlay.rs` does), and both tasks are then expected to end by
//! themselves inside `ExitBudget::DEFAULT`'s drain budget.
//!
//! After the cancel the reactions must not talk: the notice port, the engine's push port and the log are held where the cancel
//! left them, and the scripted reader's count too. A registrant left behind would stall every quit until the deadline and be named
//! as an overrun, so the final drain must hold nothing. And a reaction that comes after the cancel (a new launch's `stopped`)
//! arms no timer: it takes no registrant, and the grace period passes with nothing decided, though the decision it would have
//! made is an abnormal exit that would be logged, pushed and notified.
//!
//! A cancelled `global()` token cannot be reset, so this is the only test of the binary that uses it (the 97.2 review follow-ups below use a local `Shutdown` and make no log line) (the `shutdown_overlay.rs` shape). The
//! quit during the overlay clone step is `shutdown_overlay_prepare.rs`, for the same reason.

use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gamelib_core::process::BoxFuture;
use gamelib_core::shutdown::{global, ExitBudget, Shutdown};
use gamelib_steambridge::bottle::BottleFacts;
use gamelib_steambridge::bottled::waiting::LocalZone;
use gamelib_steambridge::head::ports::NoticePorts;
use gamelib_steambridge::overlay::attach_watch::{AttachWatchPorts, TAIL_BYTES, WATCH_REGISTRANT};
use gamelib_steambridge::overlay::notice::OverlayStep;
use gamelib_steambridge::overlay::steps::{OverlayStatePort, PushRefused};
use gamelib_steambridge::session::reactions::{
    NoReactionEffects, ProdReactionEffects, ReactionEffects, ReactionPlan, Reactions,
    ReactionsTable, GRACE_REGISTRANT, OVERLAY_EXIT_GRACE_MS,
};
use gamelib_steambridge::session::registry::{Registry, RunEvidence};
use serde_json::{Map, Value};

const WAIT: Duration = Duration::from_secs(15);
const APP: &str = "206060";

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

/// The notice port: every call it gets is noted by name.
#[derive(Default)]
struct NoticeCalls(Mutex<Vec<String>>);

impl NoticeCalls {
    fn note(&self, what: &str) {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(what.to_string());
    }

    fn all(&self) -> Vec<String> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

impl NoticePorts for NoticeCalls {
    fn copy(&self, _key: &str, default: &str, _params: &Map<String, Value>) -> String {
        default.to_string()
    }
    fn info(&self, _line: &str) {
        self.note("info");
    }
    fn warn(&self, _line: &str) {
        self.note("warn");
    }
    fn notify(&self, _title: &str, _body: &str) {
        self.note("notify");
    }
    fn raise_main_window(&self) {
        self.note("raise_main_window");
    }
    fn new_ack_id(&self) -> String {
        "ack".to_string()
    }
    fn track_ack(&self, _ack_id: &str, _line_prefix: &str) {}
    fn show_dialog(&self, _title: &str, _message: &str, _ack_id: &str) -> bool {
        self.note("show_dialog");
        true
    }
    fn claim_drm_notice(&self, _key: &str) -> bool {
        true
    }
    fn send_frame(&self, _channel: &str, _payload: Value) {
        self.note("send_frame");
    }
    fn send_status(&self, _payload: Value) {
        self.note("send_status");
    }
    fn library_title(&self, _app_id: &str) -> String {
        String::new()
    }
    fn next_notice_seq(&self) -> Result<Value, String> {
        Err("none".to_string())
    }
    fn notice_seq_last(&self) -> f64 {
        0.0
    }
    fn set_notice_seq_last(&self, _last: f64) {}
}

/// The engine's push port: a count of the pushes made.
#[derive(Default)]
struct Pushes(AtomicUsize);

impl OverlayStatePort for Pushes {
    fn publish_overlay_notice(
        &self,
        _app_id: String,
        _step: OverlayStep,
    ) -> BoxFuture<Result<bool, PushRefused>> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Box::pin(async { Ok(true) })
    }

    fn publish_overlay_exit_notice(&self, _app_id: String) -> BoxFuture<Result<bool, PushRefused>> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Box::pin(async { Ok(true) })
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
    LINES.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

fn wait_for(what: &str, mut done: impl FnMut() -> bool) {
    let began = Instant::now();
    while !done() {
        assert!(began.elapsed() < WAIT, "{what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn overlay_plan() -> ReactionPlan {
    ReactionPlan {
        drm_trace: None,
        overlay: true,
        without_steam: false,
        launch_started_ms: 0,
    }
}

#[test]
fn a_quit_with_the_grace_timer_and_the_watch_in_flight_ends_both_inside_the_budget_silently() {
    log::set_logger(&Capture).expect("install the capturing logger");
    log::set_max_level(log::LevelFilter::Trace);

    let ports = Arc::new(NeverMatches {
        reads: AtomicUsize::new(0),
    });
    let notices = Arc::new(NoticeCalls::default());
    let pushes = Arc::new(Pushes::default());
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("build the test runtime");
    let effects = Arc::new(ProdReactionEffects {
        notices: notices.clone(),
        state: pushes.clone(),
        watch: ports.clone(),
        user_home: std::env::temp_dir(),
        shutdown: global().clone(),
        handle: runtime.handle().clone(),
    });
    let reactions_of = || {
        Reactions::new(
            APP,
            overlay_plan(),
            effects.clone(),
            global().clone(),
            runtime.handle().clone(),
        )
    };

    // A bridged overlay session: the game is seen (the watch starts), then it is gone with no word from the wrapper (the grace
    // timer arms).
    let reactions = reactions_of();
    runtime.block_on(async {
        reactions.on_spawned(0, true);
        reactions.on_first_match(1_000);
        reactions
            .on_stopped(5_000, true, None, RunEvidence::default())
            .await;
    });
    // The watch is past its first read: in flight, in its one-second wait, with its registrant held.
    wait_for("the watch never made a read", || {
        ports.reads.load(Ordering::SeqCst) >= 1
    });
    assert_eq!(ports.reads.load(Ordering::SeqCst), 1, "one read so far");
    assert!(
        notices.all().is_empty() && pushes.0.load(Ordering::SeqCst) == 0,
        "nothing is said before the answer"
    );
    assert!(logged().is_empty(), "nothing is logged before the answer");
    let reads_at_cancel = ports.reads.load(Ordering::SeqCst);

    // The quit begins: the token is cancelled, and both tasks still hold their registrants.
    let held = global().drain(Duration::ZERO);
    assert!(
        held.contains(&WATCH_REGISTRANT) && held.contains(&GRACE_REGISTRANT),
        "the watch and the grace timer in flight are named at the quit: {held:?}"
    );

    // Both end by themselves inside the drain budget.
    let bound = ExitBudget::DEFAULT.drain_budget();
    let began = Instant::now();
    let left = global().drain(bound);
    let elapsed = began.elapsed();
    assert!(
        left.is_empty(),
        "still registered at the deadline: {left:?}"
    );
    assert!(elapsed < bound, "{elapsed:?}");
    let still = global().drain(Duration::ZERO);
    assert!(still.is_empty(), "{still:?}");

    // Nothing was done after the cancel: no read, no notice, no push, no frame, no log line.
    assert_eq!(
        ports.reads.load(Ordering::SeqCst),
        reads_at_cancel,
        "a read was made after the quit began"
    );
    assert!(
        notices.all().is_empty(),
        "a notice was made after the quit began: {:?}",
        notices.all()
    );
    assert_eq!(pushes.0.load(Ordering::SeqCst), 0, "a push was made");
    assert!(
        logged().is_empty(),
        "a line was logged after the quit began: {:?}",
        logged()
    );

    // A reaction after the cancel arms no timer: a later launch's stop takes no registrant, and the grace period passes with
    // nothing decided, though the exit it would have decided on is abnormal (seen at 1 s, gone at 5 s, no wrapper code), which
    // would log, push and notify.
    let later = reactions_of();
    runtime.block_on(async {
        later.on_first_match(1_000);
        later
            .on_stopped(5_000, true, None, RunEvidence::default())
            .await;
    });
    // (The watch its first match starts is asked after the quit, takes its name for an instant and answers aborted; the timer
    // is the one that must not be there.)
    let after_stop = global().drain(Duration::ZERO);
    assert!(
        !after_stop.contains(&GRACE_REGISTRANT),
        "a reaction after the quit armed a grace timer: {after_stop:?}"
    );
    std::thread::sleep(Duration::from_millis(OVERLAY_EXIT_GRACE_MS + 700));
    assert_eq!(
        ports.reads.load(Ordering::SeqCst),
        reads_at_cancel,
        "a watch asked after the quit began read the log"
    );
    assert!(
        notices.all().is_empty() && pushes.0.load(Ordering::SeqCst) == 0,
        "a timer armed after the quit decided: {:?}",
        notices.all()
    );
    assert!(logged().is_empty(), "a line was logged: {:?}", logged());
    let end = global().drain(Duration::ZERO);
    assert!(end.is_empty(), "{end:?}");
}

/// 97.2 WR-01: a newer generation of an app drops the older entries that have settled, keeps one that has not, and leaves other
/// apps alone. A local shutdown and no log line: this binary's one global-quit test owns the capturing logger.
#[test]
fn a_newer_generation_prunes_settled_older_entries() {
    let shutdown = Shutdown::new();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("build the test runtime");
    let registry = Registry::new();
    let generations: Vec<_> = (0..4)
        .map(|_| {
            registry
                .begin(&shutdown, APP, "bottle", BottleFacts::default())
                .generation
        })
        .collect();
    let plan = |overlay: bool| ReactionPlan {
        drm_trace: None,
        overlay,
        without_steam: false,
        launch_started_ms: 0,
    };
    let reactions = |app: &str, overlay: bool| {
        Reactions::new(
            app,
            plan(overlay),
            Arc::new(NoReactionEffects),
            shutdown.clone(),
            runtime.handle().clone(),
        )
    };
    let table = ReactionsTable::new();
    table.insert(APP, generations[0], reactions(APP, false)); // settles at once: no arm
    table.insert("730", generations[0], reactions("730", false));
    assert_eq!(table.len(), 2, "nothing is older than the first of its app");
    table.insert(APP, generations[1], reactions(APP, true)); // never decides: unsettled
    assert!(
        table.get(APP, generations[0]).is_none(),
        "settled, older: pruned"
    );
    assert_eq!(table.len(), 2);
    table.insert(APP, generations[2], reactions(APP, true));
    assert!(
        table.get(APP, generations[1]).is_some(),
        "an older entry that has not settled is kept for its late settle"
    );
    assert!(
        table.get("730", generations[0]).is_some(),
        "other apps untouched"
    );
    assert!(table.get(APP, generations[2]).is_some());
    // A late insert of an older generation prunes nothing newer.
    table.insert(APP, generations[0], reactions(APP, false));
    assert!(table.get(APP, generations[2]).is_some());
    assert!(table.remove_when_settled(APP, generations[0]));
    // An ended session's entry goes at once unless its grace timer is pending.
    assert!(table.remove_when_settled(APP, generations[2]));
    assert!(!table.remove_when_settled(APP, generations[3]), "absent");
    assert_eq!(table.len(), 2, "{:?}", table.len());
}

/// 97.2 IN-03: the attach watch's registrant is taken when the watch is asked for, before its task is first polled, so a drain
/// that starts in between names it. The runtime is never driven here: the spawned task is never polled.
#[test]
fn the_attach_watch_is_registered_before_it_is_spawned() {
    let shutdown = Shutdown::new();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("build the test runtime");
    let effects = ProdReactionEffects {
        notices: Arc::new(NoticeCalls::default()),
        state: Arc::new(Pushes::default()),
        watch: Arc::new(NeverMatches {
            reads: AtomicUsize::new(0),
        }),
        user_home: std::env::temp_dir(),
        shutdown: shutdown.clone(),
        handle: runtime.handle().clone(),
    };
    effects.start_attach_watch(APP, 0, 10_000);
    let held = shutdown.drain(Duration::ZERO);
    assert_eq!(held, vec![WATCH_REGISTRANT], "{held:?}");
}
