//! The notices family (97-02) replayed through the Rust head's notices (`head::notices`, 97-08), held to the TypeScript
//! goldens `steamBridgeNotices.oracle.test.ts` recorded from `bridgeLaunchNotices.ts`, `gameEngineDialogs.ts` and
//! `bridgeDirectLaunchOutcome.ts`.
//!
//! **What a recorded step is.** One notice function over the head rig, and everything it did: the frames (`emits`,
//! `bus`), the toasts (`notifies`), the `steampoll_next_notice_seq` call (`rust`), the window raises, the display acks
//! the dialog tracked and how the case settled them, the stored `.bridge` record after the step and every log line, in
//! call order.
//!
//! **How a step is held.** The Rust function runs over [`ReplayNoticePorts`] (`tests/head_ports`) and a one-document
//! `steam_metadata` store seeded from the case. [`Scripted::finish`] holds the frames and the toasts to the recording;
//! this file holds the stored `.bridge` record, the answer and the log lines. Each case runs twice: over the empty
//! catalogue (every copy is its inline English default) and over the shipped English one (what the recorder read), so
//! a default that drifted from `public/locales/en` fails here.
//!
//! **Named deltas** (none changes a word a player reads):
//! - *No fabricated entry.* The TypeScript's writer made a minimal `steam_metadata` entry for an app that had none and
//!   logged a line saying so; the Rust never creates one (the library owner does, Pitfall 5). The replay seeds the same
//!   minimal entry, so the stored record compares, and the one recorded line is dropped from the expectation.

mod common;
mod head_ports;

use std::sync::{Arc, Mutex, MutexGuard};

use common::{load_family, report, Case, FakeHome, Scripted, Step};
use gamelib_i18n::Catalog;
use gamelib_steambridge::head::notices::notify_bridge_limited;
use gamelib_steambridge::ports::BridgeStore;
use gamelib_steambridge::verdict::{BridgeVerdict, ScanArch, ScanStatus, ScanVerdict};
use head_ports::ReplayNoticePorts;
use serde_json::{json, Map, Value};

/// The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorder's own case
/// floor (`NOTICES_FLOOR` in the oracle) is the recorded count.
const NOTICES_FLOOR: usize = 38;

const FAMILY: &str = "notices";

/// The app every case runs for (`HEAD_APP` of the head rig).
const APP: &str = "206060";

/// The tracer: the first launch of a game whose helper stubbed interfaces.
const TRACER: &str = "notices--limited-first-launch-stubbed-interfaces-notifies";

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

// ---------------------------------------------------------------------------------------------
// The rig
// ---------------------------------------------------------------------------------------------

/// The `steam_metadata` document of one case, in memory: the one store the notices write (`.bridge`).
struct MemStore {
    entries: Mutex<Map<String, Value>>,
}

impl MemStore {
    /// The case's seeded document, plus the minimal entry the TypeScript's writer would have made for [`APP`].
    fn seeded(case: &Case) -> MemStore {
        let mut entries = case
            .seed_stores()
            .get(common::METADATA_STORE)
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        entries
            .entry(APP.to_string())
            .or_insert_with(|| json!({ "art_cover": "", "art_square": "", "extra": {} }));
        MemStore {
            entries: Mutex::new(entries),
        }
    }
}

impl BridgeStore for MemStore {
    fn bridge_record(&self, app_id: &str) -> Option<Value> {
        locked(&self.entries)
            .get(app_id)?
            .get("bridge")
            .filter(|v| !v.is_null())
            .cloned()
    }

    fn replace_bridge_record(&self, app_id: &str, record: Option<Value>) -> Result<bool, String> {
        let mut entries = locked(&self.entries);
        let Some(Value::Object(entry)) = entries.get_mut(app_id) else {
            return Ok(false);
        };
        match record {
            Some(record) => {
                entry.insert("bridge".to_string(), record);
            }
            None => {
                entry.remove("bridge");
            }
        }
        Ok(true)
    }
}

/// The two catalogues every case runs over.
fn catalogs() -> [(&'static str, Catalog); 2] {
    let locales = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../public/locales");
    [
        ("the inline defaults", Catalog::default()),
        (
            "the shipped English catalogue",
            Catalog::load(&locales, "en"),
        ),
    ]
}

/// The verdict the recorder handed `maybeNotifyBridgeLimited`: only the members the notice reads (the TypeScript passed
/// it unchecked, so a partial `scan` is what a recording holds). `null` is no verdict.
fn verdict_of(raw: &Value) -> Option<BridgeVerdict> {
    let object = raw.as_object()?;
    let mut verdict = BridgeVerdict::default();
    if let Some(scan) = object.get("scan") {
        verdict.scan = Some(ScanVerdict {
            status: ScanStatus::Clean,
            arch: ScanArch::X64,
            missing_symbols: Vec::new(),
            interface_versions: Map::new(),
            stubbed_interfaces: scan["stubbedInterfaces"]
                .as_array()
                .map(|names| {
                    names
                        .iter()
                        .filter_map(|n| n.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default(),
            shim_export_set_version: String::new(),
            scanned_at: String::new(),
            drm_wrapper: None,
            managed_scan: None,
            original_fingerprints: None,
        });
    }
    verdict.limited_notice_shown = object.get("limitedNoticeShown").and_then(Value::as_bool);
    verdict.identity_fallback = object.get("identityFallback").and_then(Value::as_bool);
    Some(verdict)
}

/// The recorded log lines as the Rust writes them (the named deltas applied to the recording, never to the Rust).
fn want_logs(step: &Step) -> Vec<(String, String)> {
    step.result()["logs"]
        .as_array()
        .map(|lines| {
            lines
                .iter()
                .map(|l| {
                    (
                        l["level"].as_str().unwrap_or_default().to_string(),
                        l["message"].as_str().unwrap_or_default().to_string(),
                    )
                })
                // The fabricated-entry line (see the module doc): the Rust never creates the entry.
                .filter(|(_, line)| {
                    !(line.starts_with("bridgeVerdict: appId ")
                        && line.contains("no metadata entry exists yet"))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Runs one step's notice over the ports and answers what it answered; `Err` names a step this file cannot replay.
fn run_step(step: &Step, ports: &ReplayNoticePorts, store: &MemStore) -> Result<Value, String> {
    let input = step.input();
    match step.op() {
        "limited" => {
            let verdict = verdict_of(&input["verdict"]);
            notify_bridge_limited(
                ports,
                store,
                APP,
                verdict.as_ref(),
                input["identityFallback"].as_bool().unwrap_or(false),
            );
            Ok(Value::Null)
        }
        other => Err(format!("the op {other} is not replayed here")),
    }
}

/// One step: the problems found, each naming what differs from the recording.
fn replay_step(
    step: &Step,
    scripted: &Scripted,
    ports: &ReplayNoticePorts,
    store: &MemStore,
) -> Vec<String> {
    let mut problems = Vec::new();
    scripted.begin(step);
    let result = step.result();
    match run_step(step, ports, store) {
        Ok(answer) => {
            if answer != result["answer"] {
                problems.push(format!(
                    "answer: recorded {}, the Rust answered {answer}",
                    result["answer"]
                ));
            }
        }
        Err(why) => problems.push(why),
    }
    let record = store.bridge_record(APP).unwrap_or(Value::Null);
    if record != result["bridgeRecord"] {
        problems.push(format!(
            "bridgeRecord: recorded {}, the Rust stored {record}",
            result["bridgeRecord"]
        ));
    }
    let want = want_logs(step);
    let got = ports.take_logs();
    if got != want {
        problems.push(format!("logs: recorded {want:?}, the Rust logged {got:?}"));
    }
    if let Err(more) = scripted.finish() {
        problems.extend(more);
    }
    problems
}

/// Replays every step of one case over `catalog`; the problems found, each naming its step.
fn replay_case(case: &Case, catalog: Catalog) -> Vec<String> {
    let home = FakeHome::for_case(case);
    let scripted = Scripted::new(case, &home);
    let ports = ReplayNoticePorts::new(Arc::clone(&scripted), catalog);
    let store = MemStore::seeded(case);
    let mut problems = Vec::new();
    for (index, step) in case.steps().iter().enumerate() {
        problems.extend(
            replay_step(step, &scripted, &ports, &store)
                .into_iter()
                .map(|p| format!("{} step {index} ({}): {p}", case.id, step.op())),
        );
    }
    problems
}

/// Every case over both catalogues.
fn replay_everywhere(case: &Case) -> Vec<String> {
    catalogs()
        .into_iter()
        .flat_map(|(name, catalog)| {
            replay_case(case, catalog)
                .into_iter()
                .map(move |p| format!("[{name}] {p}"))
        })
        .collect()
}

fn family() -> (Vec<Case>, common::Manifest) {
    let (cases, manifest) = load_family(FAMILY).expect("the notices family loads");
    assert!(
        manifest.count >= NOTICES_FLOOR && manifest.floor >= NOTICES_FLOOR,
        "the family holds {} cases (manifest floor {}), below this test's floor {NOTICES_FLOOR}",
        manifest.count,
        manifest.floor
    );
    (cases, manifest)
}

fn case_named<'a>(cases: &'a [Case], id: &str) -> &'a Case {
    cases
        .iter()
        .find(|c| c.id == id)
        .unwrap_or_else(|| panic!("the family holds no case {id}"))
}

// ---------------------------------------------------------------------------------------------
// The tests
// ---------------------------------------------------------------------------------------------

/// The tracer: the limited-features notice end to end, from the verdict through the writers, the toast and the log
/// line. `identityFallback` is written, the toast carries the recorded title and body, `limitedNoticeShown` is written
/// after it, and the recorded `[bridge-notice]` line is the one logged.
#[test]
fn the_limited_notice_runs_end_to_end_in_rust() {
    let (cases, _) = family();
    let case = case_named(&cases, TRACER);
    let problems = replay_everywhere(case);
    assert!(problems.is_empty(), "{}", problems.join("\n"));

    let step = &case.steps()[0];
    assert_eq!(
        step.notifies(),
        [json!({
            "title": "Some Steam features are limited",
            "body": "Achievements and cloud saves do not sync for this game via the bridge.",
        })]
    );
    assert_eq!(
        step.result()["bridgeRecord"],
        json!({ "identityFallback": false, "limitedNoticeShown": true })
    );
}

/// The idempotency edge: a second call on the same profile writes `identityFallback`, logs, and notifies nothing.
#[test]
fn the_limited_notice_is_shown_once_per_game_and_logged_every_time() {
    let (cases, _) = family();
    let case = case_named(
        &cases,
        "notices--limited-notice-shown-once-per-game-logged-every-time",
    );
    let problems = replay_everywhere(case);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    let steps = case.steps();
    assert_eq!(steps[0].notifies().len(), 1);
    assert!(steps[1].notifies().is_empty());
    assert_eq!(steps[1].result()["logs"].as_array().map(Vec::len), Some(1));
}

/// A clean verdict logs nothing and notifies nothing, and a stale fallback flag is cleared by it.
#[test]
fn a_clean_verdict_logs_and_notifies_nothing_and_clears_a_stale_fallback() {
    let (cases, _) = family();
    for id in [
        "notices--limited-clean-verdict-notifies-nothing",
        "notices--limited-clean-verdict-clears-a-stale-identity-fallback",
    ] {
        let case = case_named(&cases, id);
        let problems = replay_everywhere(case);
        assert!(problems.is_empty(), "{}", problems.join("\n"));
        for step in case.steps() {
            assert!(step.notifies().is_empty());
        }
    }
}

/// Every recorded limited-notice case replays. (Task 2 widens this to the whole family.)
#[test]
fn every_limited_case_replays_through_the_rust_notice() {
    let (cases, manifest) = family();
    let mut replayed = 0;
    let mut problems = Vec::new();
    for case in cases
        .iter()
        .filter(|c| c.steps().iter().all(|s| s.op() == "limited"))
    {
        replayed += 1;
        problems.extend(replay_everywhere(case));
    }
    assert!(
        problems.is_empty(),
        "{} problem(s):\n{}",
        problems.len(),
        problems.join("\n")
    );
    assert!(replayed >= 7, "replayed {replayed} limited cases");
    report(FAMILY, replayed, manifest.floor);
}
