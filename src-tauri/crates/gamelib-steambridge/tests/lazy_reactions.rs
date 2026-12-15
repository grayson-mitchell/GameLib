//! 97.3-06 (T-97.3-15, RESEARCH Pitfall 3): `LazyReactionEffects` builds nothing at construction, builds the real effects once
//! on the first effect call, and after the quit builds nothing and does nothing.
//!
//! The injected-runtime cases use a test runtime of their own and never ask the process-wide session runtime; the one case
//! that does (the production source) is the only one that reads `session::runtime::is_built`.

use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gamelib_core::process::BoxFuture;
use gamelib_core::shutdown::Shutdown;
use gamelib_steambridge::bottled::waiting::LocalZone;
use gamelib_steambridge::head::ports::NoticePorts;
use gamelib_steambridge::overlay::attach_watch::AttachWatchPorts;
use gamelib_steambridge::overlay::notice::OverlayStep;
use gamelib_steambridge::overlay::steps::{OverlayStatePort, PushRefused};
use gamelib_steambridge::session::reactions::{LazyReactionEffects, ReactionEffects};
use gamelib_steambridge::session::runtime::is_built;
use serde_json::{Map, Value};

const APP: &str = "206060";

struct Utc;

impl LocalZone for Utc {
    fn offset_secs(&self, _unix_secs: i64) -> i64 {
        0
    }
}

struct Silent;

impl AttachWatchPorts for Silent {
    fn read_tail(&self, _path: &Path, _max: u64) -> String {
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

fn lazy(shutdown: Shutdown, notices: &Arc<NoticeCalls>) -> LazyReactionEffects {
    LazyReactionEffects::new(
        notices.clone(),
        Arc::new(Pushes::default()),
        Arc::new(Silent),
        std::env::temp_dir(),
        shutdown,
    )
}

/// An effect that reaches the notice port and nothing else (no spawn, no wait).
fn poke(effects: &LazyReactionEffects) {
    effects.push_direct_launch_failed(APP);
}

#[test]
fn the_first_effect_builds_the_real_effects_once_and_the_second_reuses_them() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("build the test runtime");
    let asked = Arc::new(AtomicUsize::new(0));
    let notices = Arc::new(NoticeCalls::default());
    let effects = lazy(Shutdown::new(), &notices).with_handle_source({
        let (asked, handle) = (asked.clone(), runtime.handle().clone());
        move || {
            asked.fetch_add(1, Ordering::SeqCst);
            Ok(handle.clone())
        }
    });
    assert_eq!(
        asked.load(Ordering::SeqCst),
        0,
        "construction asks for no runtime"
    );
    poke(&effects);
    assert_eq!(asked.load(Ordering::SeqCst), 1, "the first call builds");
    assert!(!notices.all().is_empty(), "and delegates");
    let first = notices.all().len();
    poke(&effects);
    assert_eq!(asked.load(Ordering::SeqCst), 1, "the second call reuses");
    assert!(notices.all().len() > first, "and delegates again");
}

#[test]
fn after_the_quit_the_first_call_builds_nothing_and_does_nothing() {
    let asked = Arc::new(AtomicUsize::new(0));
    let notices = Arc::new(NoticeCalls::default());
    let shutdown = Shutdown::new();
    let effects = lazy(shutdown.clone(), &notices).with_handle_source({
        let asked = asked.clone();
        move || {
            asked.fetch_add(1, Ordering::SeqCst);
            Err("never".to_string())
        }
    });
    shutdown.drain(Duration::ZERO);
    poke(&effects);
    effects.report_direct_launch_early_exit(APP, 10);
    assert_eq!(asked.load(Ordering::SeqCst), 0);
    assert!(notices.all().is_empty());
}

#[test]
fn a_runtime_that_does_not_build_makes_the_call_a_no_op() {
    let notices = Arc::new(NoticeCalls::default());
    let effects = lazy(Shutdown::new(), &notices)
        .with_handle_source(|| Err("/secret/path failed".to_string()));
    poke(&effects);
    assert!(notices.all().is_empty());
}

/// The production source: constructing builds no runtime; the first effect call builds the session runtime.
#[test]
fn constructing_with_the_production_source_leaves_the_session_runtime_unbuilt() {
    let notices = Arc::new(NoticeCalls::default());
    let effects = lazy(Shutdown::new(), &notices);
    assert!(!is_built(), "building the effects built the runtime");
    poke(&effects);
    assert!(is_built(), "the first call builds it");
}
