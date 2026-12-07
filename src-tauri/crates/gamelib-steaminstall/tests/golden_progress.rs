//! Replays `golden/progress` (90.1-06, recorded from the TypeScript `createProgressBridge`) against
//! `progress.rs`.
//!
//! Step 0 of a case (`createProgressBridge`) carries the bridge config `{ appName, runner, opts }`.
//! Every later step (`onEvent`) feeds one `JobEvent` as the depot job sent it, at its `atMs` on the
//! scripted clock, and compares the renderer emits, the bus events and the log line the TS wrote. Each
//! case also asserts that its bus count equals its `progressUpdate` count, with equal payloads: the
//! frame that keeps the TS stall watchdog alive (Pitfall 1).

mod common;

use common::*;

use gamelib_depot::JobEvent;
use gamelib_steaminstall::progress::{
    log_line, progress_bus_event, LogLevel, ProgressMapper, ProgressOpts, PROGRESS_CHANNEL,
};
use serde_json::{json, Value};

/// What one case did, for the bus-count check.
#[derive(Default)]
struct Counts {
    progress_emits: usize,
    bus_events: usize,
}

fn level_word(level: LogLevel) -> &'static str {
    match level {
        LogLevel::Info => "info",
        LogLevel::Warning => "warning",
    }
}

/// The step's logs as the TS logger recorded them: `{ level, prefix, text }`.
fn logs_of(event: &JobEvent) -> Value {
    match log_line(&event.body) {
        Some((level, text)) => {
            json!([{ "level": level_word(level), "prefix": "Steam", "text": text }])
        }
        None => json!([]),
    }
}

/// Replays one case; every problem names the case and the step.
fn replay(case: &Case, counts: &mut Counts) -> Vec<String> {
    let home = FakeHome::for_case(case);
    let scripted = Scripted::new(case, &home);
    let steps = case.steps();
    let mut problems = Vec::new();
    let Some(first) = steps.first() else {
        return vec![format!("{}: no steps", case.id)];
    };
    if first.op() != "createProgressBridge" {
        return vec![format!(
            "{} step 0: expected createProgressBridge, found {}",
            case.id,
            first.op()
        )];
    }
    let config = first.input();
    let opts: ProgressOpts = match serde_json::from_value(config["opts"].clone()) {
        Ok(opts) => opts,
        Err(e) => return vec![format!("{} step 0: opts: {e}", case.id)],
    };
    let app_name = config["appName"].as_str().unwrap_or_default().to_string();
    let mut mapper = ProgressMapper::new(
        app_name.clone(),
        config["runner"].as_str().unwrap_or("steam"),
        opts,
        scripted.clone(),
        scripted.clone(),
    );
    let bus_event = progress_bus_event(&app_name);

    for (index, step) in steps.iter().enumerate().skip(1) {
        let at = format!("{} step {index} ({})", case.id, step.op());
        if step.op() != "onEvent" {
            problems.push(format!("{at}: an op this replay does not know"));
            continue;
        }
        if !step.rust().is_empty() {
            problems.push(format!("{at}: recorded a Rust call; the mapper makes none"));
        }
        let event: JobEvent = match serde_json::from_value(step.input().clone()) {
            Ok(event) => event,
            Err(e) => {
                problems.push(format!("{at}: the input is not a JobEvent: {e}"));
                continue;
            }
        };
        scripted.begin(step);
        mapper.on_event(&event);
        if let Err(found) = scripted.finish() {
            problems.extend(found.into_iter().map(|p| format!("{at}: {p}")));
        }
        let logs = logs_of(&event);
        if logs != step.result()["logs"] {
            problems.push(format!(
                "{at}: logs: recorded {}, the Rust logged {logs}",
                step.result()["logs"]
            ));
        }
        // Pitfall 1: one bus frame per progressUpdate, the same payload, in the recording too.
        let emits: Vec<Value> = step
            .emits()
            .into_iter()
            .filter(|e| e["channel"] == PROGRESS_CHANNEL)
            .map(|e| e["args"][0].clone())
            .collect();
        let bus: Vec<Value> = step.bus();
        for b in &bus {
            if b["event"] != bus_event.as_str() {
                problems.push(format!("{at}: a bus event other than {bus_event}: {b}"));
            }
        }
        let payloads: Vec<Value> = bus.iter().map(|b| b["payload"].clone()).collect();
        if payloads != emits {
            problems.push(format!(
                "{at}: the bus payloads differ from the progressUpdate payloads"
            ));
        }
        counts.progress_emits += emits.len();
        counts.bus_events += bus.len();
    }
    problems
}

#[test]
fn the_install_sequence_tracer_case_emits_what_the_typescript_emitted() {
    let (cases, _) = load_family("progress").expect("golden/progress loads");
    let case = cases
        .iter()
        .find(|c| c.id == "progress--install-sequence")
        .expect("the tracer case is recorded");
    let mut counts = Counts::default();
    let problems = replay(case, &mut counts);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    assert!(counts.progress_emits > 0, "the tracer case sends progress");
    assert_eq!(
        counts.bus_events, counts.progress_emits,
        "one bus frame per progressUpdate"
    );
}

#[test]
fn every_progress_case_emits_what_the_typescript_emitted() {
    let (cases, manifest) = load_family("progress").expect("golden/progress loads");
    let mut problems = Vec::new();
    let mut compared = 0;
    for case in &cases {
        assert_eq!(case.family(), "progress");
        let mut counts = Counts::default();
        problems.extend(replay(case, &mut counts));
        if counts.bus_events != counts.progress_emits {
            problems.push(format!(
                "{}: {} bus frames for {} progressUpdate emits",
                case.id, counts.bus_events, counts.progress_emits
            ));
        }
        compared += 1;
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    assert_eq!(compared, manifest.count, "every manifest case ran");
    assert!(compared >= manifest.floor, "the family is above its floor");
    report("progress", compared, manifest.floor);
}
