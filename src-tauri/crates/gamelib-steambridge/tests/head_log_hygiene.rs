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
    for case in &cases {
        let _ = records();
        let (mut lines, planted) = replay(case, &runtime);
        lines.extend(records());
        captured += lines.len();
        saw_app_id |= lines.iter().any(|l| l.contains("206060"));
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
    assert!(leaks.is_empty(), "{}", leaks.join("\n"));
}
