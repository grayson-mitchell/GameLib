//! Replays every `golden/connectivity` case against `Monitor` (98-04).
//!
//! The goldens are recorded from the real `createOnlineMonitor` by `src/backend/testUtils/onlineMonitorOracle`. A step's
//! `input` becomes one machine event; the effects that come back are held to the step's recorded publishes, status
//! changes, log lines, round and fresh-check counts and countdown state, byte for byte. A case named in `deltas.json` is a
//! deliberate Rust difference: it is not replayed, and the replay checks that the difference holds instead.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use gamelib_app::connectivity::{
    ConnectivityStatus, Effect, Event, LogLevel, Monitor, ProbeFailure, PROBE_URLS, SOURCE_RENDERER,
};
use serde_json::{json, Value};

/// The fewest cases the family may hold. The replay fails below it, and so does the manifest's floor, so deleting goldens
/// (or lowering the JSON alone) cannot turn the replay vacuous. Raise it with the case table.
const CASE_FLOOR: usize = 22;

fn family_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/golden/connectivity")
}

fn read_json(path: &PathBuf) -> Value {
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

/// Every committed case sorted by id, the manifest, and the deltas (case id to reason; empty when there is no file).
fn load_family() -> (Vec<(String, Value)>, Value, HashMap<String, String>) {
    let dir = family_dir();
    let manifest = read_json(&dir.join("MANIFEST.json"));
    let mut cases = Vec::new();
    for entry in fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if name == "MANIFEST.json" || name == "deltas.json" || !name.ends_with(".json") {
            continue;
        }
        cases.push((name.trim_end_matches(".json").to_string(), read_json(&path)));
    }
    cases.sort_by(|a, b| a.0.cmp(&b.0));
    let deltas_path = dir.join("deltas.json");
    let deltas = if deltas_path.exists() {
        serde_json::from_value(read_json(&deltas_path)).unwrap()
    } else {
        HashMap::new()
    };
    (cases, manifest, deltas)
}

fn status_of(name: &str) -> ConnectivityStatus {
    serde_json::from_value(json!(name)).unwrap_or_else(|_| panic!("unknown status {name}"))
}

/// The host a probe URL names, as the TS `new URL(url).host` reads it.
fn host_of(url: &str) -> &str {
    url.trim_start_matches("https://").trim_end_matches('/')
}

fn text(value: &Value, key: &str) -> String {
    value[key]
        .as_str()
        .unwrap_or_else(|| panic!("input {value} has no string {key}"))
        .to_string()
}

fn number(value: &Value, key: &str) -> u64 {
    value[key]
        .as_u64()
        .unwrap_or_else(|| panic!("input {value} has no number {key}"))
}

/// What the replay observed of one step, in the golden's own shape.
struct Observed {
    publishes: Vec<Value>,
    status_changes: Vec<Value>,
    logs: Vec<Value>,
    started: u64,
    aborted: u64,
    fresh_checks: u64,
}

fn replay_case(id: &str, golden: &Value) {
    let epoch = golden["epoch"].as_str().unwrap().to_string();
    let mut monitor = Monitor::new(epoch);
    let mut pending_retry: Option<u64> = None;
    let mut rounds_started: u64 = 0;

    for (n, step) in golden["steps"].as_array().unwrap().iter().enumerate() {
        let at = format!("{id} step {n}");
        let input = &step["input"];
        let kind = input["kind"].as_str().unwrap();
        let event = match kind {
            "start" => Some(Event::Start),
            "get-status" => None,
            "renderer-status" => Some(Event::SetStatus {
                status: status_of(input["status"].as_str().unwrap()),
                source: Some(SOURCE_RENDERER.to_string()),
            }),
            "renderer-online" => Some(Event::SetStatus {
                status: ConnectivityStatus::Online,
                source: Some(SOURCE_RENDERER.to_string()),
            }),
            // The machine has no recheck event: nothing in the shell reports one. A step the TS answered with
            // nothing still replays; the case where the TS acted on it is a delta.
            "recheck" => None,
            "probe-answered" => Some(Event::RoundAnswered {
                round: number(input, "round"),
                host: text(input, "host"),
                status_code: number(input, "statusCode") as u16,
                elapsed_ms: number(input, "elapsedMs"),
            }),
            "probe-failed" => {
                let failures: Vec<ProbeFailure> = input["failures"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|f| ProbeFailure {
                        host: text(f, "host"),
                        reason: text(f, "reason"),
                        elapsed_ms: number(f, "elapsedMs"),
                    })
                    .collect();
                let hosts: Vec<&str> = failures.iter().map(|f| f.host.as_str()).collect();
                let expected: Vec<&str> = PROBE_URLS.iter().map(|u| host_of(u)).collect();
                assert_eq!(hosts, expected, "{at}: failures are in PROBE_URLS order");
                Some(Event::RoundFailed {
                    round: number(input, "round"),
                    failures,
                })
            }
            "retry-tick" => Some(Event::RetryTick {
                timer: pending_retry.take().unwrap_or_else(|| {
                    panic!("{at}: a retry-tick with no countdown timer pending")
                }),
            }),
            "watch-tick" => Some(Event::WatchTick),
            "fresh-check-done" => Some(Event::FreshCheckDone {
                offline: input["offline"].as_bool().unwrap(),
            }),
            "fresh-check-failed" => Some(Event::FreshCheckFailed {
                error: text(input, "error"),
            }),
            other => panic!("{at}: unknown input kind {other}"),
        };

        let effects = match event {
            Some(event) => monitor.handle(event),
            None => Vec::new(),
        };

        let mut seen = Observed {
            publishes: Vec::new(),
            status_changes: Vec::new(),
            logs: Vec::new(),
            started: 0,
            aborted: 0,
            fresh_checks: 0,
        };
        for effect in effects {
            match effect {
                Effect::Publish(push) => seen.publishes.push(serde_json::to_value(push).unwrap()),
                Effect::StatusChanged(status) => seen.status_changes.push(json!(status.as_str())),
                Effect::Log { level, line } => seen.logs.push(json!({
                    "level": match level {
                        LogLevel::Info => "info",
                        LogLevel::Error => "error",
                    },
                    "line": line,
                })),
                Effect::StartRound { round } => {
                    rounds_started += 1;
                    assert_eq!(
                        round, rounds_started,
                        "{at}: rounds are numbered in start order"
                    );
                    seen.started += 1;
                }
                Effect::CancelRound { .. } => seen.aborted += 1,
                Effect::ScheduleRetryTick { timer, after_ms } => {
                    assert_eq!(after_ms, 1000, "{at}: the countdown ticks every second");
                    assert!(
                        pending_retry.is_none(),
                        "{at}: one countdown timer at a time"
                    );
                    pending_retry = Some(timer);
                }
                Effect::CancelRetryTick { timer } => {
                    assert_eq!(
                        pending_retry,
                        Some(timer),
                        "{at}: cancels the pending timer"
                    );
                    pending_retry = None;
                }
                Effect::StartFreshCheck => seen.fresh_checks += 1,
            }
        }

        assert_eq!(json!(seen.publishes), step["publishes"], "{at}: publishes");
        assert_eq!(
            json!(seen.status_changes),
            step["statusChanges"],
            "{at}: statusChanges"
        );
        assert_eq!(json!(seen.logs), step["logs"], "{at}: logs");
        assert_eq!(
            seen.started,
            step["rounds"]["started"].as_u64().unwrap(),
            "{at}: rounds started"
        );
        assert_eq!(
            seen.aborted,
            step["rounds"]["aborted"].as_u64().unwrap(),
            "{at}: rounds aborted"
        );
        assert_eq!(
            seen.fresh_checks,
            step["freshChecksStarted"].as_u64().unwrap(),
            "{at}: fresh checks started"
        );
        assert_eq!(
            pending_retry.is_some(),
            step["retryTimerPending"].as_bool().unwrap(),
            "{at}: countdown pending"
        );
        let reply = if kind == "get-status" {
            serde_json::to_value(monitor.snapshot()).unwrap()
        } else {
            Value::Null
        };
        assert_eq!(reply, step["reply"], "{at}: get-connectivity-status reply");
    }
}

/// The deliberate differences. A delta case is not replayed; this keeps each difference true, so none can go stale.
fn check_delta_case(id: &str, golden: &Value) {
    let steps = golden["steps"].as_array().unwrap();
    match id {
        // The TS stored any string the renderer sent as the status, and the Rust enum refuses a name outside the three.
        "renderer-unknown-status-string" => {
            let unknown: Vec<&str> = steps
                .iter()
                .filter(|step| step["input"]["kind"] == "renderer-status")
                .filter_map(|step| step["input"]["status"].as_str())
                .filter(|name| serde_json::from_value::<ConnectivityStatus>(json!(name)).is_err())
                .collect();
            assert!(
                !unknown.is_empty(),
                "{id}: a delta case sends the renderer a status outside the closed enum"
            );
        }
        // The TS `recheckConnectivity` moved an `online` status to `check-online`; the machine has no such event.
        "recheck-while-online-moves-to-check-online" => {
            assert!(
                steps.iter().any(|step| step["input"]["kind"] == "recheck"
                    && step["statusChanges"] == json!(["check-online"])),
                "{id}: a delta case records a recheck that moved the status"
            );
        }
        other => panic!("{other}: a delta with no check"),
    }
}

#[test]
fn every_connectivity_golden_replays() {
    let (cases, manifest, deltas) = load_family();
    let floor = manifest["floor"].as_u64().unwrap() as usize;
    assert!(
        floor >= CASE_FLOOR,
        "MANIFEST floor {floor} is below the replay's CASE_FLOOR {CASE_FLOOR}"
    );
    assert_eq!(
        manifest["count"].as_u64().unwrap() as usize,
        cases.len(),
        "MANIFEST count is not the number of committed cases"
    );
    let mut compared = 0;
    for (id, golden) in &cases {
        if let Some(reason) = deltas.get(id) {
            assert!(!reason.trim().is_empty(), "{id}: a delta names its reason");
            check_delta_case(id, golden);
            continue;
        }
        replay_case(id, golden);
        compared += 1;
    }
    println!(
        "connectivity compared {compared} of {} cases ({} deltas) floor {floor}",
        cases.len(),
        deltas.len()
    );
    assert!(
        cases.len() >= CASE_FLOOR && cases.len() >= floor,
        "found {} cases, below the floor of {} (CASE_FLOOR {CASE_FLOOR})",
        cases.len(),
        floor
    );
    assert!(compared >= 1, "no case was replayed");
}
