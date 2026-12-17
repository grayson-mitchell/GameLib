//! The arms of `select_launch_engine` no recording holds (97-09).
//!
//! The recorder scripted the engine's answers for the decision, the prepare and the record, and nothing for the
//! first-need download, the CrossOver restore's second call, a transport failure or the copy a player reads. These
//! scenarios hold those arms over canned answers and the shipped English catalogue.

use std::collections::VecDeque;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use gamelib_core::process::BoxFuture;
use gamelib_engine::bottles::registry::EngineSelection;
use gamelib_engine::engines::NonCrossoverEngine;
use gamelib_engine::offline::MarkerKind;
use gamelib_i18n::Catalog;
use gamelib_steambridge::head::engine::{
    select_launch_engine, EngineChoice, EngineRequest, REPLY_NOT_UNDERSTOOD,
};
use gamelib_steambridge::head::ports::{
    EnginePorts, EnsureOutcome, NoticePorts, PinFacts, SettingsSource,
};
use gamelib_steambridge::head::settings::{RunnerEntry, RunnerKind, RunnerRegistry};
use serde_json::{json, Map, Value};

use super::block_on;

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

const APP: &str = "206060";
const BOTTLE: &str = "GameLibSteamBridge-206060";
const TITLE: &str = "Fixture Game";

/// Canned engine answers, and every call it receives, in order.
struct Fake {
    calls: Mutex<Vec<String>>,
    override_value: Value,
    crossover_missing: Result<bool, String>,
    pins: PinFacts,
    decide: Result<Value, String>,
    ensure: EnsureOutcome,
    prepares: Mutex<VecDeque<Result<Value, String>>>,
    prepare_requests: Mutex<Vec<Value>>,
    record: Result<Value, String>,
    clear: Result<(), String>,
    paths_exist: bool,
    registered: Mutex<Option<NonCrossoverEngine>>,
    ensured: Mutex<Vec<String>>,
}

impl Fake {
    fn new(decide: Value) -> Fake {
        Fake {
            calls: Mutex::new(Vec::new()),
            override_value: Value::Null,
            crossover_missing: Ok(false),
            pins: PinFacts {
                marker_kind: None,
                current_pin_id: "wine-staging-11.20".into(),
                current_pin_installed: false,
                restore_needs_absent_pin: false,
            },
            decide: Ok(decide),
            ensure: EnsureOutcome::Ready,
            prepares: Mutex::new(VecDeque::from([Ok(
                json!({ "ok": true, "changed": false }),
            )])),
            prepare_requests: Mutex::new(Vec::new()),
            record: Ok(json!(true)),
            clear: Ok(()),
            paths_exist: true,
            registered: Mutex::new(None),
            ensured: Mutex::new(Vec::new()),
        }
    }

    fn with_prepares(self, prepares: Vec<Result<Value, String>>) -> Fake {
        *locked(&self.prepares) = prepares.into();
        self
    }

    fn calls(&self) -> Vec<String> {
        locked(&self.calls).clone()
    }

    fn call(&self, what: &str) {
        locked(&self.calls).push(what.to_string());
    }
}

impl EnginePorts for Fake {
    fn stored_override(&self, _app_id: &str) -> Value {
        self.override_value.clone()
    }

    fn wine_bin_hints(&self) -> Vec<String> {
        Vec::new()
    }

    fn monitor_phase(&self, _app_id: &str) -> BoxFuture<Option<String>> {
        Box::pin(async { None })
    }

    fn is_crossover_missing(&self, _hints: Vec<String>) -> BoxFuture<Result<bool, String>> {
        self.call("is_crossover_missing");
        let reply = self.crossover_missing.clone();
        Box::pin(async move { reply })
    }

    fn pin_facts(&self, _bottle: &str) -> PinFacts {
        self.pins.clone()
    }

    fn decide_launch(&self, _request: Value) -> BoxFuture<Result<Value, String>> {
        self.call("decide");
        let reply = self.decide.clone();
        Box::pin(async move { reply })
    }

    fn ensure_pinned_engine(&self, pin_id: &str, _app_id: &str) -> BoxFuture<EnsureOutcome> {
        self.call("ensure");
        locked(&self.ensured).push(pin_id.to_string());
        let reply = self.ensure.clone();
        Box::pin(async move { reply })
    }

    fn path_exists(&self, _path: &str) -> bool {
        self.paths_exist
    }

    fn register_selection(&self, _app_id: &str, selection: &EngineSelection) {
        self.call("register");
        *locked(&self.registered) = selection.engine().cloned();
    }

    fn prepare_bottle(&self, request: Value) -> BoxFuture<Result<Value, String>> {
        self.call("prepare");
        locked(&self.prepare_requests).push(request);
        let reply = locked(&self.prepares)
            .pop_front()
            .unwrap_or_else(|| Err("no more canned prepares".into()));
        Box::pin(async move { reply })
    }

    fn restore_pin_id(&self, _bottle: &str) -> String {
        "marker-pin".to_string()
    }

    fn record_decision(&self, _request: Value) -> BoxFuture<Result<Value, String>> {
        self.call("record");
        let reply = self.record.clone();
        Box::pin(async move { reply })
    }

    fn state_facts(&self, _app_id: &str) -> Value {
        json!({})
    }

    fn clear_selection(&self, _app_id: &str) -> BoxFuture<Result<(), String>> {
        self.call("clear");
        *locked(&self.registered) = None;
        let reply = self.clear.clone();
        Box::pin(async move { reply })
    }

    fn reconcile_marker(&self, _bottle: &str) -> BoxFuture<Result<Value, String>> {
        self.call("reconcile");
        Box::pin(async { Ok(Value::Null) })
    }

    fn hold_page_probes(&self, _bottle: &str) -> BoxFuture<Box<dyn std::any::Any + Send>> {
        Box::pin(async { Box::new(()) as Box<dyn std::any::Any + Send> })
    }

    fn preflight_crossover(&self, _request: Value) -> BoxFuture<Result<Value, String>> {
        self.call("preflight");
        Box::pin(async { Ok(json!({ "kind": "healthy" })) })
    }
}

impl SettingsSource for Fake {
    fn global_settings(&self) -> Value {
        json!({
            "wineVersion": { "bin": "/g/wine", "name": "Global", "type": "wine", "wineserver": "/g/ws" },
            "enviromentOptions": [],
        })
    }

    fn crossover_wine(&self, label: &str) -> Option<Value> {
        Some(
            json!({ "bin": "/cx/wine", "name": label, "type": "crossover", "wineserver": "/cx/ws" }),
        )
    }

    fn engine_selection(&self, _app_id: &str) -> Option<NonCrossoverEngine> {
        locked(&self.registered).clone()
    }

    fn fallback_settings(&self, bottle: &str, engine: &NonCrossoverEngine, base: &Value) -> Value {
        let mut out = base.as_object().cloned().unwrap_or_default();
        out.insert("wineCrossoverBottle".into(), json!(bottle));
        out.insert(
            "wineVersion".into(),
            json!({ "type": "wine", "bin": engine.wine_bin, "name": engine.label,
                    "wineserver": engine.wineserver_bin }),
        );
        Value::Object(out)
    }
}

/// The notices, in English, kept: log lines, toasts, dialogs and status frames.
struct Notes {
    catalog: Catalog,
    logs: Mutex<Vec<(String, String)>>,
    toasts: Mutex<Vec<(String, String)>>,
    dialogs: Mutex<Vec<(String, String)>>,
    statuses: Mutex<Vec<Value>>,
}

impl Notes {
    fn new() -> Notes {
        let locales = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../public/locales");
        Notes {
            catalog: Catalog::load(&locales, "en"),
            logs: Mutex::new(Vec::new()),
            toasts: Mutex::new(Vec::new()),
            dialogs: Mutex::new(Vec::new()),
            statuses: Mutex::new(Vec::new()),
        }
    }

    fn has_log(&self, level: &str, needle: &str) -> bool {
        locked(&self.logs)
            .iter()
            .any(|(l, line)| l == level && line.contains(needle))
    }

    fn dialog_bodies(&self) -> Vec<String> {
        locked(&self.dialogs)
            .iter()
            .map(|(_, body)| body.clone())
            .collect()
    }
}

impl NoticePorts for Notes {
    fn copy(&self, key: &str, default: &str, params: &Map<String, Value>) -> String {
        self.catalog.t_unescaped(key, default, params)
    }
    fn info(&self, line: &str) {
        locked(&self.logs).push(("info".into(), line.into()));
    }
    fn warn(&self, line: &str) {
        locked(&self.logs).push(("warn".into(), line.into()));
    }
    fn notify(&self, title: &str, body: &str) {
        locked(&self.toasts).push((title.into(), body.into()));
    }
    fn raise_main_window(&self) {}
    fn new_ack_id(&self) -> String {
        "ack-1".into()
    }
    fn track_ack(&self, _ack_id: &str, _prefix: &str) {}
    fn show_dialog(&self, title: &str, message: &str, _ack_id: &str) -> bool {
        locked(&self.dialogs).push((title.into(), message.into()));
        true
    }
    fn claim_drm_notice(&self, _key: &str) -> bool {
        true
    }
    fn send_frame(&self, _channel: &str, _payload: Value) {}
    fn send_status(&self, payload: Value) {
        locked(&self.statuses).push(payload);
    }
    fn library_title(&self, _app_id: &str) -> String {
        TITLE.into()
    }
    fn next_notice_seq(&self) -> Result<Value, String> {
        Err("unused".into())
    }
    fn notice_seq_last(&self) -> f64 {
        0.0
    }
    fn set_notice_seq_last(&self, _last: f64) {}
}

fn pinned_selection(reason: &str) -> Value {
    json!({
        "kind": "pinned", "pinId": "wine-staging-fixture", "reason": reason,
        "wineBin": "/e/wine", "wineserverBin": "/e/wineserver",
        "label": "Wine-Staging (fixture)", "version": "11.0", "dxvk": null,
    })
}

fn crossover_selection() -> Value {
    json!({ "kind": "crossover", "reason": "cx-healthy", "crossoverBuild": "24.0.2", "binDir": "/cx/bin" })
}

fn use_decision(selection: Value, preflight_kind: &str, override_id: &str) -> Value {
    json!({
        "kind": "use", "selection": selection, "preflight": { "kind": preflight_kind },
        "pin": null, "needsDownload": false, "override": override_id, "logLines": ["engine=x"],
    })
}

fn needs_download() -> Value {
    let mut decision = use_decision(pinned_selection("cx-missing"), "missing", "automatic");
    decision["needsDownload"] = json!(true);
    decision["pin"] = json!({ "id": "wine-staging-11.20" });
    decision
}

fn run(fake: &Fake, notes: &Notes, offline: bool) -> EngineChoice {
    run_with(fake, notes, &RunnerRegistry::new(), offline)
}

fn run_with(fake: &Fake, notes: &Notes, runners: &RunnerRegistry, offline: bool) -> EngineChoice {
    let request = EngineRequest {
        app_id: APP,
        title: TITLE,
        bottle: BOTTLE,
        offline,
    };
    block_on(select_launch_engine(fake, notes, fake, runners, &request))
}

fn done_frames(notes: &Notes) -> usize {
    locked(&notes.statuses)
        .iter()
        .filter(|s| s["status"] == json!("done"))
        .count()
}

#[test]
fn a_first_need_download_that_fails_says_why_and_selects_nothing() {
    let mut fake = Fake::new(needs_download());
    fake.ensure = EnsureOutcome::Failed {
        reason: "download-failed".into(),
        error: "no route".into(),
        close_status: true,
    };
    let notes = Notes::new();
    let choice = run(&fake, &notes, false);
    assert!(matches!(choice, EngineChoice::Refused));
    // Nothing was selected, prepared or recorded, and the download ran for the decision's pin.
    assert_eq!(fake.calls(), ["decide", "ensure"]);
    assert_eq!(*locked(&fake.ensured), ["wine-staging-11.20"]);
    assert_eq!(
        notes.dialog_bodies(),
        ["GameLib couldn't download its built-in engine (download-failed). Check your connection and try again."]
    );
    assert!(notes.has_log(
        "warn",
        "built-in engine unavailable for steam 206060 (download-failed, unspecified)"
    ));
    // The request never reached the engine, so it never closed its status: the head closes it.
    assert_eq!(done_frames(&notes), 1);
    assert_eq!(locked(&notes.toasts).len(), 1);
}

#[test]
fn a_download_the_engine_failed_closes_its_own_status() {
    let mut fake = Fake::new(needs_download());
    fake.ensure = EnsureOutcome::Failed {
        reason: "verify-failed".into(),
        error: "bad hash".into(),
        close_status: false,
    };
    let notes = Notes::new();
    assert!(matches!(run(&fake, &notes, false), EngineChoice::Refused));
    assert_eq!(done_frames(&notes), 0);
    assert!(notes.dialog_bodies()[0].contains("(verify-failed)"));
}

#[test]
fn a_download_a_cancel_or_a_quit_ended_is_silent() {
    let mut fake = Fake::new(needs_download());
    fake.ensure = EnsureOutcome::Aborted;
    let notes = Notes::new();
    assert!(matches!(run(&fake, &notes, false), EngineChoice::Refused));
    assert_eq!(fake.calls(), ["decide", "ensure"]);
    assert!(
        notes.dialog_bodies().is_empty(),
        "an abort is not a failure"
    );
    assert!(locked(&notes.toasts).is_empty());
    assert!(notes.has_log("info", "built-in engine download aborted for steam 206060"));
}

#[test]
fn a_download_that_succeeds_goes_on_to_the_selection_and_the_prepare() {
    let fake = Fake::new(needs_download());
    let notes = Notes::new();
    assert!(matches!(run(&fake, &notes, false), EngineChoice::Ready(_)));
    assert_eq!(
        fake.calls(),
        ["decide", "ensure", "register", "prepare", "record"]
    );
}

#[test]
fn a_decision_that_needs_no_download_never_downloads() {
    let fake = Fake::new(use_decision(
        pinned_selection("cx-missing"),
        "missing",
        "automatic",
    ));
    let notes = Notes::new();
    assert!(matches!(run(&fake, &notes, false), EngineChoice::Ready(_)));
    assert!(!fake.calls().contains(&"ensure".to_string()));
}

#[test]
fn offline_with_the_pin_absent_refuses_before_any_decision_and_names_the_pin() {
    let mut fake = Fake::new(needs_download());
    fake.crossover_missing = Ok(true);
    let notes = Notes::new();
    assert!(matches!(run(&fake, &notes, true), EngineChoice::Refused));
    assert_eq!(fake.calls(), ["is_crossover_missing"]);
    assert!(notes.has_log(
        "warn",
        "launch blocked before pre-flight: offline, CrossOver is missing and the built-in engine wine-staging-11.20 is not installed (crossover-missing)"
    ));
    assert_eq!(
        notes.dialog_bodies(),
        ["GameLib couldn't download its built-in engine (offline). Check your connection and try again."]
    );
}

#[test]
fn offline_a_restore_that_needs_an_absent_pin_refuses_with_its_own_line() {
    let mut fake = Fake::new(needs_download());
    fake.override_value = json!("crossover");
    fake.pins.marker_kind = Some(MarkerKind::NonCrossover);
    fake.pins.restore_needs_absent_pin = true;
    let notes = Notes::new();
    assert!(matches!(run(&fake, &notes, true), EngineChoice::Refused));
    assert_eq!(fake.calls(), ["is_crossover_missing"]);
    assert!(notes.has_log(
        "warn",
        "offline, and returning this bottle to CrossOver needs an engine pin that is not on disk (restore-needs-pin)"
    ));
}

#[test]
fn an_unknown_crossover_lookup_never_refuses_an_offline_launch() {
    let mut fake = Fake::new(use_decision(
        pinned_selection("cx-missing"),
        "missing",
        "automatic",
    ));
    fake.crossover_missing = Err("engine:panic".into());
    let notes = Notes::new();
    assert!(matches!(run(&fake, &notes, true), EngineChoice::Ready(_)));
    assert_eq!(fake.calls()[..2], ["is_crossover_missing", "decide"]);
}

#[test]
fn an_explicit_engine_offline_skips_the_gate_and_an_online_launch_never_asks() {
    let mut fake = Fake::new(use_decision(
        pinned_selection("override"),
        "missing",
        "pinned:x",
    ));
    fake.override_value = json!("pinned:wine-staging-11.20");
    fake.crossover_missing = Ok(true);
    run(&fake, &Notes::new(), true);
    assert!(!fake.calls().contains(&"is_crossover_missing".to_string()));
    let online = Fake::new(use_decision(
        pinned_selection("cx-missing"),
        "missing",
        "automatic",
    ));
    run(&online, &Notes::new(), false);
    assert!(!online.calls().contains(&"is_crossover_missing".to_string()));
}

#[test]
fn an_unavailable_override_names_why_in_english() {
    let fake = Fake::new(
        json!({ "kind": "unavailable", "override": "pinned:x", "detail": "not installed" }),
    );
    let notes = Notes::new();
    assert!(matches!(run(&fake, &notes, false), EngineChoice::Refused));
    assert_eq!(fake.calls(), ["decide"]);
    assert_eq!(
        notes.dialog_bodies(),
        ["The engine chosen for this game in Wine settings is not available (not installed). Choose Automatic or install it."]
    );
    assert!(notes.has_log("warn", "engine override pinned:x is unavailable"));
}

#[test]
fn a_selection_whose_binaries_are_missing_is_rejected_by_label() {
    let mut fake = Fake::new(use_decision(
        pinned_selection("cx-missing"),
        "missing",
        "automatic",
    ));
    fake.paths_exist = false;
    let notes = Notes::new();
    assert!(matches!(run(&fake, &notes, false), EngineChoice::Refused));
    assert_eq!(
        fake.calls(),
        ["decide"],
        "nothing was registered, so nothing needs clearing"
    );
    assert!(notes.has_log(
        "warn",
        "engine selection was rejected (pinned Wine-Staging (fixture)); not launching"
    ));
    assert!(notes.dialog_bodies()[0]
        .starts_with("GameLib couldn't set up Wine-Staging (fixture) for this game"));
}

#[test]
fn a_decision_reply_that_is_not_understood_fails_the_launch_without_a_guess() {
    for bad in [
        json!(null),
        json!({ "kind": "use" }),
        json!({ "kind": "mystery" }),
    ] {
        let fake = Fake::new(bad);
        let choice = run(&fake, &Notes::new(), false);
        assert!(
            matches!(&choice, EngineChoice::Failed(word) if word == REPLY_NOT_UNDERSTOOD),
            "{choice:?}"
        );
        assert_eq!(fake.calls(), ["decide"]);
    }
}

#[test]
fn a_rejected_decision_or_prepare_fails_the_launch_and_leaves_the_clear_to_the_caller() {
    let mut fake = Fake::new(use_decision(
        pinned_selection("cx-missing"),
        "missing",
        "automatic",
    ));
    fake.decide = Err("engine_decide_launch:shutdown".into());
    assert!(matches!(
        run(&fake, &Notes::new(), false),
        EngineChoice::Failed(w) if w == "engine_decide_launch:shutdown"
    ));
    let fake = Fake::new(use_decision(
        pinned_selection("cx-missing"),
        "missing",
        "automatic",
    ))
    .with_prepares(vec![Err("engine_bottle_prepare:panic".into())]);
    let choice = run(&fake, &Notes::new(), false);
    assert!(matches!(choice, EngineChoice::Failed(w) if w == "engine_bottle_prepare:panic"));
    assert_eq!(fake.calls(), ["decide", "register", "prepare"]);
}

#[test]
fn a_prepare_reply_that_is_not_understood_fails_the_launch() {
    let fake = Fake::new(use_decision(
        pinned_selection("cx-missing"),
        "missing",
        "automatic",
    ))
    .with_prepares(vec![Ok(json!({ "ok": "maybe" }))]);
    let choice = run(&fake, &Notes::new(), false);
    assert!(matches!(choice, EngineChoice::Failed(w) if w == REPLY_NOT_UNDERSTOOD));
}

#[test]
fn a_crossover_restore_without_a_dxvk_source_makes_the_pin_available_and_asks_again() {
    let refusal = json!({ "ok": false, "reason": "dxvk-failed", "detail": "no DXVK source to restore (the pin is absent)" });
    let fake = Fake::new(use_decision(crossover_selection(), "healthy", "automatic"))
        .with_prepares(vec![
            Ok(refusal),
            Ok(json!({ "ok": true, "changed": true })),
        ]);
    let notes = Notes::new();
    assert!(matches!(run(&fake, &notes, false), EngineChoice::Ready(_)));
    assert_eq!(
        fake.calls(),
        ["decide", "register", "prepare", "ensure", "prepare", "record"]
    );
    // The pin is the bottle marker's, and the second ask is the first one again.
    assert_eq!(*locked(&fake.ensured), ["marker-pin"]);
    let asked = locked(&fake.prepare_requests).clone();
    assert_eq!(asked[0], asked[1]);
    assert_eq!(asked[0]["crossoverHealthy"], json!(true));
    assert_eq!(
        asked[0]["crossoverSettings"]["wineVersion"]["type"],
        json!("crossover")
    );
    assert_eq!(asked[0]["ownBottle"], json!({ "name": BOTTLE }));
    // The real switch is "setting up", not a stale download percentage.
    assert_eq!(
        *locked(&notes.statuses),
        [
            json!({ "appName": APP, "runner": "steam", "status": "engine-download", "context": "setting-up" })
        ]
    );
}

#[test]
fn a_restore_that_still_has_no_source_after_the_pin_refuses_the_crossover_launch() {
    let refusal =
        json!({ "ok": false, "reason": "dxvk-failed", "detail": "no DXVK source to restore (x)" });
    let fake = Fake::new(use_decision(crossover_selection(), "healthy", "automatic"))
        .with_prepares(vec![Ok(refusal.clone()), Ok(refusal)]);
    let notes = Notes::new();
    assert!(matches!(run(&fake, &notes, false), EngineChoice::Refused));
    assert_eq!(
        fake.calls(),
        ["decide", "register", "prepare", "ensure", "prepare", "clear"]
    );
    assert!(notes.dialog_bodies()[0]
        .starts_with("GameLib couldn't finish switching Fixture Game back to CrossOver"));
}

#[test]
fn a_dxvk_failure_that_is_not_a_missing_source_never_retries() {
    let refusal =
        json!({ "ok": false, "reason": "dxvk-failed", "detail": "the DXVK restore failed" });
    let fake = Fake::new(use_decision(crossover_selection(), "healthy", "automatic"))
        .with_prepares(vec![Ok(refusal)]);
    assert!(matches!(
        run(&fake, &Notes::new(), false),
        EngineChoice::Refused
    ));
    assert!(!fake.calls().contains(&"ensure".to_string()));
}

#[test]
fn the_built_in_engines_dxvk_failure_continues_and_the_launch_is_recorded() {
    let refusal =
        json!({ "ok": false, "reason": "dxvk-failed", "detail": "the DXVK setup failed" });
    let fake = Fake::new(use_decision(
        pinned_selection("cx-missing"),
        "missing",
        "automatic",
    ))
    .with_prepares(vec![Ok(refusal)]);
    let notes = Notes::new();
    assert!(matches!(run(&fake, &notes, false), EngineChoice::Ready(_)));
    assert!(fake
        .calls()
        .ends_with(&["prepare".to_string(), "record".to_string()]));
    assert!(notes.has_log("warn", "DXVK setup failed (dxvk-failed); continuing"));
}

#[test]
fn each_prepare_refusal_says_what_it_means_in_english_and_clears_what_it_registered() {
    let cases = [
        (
            "shared-bottle",
            "Fixture Game is installed in GameLib's shared bridge bottle",
        ),
        (
            "bottle-busy",
            "Fixture Game is installed in GameLib's shared bridge bottle",
        ),
        (
            "marker-newer",
            "Fixture Game's game files were last set up by a newer version of GameLib",
        ),
    ];
    for (reason, text) in cases {
        let refusal = json!({ "ok": false, "reason": reason, "detail": "d" });
        let fake = Fake::new(use_decision(crossover_selection(), "healthy", "automatic"))
            .with_prepares(vec![Ok(refusal)]);
        let notes = Notes::new();
        assert!(
            matches!(run(&fake, &notes, false), EngineChoice::Refused),
            "{reason}"
        );
        assert_eq!(
            fake.calls(),
            ["decide", "register", "prepare", "clear"],
            "{reason}"
        );
        assert!(
            notes.dialog_bodies()[0].starts_with(text),
            "{reason}: {:?}",
            notes.dialog_bodies()
        );
        assert!(notes.has_log(
            "warn",
            &format!("cannot switch engine ({reason}); not launching")
        ));
    }
}

#[test]
fn any_other_prepare_refusal_is_silent_and_still_refuses() {
    for reason in ["game-running", "invalid-bottle", "switch-failed"] {
        let refusal = json!({ "ok": false, "reason": reason, "detail": "d" });
        let fake = Fake::new(use_decision(crossover_selection(), "healthy", "automatic"))
            .with_prepares(vec![Ok(refusal)]);
        let notes = Notes::new();
        assert!(
            matches!(run(&fake, &notes, false), EngineChoice::Refused),
            "{reason}"
        );
        assert!(notes.dialog_bodies().is_empty(), "{reason}");
        assert!(locked(&notes.toasts).is_empty(), "{reason}");
        assert!(fake.calls().contains(&"clear".to_string()), "{reason}");
    }
}

#[test]
fn a_clear_that_does_not_reach_rust_is_logged_and_the_refusal_stands() {
    let refusal = json!({ "ok": false, "reason": "switch-failed", "detail": "d" });
    let mut fake = Fake::new(use_decision(crossover_selection(), "healthy", "automatic"))
        .with_prepares(vec![Ok(refusal)]);
    fake.clear = Err("engine_selection_clear:shutdown".into());
    let notes = Notes::new();
    assert!(matches!(run(&fake, &notes, false), EngineChoice::Refused));
    assert!(notes.has_log(
        "warn",
        "engine: appId 206060 clear-failed (engine_selection_clear:shutdown)"
    ));
}

#[test]
fn a_refused_record_never_stops_a_launch_that_is_otherwise_ready() {
    let mut fake = Fake::new(use_decision(crossover_selection(), "healthy", "automatic"));
    fake.record = Err("engine_state_record_decision:bad-args".into());
    let notes = Notes::new();
    assert!(matches!(run(&fake, &notes, false), EngineChoice::Ready(_)));
    assert!(notes.has_log(
        "warn",
        "could not record the launch decision (engine_state_record_decision:bad-args)"
    ));
}

#[test]
fn the_decisions_log_lines_come_after_the_selection_line() {
    let fake = Fake::new(use_decision(crossover_selection(), "healthy", "automatic"));
    let notes = Notes::new();
    run(&fake, &notes, false);
    let lines: Vec<String> = locked(&notes.logs).iter().map(|(_, l)| l.clone()).collect();
    assert_eq!(
        lines,
        [
            "Engine: 206060 uses engine=crossover build=24.0.2 reason=cx-healthy",
            "SteamGame: appId 206060 engine=x",
        ]
    );
}

#[test]
fn the_fallback_toast_names_why_and_only_an_automatic_choice_gets_one() {
    let toast = |reason: &str, override_id: &str| -> Vec<(String, String)> {
        let fake = Fake::new(use_decision(
            pinned_selection(reason),
            "missing",
            override_id,
        ));
        let notes = Notes::new();
        assert!(matches!(run(&fake, &notes, false), EngineChoice::Ready(_)));
        let toasts = locked(&notes.toasts).clone();
        toasts
    };
    let title = TITLE.to_string();
    assert_eq!(
        toast("cx-missing", "automatic"),
        [(
            title.clone(),
            "CrossOver not found \u{2014} using built-in engine".to_string()
        )]
    );
    assert_eq!(
        toast("cx-expired", "automatic"),
        [(
            title.clone(),
            "CrossOver trial expired \u{2014} using built-in engine".to_string()
        )]
    );
    assert_eq!(
        toast("cx-broken", "automatic"),
        [(
            title,
            "CrossOver isn't working \u{2014} using built-in engine".to_string()
        )]
    );
    assert!(toast("cx-inconclusive", "automatic").is_empty());
    assert!(toast("override", "pinned:wine-staging-11.20").is_empty());
}

#[test]
fn a_crossover_choice_gets_no_toast() {
    let fake = Fake::new(use_decision(crossover_selection(), "healthy", "automatic"));
    let notes = Notes::new();
    assert!(matches!(run(&fake, &notes, false), EngineChoice::Ready(_)));
    assert!(locked(&notes.toasts).is_empty());
}

#[test]
fn the_settings_the_launch_starts_from_follow_the_registered_engine() {
    let fake = Fake::new(use_decision(
        pinned_selection("cx-missing"),
        "missing",
        "automatic",
    ));
    let EngineChoice::Ready(view) = run(&fake, &Notes::new(), false) else {
        panic!("ready");
    };
    assert_eq!(view.wine_version.name, "Wine-Staging (fixture)");
    let fake = Fake::new(use_decision(crossover_selection(), "healthy", "automatic"));
    let EngineChoice::Ready(view) = run(&fake, &Notes::new(), false) else {
        panic!("ready");
    };
    assert_eq!(view.wine_version.name, "CrossOver (bridge bottle runtime)");
}

#[test]
fn a_runner_registered_for_the_app_wins_the_settings_the_launch_starts_from() {
    let runners = RunnerRegistry::new();
    let settings = serde_json::from_value(json!({
        "wineVersion": { "bin": "/r/wine", "name": "DRM clone", "type": "crossover", "wineserver": "/r/ws" },
        "wineCrossoverBottle": BOTTLE,
        "enviromentOptions": [],
    }))
    .unwrap();
    assert!(runners.set(
        APP,
        RunnerEntry {
            kind: RunnerKind::Drm,
            settings
        }
    ));
    let fake = Fake::new(use_decision(
        pinned_selection("cx-missing"),
        "missing",
        "automatic",
    ));
    let EngineChoice::Ready(view) = run_with(&fake, &Notes::new(), &runners, false) else {
        panic!("ready");
    };
    assert_eq!(view.wine_version.name, "DRM clone");
}

#[test]
fn a_refused_launch_leaves_no_selection_a_later_read_could_see() {
    let refusal = json!({ "ok": false, "reason": "shared-bottle", "detail": "d" });
    let fake = Fake::new(use_decision(
        pinned_selection("cx-missing"),
        "missing",
        "automatic",
    ))
    .with_prepares(vec![Ok(refusal)]);
    run(&fake, &Notes::new(), false);
    assert!(fake.engine_selection(APP).is_none());
}
