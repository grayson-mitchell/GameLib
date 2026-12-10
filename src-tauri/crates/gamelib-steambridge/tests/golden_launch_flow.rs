//! The launch_flow family (96.2-07) replayed through the Rust launch op (`session::launch`), held to the TypeScript
//! goldens `steamBridgeLaunchFlow.oracle.test.ts` recorded from `gameBridgeLaunch.ts` and `gameBridgeWineLaunch.ts`.
//!
//! **What a recorded step is, and what the Rust op owns of it.** A `launch` step records the whole TypeScript Play: the
//! head (resolve the exe, pick the engine, place the shim, the DRM and CEG checks) and the body the Rust op takes over
//! (the helper ensure and the cfg write now, the deadline arm, the shared-redist step and the wine spawn in 96.2-08).
//! Everything recorded before the op's first channel is the TypeScript head's: it stays TypeScript until 97, so the
//! replay drops those calls ([`op_start`]) and holds the op to the calls from its first channel on. The op's first
//! channel is the first of [`OP_CHANNELS`]; `steamlib_bridge_failed`, `steambridge_bottle_stop` and
//! `engine_selection_clear` are not in that set because the head makes them too (a failed shim, the end-with of the
//! bottle before the placement), and they count as the op's only after its first channel. A trailing
//! `engine_selection_clear` is the TypeScript gate's (`runBridgeLaunch`'s `finally` drops the engine selection of a
//! launch that did not start), recorded last in a refused step, and is dropped too.
//!
//! **The op's input is data** (D-06). [`launch_input_of`] builds it from the recorded leaf arguments and nothing else:
//! the ensure's and the placement's arguments, the placement's reply (the shim paths the head handed on), the cfg write's
//! recorded lines, the redist call's settings and the wine launch's command parts and start folder. It never reads the
//! step's `result.answer`. The built object is decoded through [`decode_launch_input`], so the replay exercises the
//! strict decode the wire arm uses.
//!
//! **How a step is held.** Each replayed step runs on a paused current-thread tokio runtime over [`DeadlineRig`]. Every
//! call across the TypeScript-to-Rust boundary (`steambridge_helper_ensure`, `steamlib_bridge_failed`) is asserted
//! against the step's next recorded `rust` entry (channel and arguments, in order) through [`Scripted`] and answered with
//! its recorded reply or rejection, the recorded `emits` are held to the frames the op sent, the op's answer to
//! `result.answer`, and nothing is left behind: no live session, no registrant, no `gamelib_bridge.cfg` anywhere under
//! the profile.
//!
//! Logs (`result.logs`) are not compared: every TypeScript line carries a TypeScript function name and the paths of the
//! files; the Rust names an appId and a status word and never a path (T-28-04). The cfg write's refusal text differs
//! for the same reason (the TypeScript embedded the exe or shim path in its error).
//!
//! Seam translations (not behaviour deltas):
//! - the ensure's recorded reply carries `<secret>`; the rig answers a ready one with a secret it mints, which the op
//!   hands to the cfg writer as it would the helper's own;
//! - the TypeScript called `markBridgeFailedThisSession` and `sendFrontendMessage`; the Rust op calls the
//!   `SessionLibrary::mark_failed` port (the recorded `steamlib_bridge_failed`) and the context's `Frontend`.
//!
//! Unix only: a recorded path is `/`-separated.
#![cfg(unix)]

mod common;
mod session_ports;

use std::fs;
use std::path::Path;
use std::time::Duration;

use common::{load_family, report, Case, FakeHome, Scripted, Step};
use gamelib_core::shutdown::Shutdown;
use gamelib_steambridge::session::launch::{decode_launch_input, launch};
use gamelib_steambridge::session::SessionCtx;
use serde_json::{json, Value};
use session_ports::{DeadlineRig, Timeline};

const FAMILY: &str = "launch_flow";

/// The channels only the Rust op makes (see the module docs): the first recorded one ends the TypeScript head.
const OP_CHANNELS: [&str; 9] = [
    "steambridge_helper_ensure",
    "engine_deadline_arm",
    "engine_deadline_cancel",
    "steambridge_redist_install",
    "engine_ledger_mark_running",
    "engine_ledger_mark_stopped",
    "steamlib_bridge_running",
    "steambridge_helper_stop",
    "engine_bottle_reap_survivors",
];

/// The gate's own clear of the engine selection, recorded last in a step whose launch did not start.
const GATE_CHANNEL: &str = "engine_selection_clear";

/// The title the fixture game carries (its `installdir`): the recordings name no other.
const FIXTURE_TITLE: &str = "Launch Fixture Game";

/// The cfg file's name: none may exist anywhere under the profile after a refusal.
const CFG_NAME: &str = "gamelib_bridge.cfg";

/// The floor the test itself carries: the recorder's own case floor (`LAUNCH_FLOW_FLOOR` in the oracle), so lowering
/// `MANIFEST.json` alone cannot weaken it.
const LAUNCH_FLOW_FLOOR: usize = 56;

/// The steps the family records.
const STEPS_TOTAL: usize = 88;

/// The cases the TypeScript head ended before the Rust op's first channel (a bridge not installed, an exe the head could
/// not resolve, a refused engine selection, a failed shim placement, a CEG title, the without-Steam fall-back). The op
/// never runs for them: each is asserted to hold no op channel and is counted, never replayed.
const HEAD_ONLY: &[&str] = &[
    "bridge-not-installed",
    "bridge-not-installed-exe-gone",
    "ceg-refused",
    "drm-arm-taken",
    "engine-selection-fails-bottle-busy",
    "engine-selection-fails-override-unavailable",
    "exe-not-resolved",
    "exe-not-resolved-when-the-resolver-rejects",
    "shim-error",
    "shim-not-built",
    "shim-not-built-win64-has-its-own-reason",
    "shim-reply-malformed-reads-as-error",
    "without-steam-needs-steam-falls-back",
];

/// How many cases the head ends (`HEAD_ONLY.len()`), written out so a case added to or dropped from the list on its own
/// fails the accounting.
const HEAD_ONLY_CASES: usize = 13;

/// The cases this file replays through the op: the refusals before the deadline arm.
const REPLAYED: &[&str] = &[
    "cfg-write-error-exe-outside-the-bottle",
    "cfg-write-error-shim-path-outside-the-bottle",
    "helper-ensure-rejects-ends-the-play-cleanly",
    "helper-not-ready-bridge-cause-marks-failed",
    "helper-not-ready-not-inited-marks-failed",
    "helper-not-ready-steam-cause-no-mark",
    "helper-not-ready-steam-not-signed-in-no-mark",
    "helper-other-session-playing-no-mark",
];

/// The plan that takes the launch to the wine spawn and replays these 19 cases.
const PLAN_08: &str = "96.2-08";
/// The plan that takes the session's exit reactions and replays these 16 cases.
const PLAN_09: &str = "96.2-09";

/// The cases that reach the deadline arm, each with the plan that replays it. A case in none of [`HEAD_ONLY`],
/// [`REPLAYED`] and this list fails the accounting; 96.2-08 and 96.2-09 move their cases out of it.
const PENDING: &[(&str, &str)] = &[
    ("tcp-bridge-launch-succeeds", PLAN_08),
    ("fallback-identity-launches-with-limited-notice", PLAN_08),
    ("offline-launch-uses-the-stored-target", PLAN_08),
    (
        "placed-with-verdict-persists-it-and-writes-its-interface-versions",
        PLAN_08,
    ),
    ("per-game-env-replaces-a-same-named-global-entry", PLAN_08),
    (
        "known-fix-env-and-launch-args-ride-the-wine-command",
        PLAN_08,
    ),
    ("known-fix-exe-override-replaces-the-exe", PLAN_08),
    ("known-fix-exe-override-that-is-missing-is-ignored", PLAN_08),
    ("known-fix-shim-feature-lines-ride-in-the-cfg", PLAN_08),
    ("overlay-unavailable-launches-without-it", PLAN_08),
    ("redist-step-settled", PLAN_08),
    ("redist-step-unsettled-launches-anyway", PLAN_08),
    ("redist-step-rejects-launches-anyway", PLAN_08),
    ("redist-step-offline-status-warns-and-launches", PLAN_08),
    ("redist-step-skipped-offline", PLAN_08),
    ("no-steam-api-direct-launch", PLAN_08),
    ("withheld-direct-launch", PLAN_08),
    ("without-steam-direct-launch", PLAN_08),
    ("deadline-fires-before-first-match", PLAN_08),
    ("game-starts-then-exits-on-its-own", PLAN_09),
    (
        "builtin-engine-launch-registers-then-clears-the-selection",
        PLAN_09,
    ),
    (
        "deadline-fires-after-the-wine-launch-before-first-match",
        PLAN_09,
    ),
    (
        "launcher-exit-after-the-game-matched-leaves-the-deadline-alone",
        PLAN_09,
    ),
    ("launcher-exits-before-any-match", PLAN_09),
    (
        "launcher-exits-cleanly-before-any-match-says-nothing",
        PLAN_09,
    ),
    (
        "launcher-killed-by-a-signal-before-any-match-counts-as-abnormal",
        PLAN_09,
    ),
    ("overlay-arm-hands-over-its-data", PLAN_09),
    ("wine-launch-rejects", PLAN_09),
    ("superseded-by-a-second-play", PLAN_09),
    ("headless-wineserver-gone-ends-the-session", PLAN_09),
    (
        "headless-server-gone-after-the-record-is-replaced-is-ignored",
        PLAN_09,
    ),
    ("without-steam-early-exit-reported", PLAN_09),
    (
        "without-steam-exits-before-any-match-reports-the-direct-notice-only",
        PLAN_09,
    ),
    ("without-steam-long-session-reports-nothing", PLAN_09),
    (
        "without-steam-wine-launch-rejects-does-not-poison-the-bridge",
        PLAN_09,
    ),
];

fn id_of(name: &str) -> String {
    format!("{FAMILY}--{name}")
}

fn channels_of(calls: &[Value]) -> Vec<String> {
    calls
        .iter()
        .map(|c| c["channel"].as_str().unwrap_or_default().to_string())
        .collect()
}

/// The index of the op's first recorded channel, `None` for a case the TypeScript head ended (head-only).
fn op_start(calls: &[Value]) -> Option<usize> {
    channels_of(calls)
        .iter()
        .position(|c| OP_CHANNELS.contains(&c.as_str()))
}

/// How many trailing recorded calls are the TypeScript gate's.
fn gate_tail(calls: &[Value]) -> usize {
    usize::from(channels_of(calls).last().map(String::as_str) == Some(GATE_CHANNEL))
}

fn first_call<'a>(calls: &'a [Value], channel: &str) -> Option<&'a Value> {
    calls.iter().find(|c| c["channel"] == json!(channel))
}

/// `<dir>`'s parent as a string: the start folder of a launch whose recording holds no wine launch.
fn parent_of(path: &str) -> String {
    Path::new(path)
        .parent()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// The op's input as the TypeScript head handed it to its leaves, recorded (D-06), `<HOME>` expanded. Built from leaf
/// arguments only, never from `result.answer`; see the module docs.
fn launch_input_of(step: &Step, home: &FakeHome) -> Value {
    let calls = step.rust();
    let result = step.result();
    let ensure = first_call(&calls, "steambridge_helper_ensure");
    let place = first_call(&calls, "steambridge_place_shim");
    let prepare = first_call(&calls, "engine_bottle_prepare");
    let redist = first_call(&calls, "steambridge_redist_install");
    let stop = first_call(&calls, "steambridge_bottle_stop");
    let wine = result["wineLaunches"].get(0);

    let app_id = ensure
        .map(|c| c["args"][0]["appId"].clone())
        .unwrap_or_else(|| step.input()["appId"].clone());
    let offline = ensure
        .map(|c| c["args"][0]["offline"].clone())
        .unwrap_or_else(|| step.input()["offline"].clone());
    let exe_path = place
        .map(|c| c["args"][0]["gameExePath"].clone())
        .or_else(|| {
            first_call(&calls, "steambridge_resolve_launch_exe").map(|c| c["reply"]["exe"].clone())
        })
        .unwrap_or(Value::Null);
    let install_root = place
        .and_then(|c| c["args"][0].get("gameInstallRoot").cloned())
        .unwrap_or(Value::Null);

    // The cfg write's recorded lines carry the known fix and the interface versions the head handed it.
    let cfg_lines: Vec<String> = result["cfg"]
        .get(0)
        .and_then(|c| c["lines"].as_array())
        .map(|lines| {
            lines
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let fix_lines: Vec<&String> = cfg_lines.iter().filter(|l| l.starts_with("fix.")).collect();
    let interface_versions: Vec<Value> = cfg_lines
        .iter()
        .filter_map(|l| l.strip_prefix("iface."))
        .filter_map(|rest| rest.split_once('='))
        .map(|(family, version)| json!({ "family": family, "version": version }))
        .collect();
    // The shim paths are what the placement answered the head, and the head hands them to the cfg write.
    let shim_paths: Vec<Value> = place
        .map(|c| {
            let reply = &c["reply"];
            match reply["shimPaths"].as_array() {
                Some(paths) => paths.clone(),
                None => reply.get("shimPath").cloned().into_iter().collect(),
            }
        })
        .unwrap_or_default();
    let helper = ensure.map(|_| {
        json!({
            "shimPaths": shim_paths,
            "fixLines": fix_lines,
            "interfaceVersions": interface_versions,
        })
    });

    let settings = redist
        .map(|c| c["args"][0]["bottleSettings"].clone())
        .or_else(|| prepare.map(|c| c["args"][0]["crossoverSettings"].clone()))
        .unwrap_or(Value::Null);
    let command_parts = wine
        .map(|w| w["commandParts"].clone())
        .unwrap_or_else(|| json!([exe_path]));
    let start_folder = wine
        .map(|w| w["startFolder"].clone())
        .unwrap_or_else(|| match install_root.as_str() {
            Some(root) => json!(root),
            None => json!(parent_of(exe_path.as_str().unwrap_or_default())),
        });
    let facts = stop
        .map(|c| c["args"][0]["facts"].clone())
        .unwrap_or_else(|| json!({}));

    home.expand(&json!({
        "appId": app_id,
        "offline": offline,
        "title": FIXTURE_TITLE,
        "exePath": exe_path,
        "installRoot": install_root,
        "helper": helper,
        "settings": settings,
        "redistSettings": settings,
        "commandParts": command_parts,
        "startFolder": start_folder,
        "facts": facts,
        "arms": { "withoutSteam": step.input()["opts"]["withoutSteam"].is_object(), "drm": false, "overlay": false },
        "wineLog": null,
        "overlayShimLines": [],
    }))
}

/// Every `gamelib_bridge.cfg` under `dir`.
fn cfg_files_under(dir: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return found;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            found.extend(cfg_files_under(&path));
        } else if path.file_name().and_then(|n| n.to_str()) == Some(CFG_NAME) {
            found.push(path.to_string_lossy().into_owned());
        }
    }
    found
}

/// What one replayed step observed.
struct Replayed {
    /// The channels of the recorded calls dropped as the TypeScript head's, and as the gate's.
    head: Vec<String>,
    gate: Vec<String>,
    problems: Vec<String>,
}

/// Replays one case's one `launch` step through the Rust op on a paused current-thread runtime.
fn replay_case(case: &Case) -> Replayed {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .start_paused(true)
        .build()
        .expect("build the paused runtime");
    runtime.block_on(async {
        let steps = case.steps();
        let mut problems = Vec::new();
        if steps.len() != 1 || steps[0].op() != "launch" {
            problems.push("a replayed case is one `launch` step".to_string());
            return Replayed {
                head: Vec::new(),
                gate: Vec::new(),
                problems,
            };
        }
        let step = &steps[0];
        let home = FakeHome::for_case(case);
        let scripted = Scripted::new(case, &home);
        let rig = DeadlineRig::new(Timeline::new(), scripted.clone(), FIXTURE_TITLE);
        let ctx = SessionCtx::new(Shutdown::new())
            .with_platform(case.platform())
            .with_frontend(scripted.clone())
            .with_deadline(rig.clone())
            .with_bottle(rig.clone())
            .with_helper(rig.clone())
            .with_library(rig.clone())
            .with_dialogs(rig.clone())
            .with_user_home(home.path().to_path_buf())
            .with_task_handle(tokio::runtime::Handle::current());

        let calls = step.rust();
        let Some(start) = op_start(&calls) else {
            problems.push("the step holds no op channel: it is a head-only case".to_string());
            return Replayed {
                head: Vec::new(),
                gate: Vec::new(),
                problems,
            };
        };
        scripted.begin(step);
        let (head, gate) = scripted.trim_recorded(start, gate_tail(&calls));

        let input = launch_input_of(step, &home);
        let input = match decode_launch_input(&[input]) {
            Ok(input) => input,
            Err(word) => {
                problems.push(format!("the op's input did not decode: {word}"));
                return Replayed {
                    head,
                    gate,
                    problems,
                };
            }
        };
        let answer = launch(&ctx, input).await;

        if Some(answer.started) != step.result()["answer"].as_bool() {
            problems.push(format!(
                "answer: recorded {}, the Rust answered started={}",
                step.result()["answer"],
                answer.started
            ));
        }
        if answer.helper.is_some() {
            problems.push("a refused launch names no ready helper".to_string());
        }
        if let Err(found) = scripted.finish() {
            problems.extend(found);
        }
        let live = ctx.registry.live_app_ids();
        if !live.is_empty() {
            problems.push(format!("sessions left registered: {live:?}"));
        }
        let holding = ctx.shutdown.drain(Duration::ZERO);
        if !holding.is_empty() {
            problems.push(format!("registrants left held: {holding:?}"));
        }
        let cfgs = cfg_files_under(home.path());
        if !cfgs.is_empty() {
            problems.push(format!("a cfg file was written: {} file(s)", cfgs.len()));
        }
        Replayed {
            head,
            gate,
            problems,
        }
    })
}

/// The recorded family, checked against its manifest and the test's own floor.
fn family() -> Vec<Case> {
    let (cases, manifest) = load_family(FAMILY).expect("the launch_flow family loads");
    assert!(
        cases.len() >= LAUNCH_FLOW_FLOOR && manifest.floor >= LAUNCH_FLOW_FLOOR,
        "{} cases, manifest floor {}, the test's floor is {LAUNCH_FLOW_FLOOR}",
        cases.len(),
        manifest.floor
    );
    assert_eq!(cases.len(), manifest.count, "the manifest counts the cases");
    cases
}

fn case_named<'a>(cases: &'a [Case], name: &str) -> &'a Case {
    let id = id_of(name);
    cases
        .iter()
        .find(|c| c.id == id)
        .unwrap_or_else(|| panic!("`{name}` is not a recorded case"))
}

#[test]
fn every_recorded_case_is_head_only_replayed_or_pending_and_the_head_cases_hold_no_op_channel() {
    let cases = family();
    let named = |names: &[&str]| -> Vec<String> { names.iter().map(|n| id_of(n)).collect() };
    let head: Vec<String> = named(HEAD_ONLY);
    let replayed: Vec<String> = named(REPLAYED);
    let pending: Vec<String> = PENDING.iter().map(|(n, _)| id_of(n)).collect();

    assert_eq!(
        HEAD_ONLY.len(),
        HEAD_ONLY_CASES,
        "HEAD_ONLY_CASES counts HEAD_ONLY"
    );
    assert_eq!(REPLAYED.len(), 8);
    assert_eq!(pending.len(), 35);
    assert_eq!(
        PENDING.iter().filter(|(_, plan)| *plan == PLAN_08).count(),
        19
    );
    assert_eq!(
        PENDING.iter().filter(|(_, plan)| *plan == PLAN_09).count(),
        16
    );

    let mut all: Vec<&String> = head.iter().chain(&replayed).chain(&pending).collect();
    all.sort();
    let before = all.len();
    all.dedup();
    assert_eq!(all.len(), before, "a case is in two of the three sets");
    let recorded: Vec<String> = cases.iter().map(|c| c.id.clone()).collect();
    for id in &all {
        assert!(recorded.contains(id), "{id} is listed but not recorded");
    }
    for id in &recorded {
        assert!(
            all.contains(&id),
            "{id} is recorded but is in none of HEAD_ONLY, REPLAYED and PENDING"
        );
    }

    // The head-only cases hold no op-owned channel; every other case holds one, and a replayed case's first is the ensure.
    for name in HEAD_ONLY {
        for step in case_named(&cases, name).steps() {
            assert_eq!(
                op_start(&step.rust()),
                None,
                "{name} is head-only but records an op channel"
            );
        }
    }
    for name in REPLAYED {
        let calls = case_named(&cases, name).steps()[0].rust();
        let start = op_start(&calls).unwrap_or_else(|| panic!("{name} records no op channel"));
        assert_eq!(
            channels_of(&calls)[start],
            "steambridge_helper_ensure",
            "{name}'s first op channel is the helper ensure"
        );
    }
    for (name, _) in PENDING {
        assert!(
            op_start(&case_named(&cases, name).steps()[0].rust()).is_some(),
            "{name} is pending but records no op channel"
        );
    }

    // The steps: every recorded one is accounted as head-only, replayed or pending.
    let steps_of = |names: &mut dyn Iterator<Item = &str>| -> usize {
        names.map(|n| case_named(&cases, n).steps().len()).sum()
    };
    let head_steps = steps_of(&mut HEAD_ONLY.iter().copied());
    let replayed_steps = steps_of(&mut REPLAYED.iter().copied());
    let pending_steps = steps_of(&mut PENDING.iter().map(|(n, _)| *n));
    assert_eq!(head_steps, 13, "each head-only case is one step");
    assert_eq!(replayed_steps, 8, "each replayed case is one step");
    assert_eq!(head_steps + replayed_steps + pending_steps, STEPS_TOTAL);
    assert_eq!(
        cases.iter().map(|c| c.steps().len()).sum::<usize>(),
        STEPS_TOTAL,
        "the family holds {STEPS_TOTAL} steps"
    );
}

#[test]
fn the_refusal_cases_replay_through_the_op_exactly_as_recorded() {
    let cases = family();
    let mut failures = Vec::new();
    let mut steps_replayed = 0;
    for name in REPLAYED {
        let case = case_named(&cases, name);
        let replayed = replay_case(case);
        steps_replayed += case.steps().len();
        for problem in replayed.problems {
            failures.push(format!("{}: {problem}", case.id));
        }
        // The gate's trailing selection clear, when recorded, is the TypeScript's and not the op's.
        assert!(
            replayed.gate.iter().all(|c| c == GATE_CHANNEL),
            "{name}: the gate dropped {:?}",
            replayed.gate
        );
    }
    assert!(failures.is_empty(), "{failures:#?}");
    assert_eq!(steps_replayed, 8);
    report(FAMILY, REPLAYED.len(), 8);
    // How the family is accounted, past libtest's capture.
    common::print_line(&format!(
        "launch_flow accounted: head-only {HEAD_ONLY_CASES} replayed {} pending {} of {}",
        REPLAYED.len(),
        PENDING.len(),
        cases.len()
    ));
}

#[test]
fn the_head_calls_dropped_are_the_typescripts_and_the_tracer_makes_the_ensure_then_the_mark() {
    let cases = family();
    let replayed = replay_case(case_named(
        &cases,
        "helper-not-ready-bridge-cause-marks-failed",
    ));
    assert!(replayed.problems.is_empty(), "{:#?}", replayed.problems);
    assert_eq!(
        replayed.head,
        [
            "steambridge_resolve_launch_exe",
            "scan_contained_real",
            "scan_steamstub_section",
            "engine_decide_launch",
            "engine_bottle_prepare",
            "engine_state_record_decision",
            "steambridge_bottle_stop",
            "steambridge_place_shim",
        ]
    );
    assert!(replayed.gate.is_empty());
}

/// `case` with `edit` applied to its recorded value: a tampered recording.
fn tampered(case: &Case, edit: impl FnOnce(&mut Value)) -> Case {
    let mut tampered = case.clone();
    edit(&mut tampered.value);
    tampered
}

#[test]
fn a_tampered_recording_fails_the_replay_naming_what_differs() {
    let cases = family();
    let bridge = case_named(&cases, "helper-not-ready-bridge-cause-marks-failed");
    let steam = case_named(&cases, "helper-not-ready-steam-cause-no-mark");
    let rejected = case_named(&cases, "helper-ensure-rejects-ends-the-play-cleanly");
    let cfg = case_named(&cases, "cfg-write-error-exe-outside-the-bottle");

    // The frame the renderer gets.
    let flipped = tampered(bridge, |v| {
        v["steps"][0]["emits"][0]["args"][0]["fallbackAvailable"] = json!(false)
    });
    let found = replay_case(&flipped).problems;
    assert!(found.iter().any(|p| p.starts_with("emits:")), "{found:?}");

    // The mark: the recording says a Steam-state cause marked the app failed, the op marks nothing for it.
    let marked = tampered(steam, |v| {
        let calls = v["steps"][0]["rust"].as_array_mut().unwrap();
        calls.push(json!({
            "channel": "steamlib_bridge_failed",
            "args": [{ "appId": "206060", "op": "mark" }],
            "reply": { "bridgeFailed": true }
        }));
    });
    let found = replay_case(&marked).problems;
    assert!(
        found
            .iter()
            .any(|p| p.contains("steamlib_bridge_failed") && p.contains("never made")),
        "{found:?}"
    );

    // The other way: the recording holds no mark, the op makes one.
    let unmarked = tampered(bridge, |v| {
        v["steps"][0]["rust"].as_array_mut().unwrap().pop();
    });
    let found = replay_case(&unmarked).problems;
    assert!(
        found.iter().any(|p| p.contains("steamlib_bridge_failed")),
        "{found:?}"
    );

    // The answer.
    let started = tampered(rejected, |v| {
        v["steps"][0]["result"]["answer"] = json!(true)
    });
    let found = replay_case(&started).problems;
    assert!(found.iter().any(|p| p.starts_with("answer:")), "{found:?}");

    // A frame the op must not send: the recording of a rejected ensure holds one.
    let framed = tampered(rejected, |v| {
        v["steps"][0]["emits"] = json!([{
            "channel": "steamBridgeSetupRequired",
            "args": [{ "appName": "206060", "reason": "unreachable", "fallbackAvailable": true }]
        }])
    });
    let found = replay_case(&framed).problems;
    assert!(found.iter().any(|p| p.starts_with("emits:")), "{found:?}");

    // The ensure's reply: a helper that answers ready makes the op write the cfg and go on, where the recording refused.
    let ready = tampered(bridge, |v| {
        let calls = v["steps"][0]["rust"].as_array_mut().unwrap();
        let ensure = calls
            .iter_mut()
            .find(|c| c["channel"] == json!("steambridge_helper_ensure"))
            .unwrap();
        ensure["reply"] =
            json!({ "status": "ready", "ready": true, "port": 40123, "secret": "<secret>" });
    });
    let found = replay_case(&ready).problems;
    assert!(
        found
            .iter()
            .any(|p| p.contains("steamlib_bridge_failed") && p.contains("never made")),
        "{found:?}"
    );
    assert!(found.iter().any(|p| p.starts_with("emits:")), "{found:?}");

    // A cfg refusal answers a started game: caught by the answer, and no cfg is written either way.
    let started = tampered(cfg, |v| v["steps"][0]["result"]["answer"] = json!(true));
    let found = replay_case(&started).problems;
    assert!(found.iter().any(|p| p.starts_with("answer:")), "{found:?}");
}

#[test]
fn a_trailing_selection_clear_is_the_gates_and_not_the_ops() {
    let cases = family();
    let case = tampered(
        case_named(&cases, "helper-not-ready-bridge-cause-marks-failed"),
        |v| {
            v["steps"][0]["rust"].as_array_mut().unwrap().push(json!({
                "channel": GATE_CHANNEL,
                "args": [{ "key": "206060" }],
                "reply": true
            }));
        },
    );
    let replayed = replay_case(&case);
    assert!(replayed.problems.is_empty(), "{:#?}", replayed.problems);
    assert_eq!(replayed.gate, [GATE_CHANNEL]);
}
