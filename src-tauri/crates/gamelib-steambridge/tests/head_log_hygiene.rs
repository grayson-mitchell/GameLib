//! T-28-04 (97-11, T-97-26): the launch head formats no path, setting value or the user's home into a log line.
//!
//! Every `launch_head` case the head runs is replayed through `head::run` over its scripted ports, and everything the head logged
//! is collected from both places a line can go: the head's own notice port (`NoticePorts::info` and `warn`, which the shell fills
//! with `shell_log`) and the `log` facade (the fake-HOME capturing `log::Log` of `bottle_log_hygiene.rs`, every level, every
//! thread). The cases cover every arm: the TCP launch, the DRM seam, the launch without Steam, the refusals (CEG, a missing
//! shim, a missing exe, an engine that is unavailable), the engine choices and their failures, the known fixes, the DLL
//! overrides, the in-flight join and a head step that fails.
//!
//! The planted values are the case's fake HOME (as the temp directory spells it and as the OS resolves it), its unique
//! directory name, and every string the recording holds that sits under that HOME: the exe, the bottle and prefix, the engine's
//! wine binary, the install root, the settings paths. A per-game environment value is planted too. No captured line may carry
//! one. An app id, a bottle name (which is `GameLibSteamBridge-<appId>`), a status word and a count are allowed, and the test
//! shows the capture is not empty and sees the app id, so a head that logged nothing cannot pass.
//!
//! One test in its own binary: the `log` capture is process-wide.
#![cfg(unix)]

mod common;
mod head_ports;
mod head_rig;

use std::collections::BTreeSet;
use std::sync::atomic::Ordering;
use std::sync::{Mutex, Once};

use gamelib_core::shutdown::Shutdown;
use gamelib_steambridge::head::run::{run, HeadOptions};
use serde_json::Value;

static RECORDS: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Captures every record at every level, from any thread.
struct Capture;

impl log::Log for Capture {
    fn enabled(&self, _: &log::Metadata) -> bool {
        true
    }
    fn log(&self, record: &log::Record) {
        let line = format!("{} {} {}", record.level(), record.target(), record.args());
        RECORDS.lock().unwrap_or_else(|e| e.into_inner()).push(line);
    }
    fn flush(&self) {}
}

fn install_logger() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        static CAPTURE: Capture = Capture;
        log::set_logger(&CAPTURE).expect("install the capture logger");
        log::set_max_level(log::LevelFilter::Trace);
    });
}

fn records() -> Vec<String> {
    std::mem::take(&mut *RECORDS.lock().unwrap_or_else(|e| e.into_inner()))
}

/// Every string leaf of `value`.
fn leaves<'a>(value: &'a Value, out: &mut Vec<&'a str>) {
    match value {
        Value::String(s) => out.push(s),
        Value::Array(items) => items.iter().for_each(|v| leaves(v, out)),
        Value::Object(map) => map.values().for_each(|v| leaves(v, out)),
        _ => {}
    }
}

/// What a case plants: the HOME as spelled and as resolved, its unique directory name, every recorded string under the HOME
/// and every per-game environment value the recorded launch carries.
fn planted(rig: &head_rig::Rig) -> BTreeSet<String> {
    let home = rig.home.path().to_string_lossy().into_owned();
    let mut out = BTreeSet::new();
    out.insert(home.clone());
    if let Ok(real) = rig.home.path().canonicalize() {
        out.insert(real.to_string_lossy().into_owned());
    }
    if let Some(name) = rig.home.path().file_name() {
        out.insert(name.to_string_lossy().into_owned());
    }
    let recorded = rig.home.expand(&Value::Array(rig.step.rust()));
    let mut strings = Vec::new();
    leaves(&recorded, &mut strings);
    out.extend(
        strings
            .into_iter()
            .filter(|s| s.contains(&home))
            .map(str::to_string),
    );
    for entry in rig.step.rust() {
        for env in entry["args"][0]["settings"]["enviromentOptions"]
            .as_array()
            .into_iter()
            .flatten()
        {
            // An overlay's own variables carry the app id (`SteamAppId=<id>`), which the doc above allows in a line.
            if let Some(value) = env["value"]
                .as_str()
                .filter(|v| v.len() >= 4 && *v != rig.app_id)
            {
                out.insert(value.to_string());
            }
        }
    }
    out
}

/// Runs one case's step through `head::run` and answers the lines the head logged, with the values it planted.
fn replay(
    case: &common::Case,
    runtime: &tokio::runtime::Runtime,
) -> (Vec<String>, BTreeSet<String>) {
    let rig = head_rig::rig(case, Shutdown::new());
    let opts = HeadOptions {
        without_steam: head_rig::without_steam_args(&rig.step),
        ..HeadOptions::default()
    };
    let plays = rig.step.input()["plays"].as_u64().unwrap_or(1);
    runtime.block_on(async {
        if plays == 2 {
            rig.ops
                .switches
                .yield_in_settle
                .store(true, Ordering::SeqCst);
            let _ = tokio::join!(
                run(&rig.ctx, &rig.app_id, opts.clone()),
                run(&rig.ctx, &rig.app_id, opts.clone())
            );
        } else {
            if case.id.ends_with("head-step-throws-reports-launch-failed") {
                rig.ops
                    .switches
                    .facts_unreadable
                    .store(true, Ordering::SeqCst);
            }
            let _ = run(&rig.ctx, &rig.app_id, opts).await;
        }
    });
    let lines = rig
        .notices
        .take_logs()
        .into_iter()
        .map(|(level, line)| format!("{level} {line}"))
        .collect();
    (lines, planted(&rig))
}

#[test]
fn no_log_line_of_the_launch_head_carries_a_path_a_setting_or_the_home() {
    install_logger();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("build the test runtime");
    let cases = head_rig::head_cases();
    assert!(cases.len() >= 40, "{} cases", cases.len());

    let mut leaks = Vec::new();
    let mut captured = 0;
    let mut saw_app_id = false;
    let mut saw_start = false;
    for case in &cases {
        let _ = records();
        let (mut lines, planted) = replay(case, &runtime);
        lines.extend(records());
        captured += lines.len();
        saw_app_id |= lines.iter().any(|l| l.contains("206060"));
        // 97.3-06: the fixed start line of every run the head takes (the gate greps it), planted values included above.
        saw_start |= lines
            .iter()
            .any(|l| l.ends_with("bridge head [206060]: start"));
        for line in &lines {
            for value in &planted {
                if line.contains(value.as_str()) {
                    leaks.push(format!("{}: {line:?} carries {value:?}", case.id));
                }
            }
        }
    }

    // The capture is not empty and sees the app id: a head that logged nothing, or a capture that saw nothing, cannot pass.
    assert!(captured > 0, "the capture is empty");
    assert!(saw_app_id, "no captured line names the app id");
    assert!(saw_start, "no captured line is the head's start line");
    assert!(leaks.is_empty(), "{}", leaks.join("\n"));
}

// ---------------------------------------------------------------------------------------------------------------------
// 97.3-03 (T-97.3-07): a port's error text never reaches a head engine log line
// ---------------------------------------------------------------------------------------------------------------------

mod planted_errors {
    use std::collections::VecDeque;
    use std::sync::Mutex;

    use gamelib_core::process::BoxFuture;
    use gamelib_engine::bottles::registry::EngineSelection;
    use gamelib_engine::engines::NonCrossoverEngine;
    use gamelib_steambridge::head::engine::{select_launch_engine, EngineRequest};
    use gamelib_steambridge::head::ports::{
        EnginePorts, EnsureOutcome, NoticePorts, PinFacts, SettingsSource,
    };
    use gamelib_steambridge::head::settings::RunnerRegistry;
    use serde_json::{json, Map, Value};

    /// The text every failing port answers: an absolute path under the test HOME.
    pub const PLANTED: &str =
        "/home/planted-user/Library/Application Support/GameLib/secret-bottle";
    const APP: &str = "206060";

    pub struct Failing {
        pub decide: Value,
        pub ensure: EnsureOutcome,
        pub prepare: Value,
        calls: Mutex<VecDeque<()>>,
    }

    impl Failing {
        pub fn new(decide: Value, ensure: EnsureOutcome, prepare: Value) -> Failing {
            Failing {
                decide,
                ensure,
                prepare,
                calls: Mutex::new(VecDeque::new()),
            }
        }
    }

    impl EnginePorts for Failing {
        fn stored_override(&self, _: &str) -> Value {
            Value::Null
        }
        fn wine_bin_hints(&self) -> Vec<String> {
            Vec::new()
        }
        fn monitor_phase(&self, _: &str) -> BoxFuture<Option<String>> {
            Box::pin(async { None })
        }
        fn is_crossover_missing(&self, _: Vec<String>) -> BoxFuture<Result<bool, String>> {
            Box::pin(async { Ok(false) })
        }
        fn pin_facts(&self, _: &str) -> PinFacts {
            PinFacts {
                marker_kind: None,
                current_pin_id: "wine-staging-11.20".into(),
                current_pin_installed: false,
                restore_needs_absent_pin: false,
            }
        }
        fn decide_launch(&self, _: Value) -> BoxFuture<Result<Value, String>> {
            let reply = self.decide.clone();
            Box::pin(async move { Ok(reply) })
        }
        fn ensure_pinned_engine(&self, _: &str, _: &str) -> BoxFuture<EnsureOutcome> {
            let reply = self.ensure.clone();
            Box::pin(async move { reply })
        }
        fn path_exists(&self, _: &str) -> bool {
            true
        }
        fn register_selection(&self, _: &str, _: &EngineSelection) {
            self.calls.lock().unwrap().push_back(());
        }
        fn prepare_bottle(&self, _: Value) -> BoxFuture<Result<Value, String>> {
            let reply = self.prepare.clone();
            Box::pin(async move { Ok(reply) })
        }
        fn restore_pin_id(&self, _: &str) -> String {
            "marker-pin".into()
        }
        fn record_decision(&self, _: Value) -> BoxFuture<Result<Value, String>> {
            Box::pin(async { Err(PLANTED.to_string()) })
        }
        fn state_facts(&self, _: &str) -> Value {
            json!({})
        }
        fn clear_selection(&self, _: &str) -> BoxFuture<Result<(), String>> {
            Box::pin(async { Err(PLANTED.to_string()) })
        }
        fn reconcile_marker(&self, _: &str) -> BoxFuture<Result<Value, String>> {
            Box::pin(async { Err(PLANTED.to_string()) })
        }
        fn hold_page_probes(&self, _: &str) -> BoxFuture<Box<dyn std::any::Any + Send>> {
            Box::pin(async { Box::new(()) as Box<dyn std::any::Any + Send> })
        }
        fn preflight_crossover(&self, _: Value) -> BoxFuture<Result<Value, String>> {
            Box::pin(async { Err(PLANTED.to_string()) })
        }
    }

    impl SettingsSource for Failing {
        fn global_settings(&self) -> Value {
            json!({ "wineVersion": { "bin": "/g/wine", "name": "G", "type": "wine", "wineserver": "/g/ws" } })
        }
        fn crossover_wine(&self, label: &str) -> Option<Value> {
            Some(
                json!({ "bin": "/cx/wine", "name": label, "type": "crossover", "wineserver": "/cx/ws" }),
            )
        }
        fn engine_selection(&self, _: &str) -> Option<NonCrossoverEngine> {
            None
        }
        fn fallback_settings(&self, _: &str, _: &NonCrossoverEngine, base: &Value) -> Value {
            base.clone()
        }
    }

    #[derive(Default)]
    pub struct Lines(Mutex<Vec<String>>);

    impl Lines {
        pub fn all(&self) -> Vec<String> {
            self.0.lock().unwrap().clone()
        }
    }

    impl NoticePorts for Lines {
        fn copy(&self, _: &str, default: &str, _: &Map<String, Value>) -> String {
            default.to_string()
        }
        fn info(&self, line: &str) {
            self.0.lock().unwrap().push(line.to_string());
        }
        fn warn(&self, line: &str) {
            self.0.lock().unwrap().push(line.to_string());
        }
        fn notify(&self, _: &str, _: &str) {}
        fn raise_main_window(&self) {}
        fn new_ack_id(&self) -> String {
            "ack".into()
        }
        fn track_ack(&self, _: &str, _: &str) {}
        fn show_dialog(&self, _: &str, _: &str, _: &str) -> bool {
            true
        }
        fn claim_drm_notice(&self, _: &str) -> bool {
            true
        }
        fn send_frame(&self, _: &str, _: Value) {}
        fn send_status(&self, _: Value) {}
        fn library_title(&self, _: &str) -> String {
            "Fixture".into()
        }
        fn next_notice_seq(&self) -> Result<Value, String> {
            Err("unused".into())
        }
        fn notice_seq_last(&self) -> f64 {
            0.0
        }
        fn set_notice_seq_last(&self, _: f64) {}
    }

    fn crossover_use() -> Value {
        json!({
            "kind": "use",
            "selection": { "kind": "crossover", "reason": "cx-healthy", "crossoverBuild": "24.0.2", "binDir": "/cx/bin" },
            "preflight": { "kind": "healthy" }, "pin": null, "needsDownload": false,
            "override": "automatic", "logLines": [],
        })
    }

    fn pinned_download() -> Value {
        json!({
            "kind": "use",
            "selection": { "kind": "pinned", "pinId": "p", "reason": "cx-missing", "wineBin": "/e/wine",
                           "wineserverBin": "/e/ws", "label": "E", "version": "1", "dxvk": null },
            "preflight": { "kind": "missing" }, "pin": { "id": "p" }, "needsDownload": true,
            "override": "automatic", "logLines": [],
        })
    }

    /// Runs one selection and answers every line it logged.
    pub fn lines_of(engine: &Failing) -> Vec<String> {
        let notes = Lines::default();
        let request = EngineRequest {
            app_id: APP,
            title: "Fixture",
            bottle: "GameLibSteamBridge-206060",
            offline: false,
        };
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime");
        let _ = runtime.block_on(select_launch_engine(
            engine,
            &notes,
            engine,
            &RunnerRegistry::new(),
            &request,
        ));
        notes.all()
    }

    pub fn cases() -> Vec<(&'static str, Failing)> {
        let failed = |reason: &str| EnsureOutcome::Failed {
            reason: reason.into(),
            error: PLANTED.into(),
            close_status: true,
        };
        let refusal = |reason: &str| json!({ "ok": false, "reason": reason, "detail": PLANTED });
        vec![
            (
                "override-unavailable",
                Failing::new(
                    json!({ "kind": "unavailable", "override": "pinned:x", "detail": PLANTED }),
                    EnsureOutcome::Ready,
                    json!({ "ok": true }),
                ),
            ),
            (
                "download-failed",
                Failing::new(
                    pinned_download(),
                    failed("download-failed"),
                    json!({ "ok": true }),
                ),
            ),
            (
                "switch-failed",
                Failing::new(
                    crossover_use(),
                    EnsureOutcome::Ready,
                    refusal("switch-failed"),
                ),
            ),
            (
                "dxvk-restore-failed",
                Failing::new(
                    crossover_use(),
                    EnsureOutcome::Ready,
                    refusal("dxvk-failed"),
                ),
            ),
            (
                "shared-bottle",
                Failing::new(
                    crossover_use(),
                    EnsureOutcome::Ready,
                    refusal("shared-bottle"),
                ),
            ),
            (
                "record-refused",
                Failing::new(crossover_use(), EnsureOutcome::Ready, json!({ "ok": true })),
            ),
        ]
    }
}

#[test]
fn engine_port_errors_with_a_planted_path_never_reach_the_log() {
    let mut leaks = Vec::new();
    let mut total = 0;
    for (name, engine) in planted_errors::cases() {
        let lines = planted_errors::lines_of(&engine);
        assert!(
            lines.iter().any(|l| l.contains("206060")),
            "{name}: no line names the app id: {lines:?}"
        );
        total += lines.len();
        for line in &lines {
            for needle in [
                planted_errors::PLANTED,
                "planted-user",
                "secret-bottle",
                "/home/",
            ] {
                if line.contains(needle) {
                    leaks.push(format!("{name}: {line:?} carries {needle:?}"));
                }
            }
        }
    }
    assert!(total > 0, "the capture is empty");
    assert!(leaks.is_empty(), "{}", leaks.join("\n"));
}
