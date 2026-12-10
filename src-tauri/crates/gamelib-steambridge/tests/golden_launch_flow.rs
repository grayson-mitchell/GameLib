//! The launch_flow family (96.2-07, 96.2-08) replayed through the Rust launch op (`session::launch`), held to the
//! TypeScript goldens `steamBridgeLaunchFlow.oracle.test.ts` recorded from `gameBridgeLaunch.ts` and
//! `gameBridgeWineLaunch.ts`.
//!
//! **What a recorded step is, and what the Rust op owns of it.** A `launch` step records the whole TypeScript Play: the
//! head (resolve the exe, pick the engine, place the shim, the DRM and CEG checks) and the body the Rust op takes over
//! (the helper ensure and the cfg write, the deadline arm, the shared-redist step, the ledger mark, the monitor start and
//! the wine spawn). The op's answer comes right after the spawn: the replay's wine child never exits, so a replay that
//! passes has shown the op does not wait for the game.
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
//! `result.answer`, and a launch that did not start leaves nothing behind: no live session, no registrant, no
//! `gamelib_bridge.cfg` anywhere under the profile. A launch that started is held to the recorded `wineLaunches` (the
//! spawn spec: command parts, start folder, `wait`, `protonVerb`, the prefix check, the settings the head produced and
//! whether an output sink rides along) and `monitorStarts` (the monitor's command prefixes are derived from the recorded
//! bottle directory and install path, and it was started with a server watch), with its session `Starting`, its launch
//! record held and its deadline armed; the spawn itself saw the monitor attached and the record held (51-23).
//!
//! Logs (`result.logs`) are not compared: every TypeScript line carries a TypeScript function name and the paths of the
//! files; the Rust names an appId and a status word and never a path (T-28-04). The cfg write's refusal text differs
//! for the same reason (the TypeScript embedded the exe or shim path in its error).
//!
//! Seam translations (not behaviour deltas):
//! - the ensure's recorded reply carries `<secret>`; the rig answers a ready one with a secret it mints, which the op
//!   hands to the cfg writer as it would the helper's own;
//! - the TypeScript called `markBridgeFailedThisSession` and `sendFrontendMessage`; the Rust op calls the
//!   `SessionLibrary::mark_failed` port (the recorded `steamlib_bridge_failed`) and the context's `Frontend`;
//! - the toasts a recorded step holds are the head's (the limited-functionality notice after an identity fallback, the
//!   overlay's): the op sends none, so the replay loads the step without them and holds the limited notice to the op's
//!   own answer (`helper: "fallback-identity"`), which is what the head reads to send it;
//! - the TypeScript rig's monitor was a fake that sent nothing; the Rust op starts the real monitor, whose first act is
//!   the `launching` status frame. The replay drops that one frame from the observed `emits`;
//! - `deadline-fires-before-first-match`: the recorded order puts the deadline's kill right after the shared-redist
//!   call, so the replay's `RedistRun` fake fires the virtual deadline inside the pass, after taking its recorded call
//!   and before answering, as the engine's timer would. The deadline's own frames (`done`, the dialog) are the recorded
//!   `emits`, as in the monitor replay.
//!
//! **The Q1 deltas** (`launch_flow/deltas.json`, [`DELTAS`]): the TypeScript ran the known fixes, the DLL overrides and the
//! DRM and overlay merges after the deadline arm; the Rust op takes their result as input, so they run in the head before
//! the helper ensure, outside the 180 s deadline. The replay computes which cases that touches from the recording
//! ([`q1_reasons`]) and holds the file to exactly that set.
//!
//! Unix only: a recorded path is `/`-separated.
#![cfg(unix)]

mod common;
mod session_ports;

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use common::{load_family, report, Case, FakeHome, Scripted, Step};
use gamelib_core::shutdown::Shutdown;
use gamelib_steambridge::session::launch::{decode_launch_input, launch};
use gamelib_steambridge::session::monitor::derive_prefixes;
use gamelib_steambridge::session::registry::Phase;
use gamelib_steambridge::session::SessionCtx;
use gamelib_steaminstall::ports::Frontend;
use serde_json::{json, Value};
use session_ports::{DeadlineRig, ReplayRedist, ReplayWine, Timeline};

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

/// The cases this file replays through the op: the refusals before the deadline arm, then the launches that end at the
/// wine spawn.
const REPLAYED: &[&str] = &[
    "tcp-bridge-launch-succeeds",
    "cfg-write-error-exe-outside-the-bottle",
    "cfg-write-error-shim-path-outside-the-bottle",
    "helper-ensure-rejects-ends-the-play-cleanly",
    "helper-not-ready-bridge-cause-marks-failed",
    "helper-not-ready-not-inited-marks-failed",
    "helper-not-ready-steam-cause-no-mark",
    "helper-not-ready-steam-not-signed-in-no-mark",
    "helper-other-session-playing-no-mark",
    "fallback-identity-launches-with-limited-notice",
    "offline-launch-uses-the-stored-target",
    "placed-with-verdict-persists-it-and-writes-its-interface-versions",
    "per-game-env-replaces-a-same-named-global-entry",
    "known-fix-env-and-launch-args-ride-the-wine-command",
    "known-fix-exe-override-replaces-the-exe",
    "known-fix-exe-override-that-is-missing-is-ignored",
    "known-fix-shim-feature-lines-ride-in-the-cfg",
    "overlay-unavailable-launches-without-it",
    "redist-step-settled",
    "redist-step-unsettled-launches-anyway",
    "redist-step-rejects-launches-anyway",
    "redist-step-offline-status-warns-and-launches",
    "redist-step-skipped-offline",
    "no-steam-api-direct-launch",
    "withheld-direct-launch",
    "without-steam-direct-launch",
    "deadline-fires-before-first-match",
];

/// The cases the Q1 reorder touches (96.2 plan-time decision Q1), written out: [`q1_reasons`] computes the set from the
/// recordings and the test holds it, and `launch_flow/deltas.json`, to exactly these. The TypeScript ran the known fixes,
/// the DLL overrides and the DRM and overlay merges after the deadline arm; the Rust op takes their result as input, so
/// they run in the head before the helper ensure and outside the 180 s deadline. A case is touched when its recording
/// shows one of those merges ran: the wine settings it spawned with differ from the settings the shared-redist step ran
/// under, or a merge logged its outcome. No case this plan replays is a behaviour delta beyond that.
const DELTAS: [&str; 4] = [
    "known-fix-env-and-launch-args-ride-the-wine-command",
    "known-fix-exe-override-replaces-the-exe",
    "known-fix-exe-override-that-is-missing-is-ignored",
    "overlay-unavailable-launches-without-it",
];

/// What each delta's reason must name besides the decision itself: the case's own merge.
const DELTA_NEEDLES: [(&str, &[&str]); 4] = [
    (
        "known-fix-env-and-launch-args-ride-the-wine-command",
        &["CX_GRAPHICS_BACKEND", "launch args"],
    ),
    (
        "known-fix-exe-override-replaces-the-exe",
        &["exe override", "-safe"],
    ),
    (
        "known-fix-exe-override-that-is-missing-is-ignored",
        &["exe override", "missing", "ignored"],
    ),
    (
        "overlay-unavailable-launches-without-it",
        &["overlay", "unavailable"],
    ),
];

/// A launch whose recording holds a ledger mark and a settled shared-redist step: the tampered replays edit it.
const SETTLED_CASE: &str = "redist-step-settled";

/// How many cases [`REPLAYED`] holds, how many of the other list are left and how many of those 96.2-08 still owes, written
/// out so a case moved on its own fails the accounting.
const REPLAYED_CASES: usize = 27;
const PENDING_CASES: usize = 16;
const PENDING_08_CASES: usize = 0;

/// The plan that takes the launch to the wine spawn and replays its 19 cases.
const PLAN_08: &str = "96.2-08";
/// The plan that takes the session's exit reactions and replays these 16 cases.
const PLAN_09: &str = "96.2-09";

/// The cases that reach the deadline arm, each with the plan that replays it. A case in none of [`HEAD_ONLY`],
/// [`REPLAYED`] and this list fails the accounting; 96.2-08 and 96.2-09 move their cases out of it.
const PENDING: &[(&str, &str)] = &[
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
    // The install root the head resolved: the placement's, else the one the recorded monitor was started on (a launch with
    // no shim placed has no placement).
    let install_root = place
        .and_then(|c| c["args"][0].get("gameInstallRoot").cloned())
        .or_else(|| {
            result["monitorStarts"]
                .get(0)
                .map(|m| m["installPath"].clone())
        })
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

    // The base settings the shared-redist step ran under (or the engine preparation's, for a launch that ended before it).
    let redist_settings = redist
        .map(|c| c["args"][0]["bottleSettings"].clone())
        .or_else(|| prepare.map(|c| c["args"][0]["crossoverSettings"].clone()))
        .unwrap_or(Value::Null);
    // The final settings the head produced: the recorded wine launch's, in the wire's own spelling (`env` is the TypeScript
    // rig's reduction of `enviromentOptions`, an empty prefix reads `null`). Without a wine launch they are the base's.
    let settings = match wine {
        Some(w) => {
            let recorded = &w["settings"];
            let mut out = serde_json::Map::new();
            out.insert("wineVersion".to_string(), recorded["wineVersion"].clone());
            out.insert(
                "wineCrossoverBottle".to_string(),
                recorded["wineCrossoverBottle"].clone(),
            );
            out.insert("enviromentOptions".to_string(), recorded["env"].clone());
            if !recorded["winePrefix"].is_null() {
                out.insert("winePrefix".to_string(), recorded["winePrefix"].clone());
            }
            Value::Object(out)
        }
        None => redist_settings.clone(),
    };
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
        "redistSettings": redist_settings,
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

/// `true` when the recording ends the launch because the engine's deadline fired inside the shared-redist pass: the op's
/// recorded call right after `steambridge_redist_install` is the deadline's kill (`steambridge_bottle_stop`, mode `kill`).
fn deadline_fires_in_redist(op_calls: &[Value]) -> bool {
    let Some(at) = channels_of(op_calls)
        .iter()
        .position(|c| c == "steambridge_redist_install")
    else {
        return false;
    };
    op_calls.get(at + 1).is_some_and(|next| {
        next["channel"] == json!("steambridge_bottle_stop")
            && next["args"][0]["mode"] == json!("kill")
    })
}

/// Lets the session runtime's tasks run: a few yields, no clock move (a fired deadline's effects are spawned tasks).
async fn settle() {
    for _ in 0..64 {
        tokio::task::yield_now().await;
    }
}

/// `<HOME>`-expanded text of a string member, empty when it is not one.
fn text_of(home: &FakeHome, value: &Value) -> String {
    home.expand_text(value.as_str().unwrap_or_default())
}

/// The lines of the cfg file at `path`, the launch's secret replaced by `<secret>` as the recording spells it.
fn recorded_cfg_lines(path: &Path) -> Option<Vec<String>> {
    let text = fs::read_to_string(path).ok()?;
    Some(
        text.lines()
            .map(|line| match line.strip_prefix("secret=") {
                Some(_) => "secret=<secret>".to_string(),
                None => line.to_string(),
            })
            .collect(),
    )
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
        let timeline = Timeline::new();
        let rig = DeadlineRig::new(timeline.clone(), scripted.clone(), FIXTURE_TITLE);
        let base = SessionCtx::new(Shutdown::new());
        let redist = ReplayRedist::new(scripted.clone());
        let wine = ReplayWine::new(base.registry.clone());
        let ctx = Arc::new(
            base.with_platform(case.platform())
                .with_frontend(timeline.clone())
                .with_deadline(rig.clone())
                .with_bottle(rig.clone())
                .with_helper(rig.clone())
                .with_library(rig.clone())
                .with_dialogs(rig.clone())
                .with_engine(scripted.clone())
                .with_redist(redist.clone())
                .with_wine(wine.clone())
                .with_user_home(home.path().to_path_buf())
                .with_task_handle(tokio::runtime::Handle::current()),
        );

        let calls = step.rust();
        let Some(start) = op_start(&calls) else {
            problems.push("the step holds no op channel: it is a head-only case".to_string());
            return Replayed {
                head: Vec::new(),
                gate: Vec::new(),
                problems,
            };
        };
        // The toasts of a step are the TypeScript head's (the limited-functionality notice, the overlay's), except the ones a
        // fired deadline's dialog sends: the op sends none of its own. They are held apart (see the module docs), and the
        // limited-functionality one is tied to what the op answers.
        let fires = deadline_fires_in_redist(&calls[start..]);
        // A fired deadline's own selection clear is the one recorded clear: the TypeScript gate's was a no-op after it.
        let gate_calls = if fires { 0 } else { gate_tail(&calls) };
        let head_notifies = if fires { Vec::new() } else { step.notifies() };
        let mut loaded = step.clone();
        if !fires {
            if let Some(object) = loaded.value.as_object_mut() {
                object.remove("notifies");
            }
        }
        scripted.begin(&loaded);
        let (head, gate) = scripted.trim_recorded(start, gate_calls);
        let op_calls = &calls[start..calls.len() - gate.len()];

        let input = launch_input_of(step, &home);
        let app_id = input["appId"].as_str().unwrap_or_default().to_string();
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
        if fires {
            let (rig, app_id) = (rig.clone(), app_id.clone());
            redist.fire_after(Box::new(move || rig.fire(&app_id)));
        }
        let answer = launch(&ctx, input).await;
        // A fired deadline's effects are tasks of the session runtime: let them run before the step is read.
        if fires {
            settle().await;
        }

        let recorded_started = step.result()["answer"].as_bool();
        if Some(answer.started) != recorded_started {
            problems.push(format!(
                "answer: recorded {}, the Rust answered started={}",
                step.result()["answer"],
                answer.started
            ));
        }
        // The head's limited-functionality notice follows the helper's identity fallback, which only the op's answer tells.
        let limited_notice = head_notifies
            .iter()
            .any(|n| n["title"] == json!("gamelib:steam.bridge.limited.title"));
        if limited_notice != (answer.started && answer.helper == Some("fallback-identity")) {
            problems.push(format!(
                "the head's limited-functionality notice is {} in the recording, the op answered helper {:?}",
                if limited_notice { "sent" } else { "not sent" },
                answer.helper
            ));
        }
        let ensured = first_call(op_calls, "steambridge_helper_ensure");
        if answer.started {
            let want = ensured
                .map(|c| {
                    c["reply"]["status"]
                        .as_str()
                        .unwrap_or_default()
                        .to_string()
                })
                .filter(|status| !status.is_empty());
            if answer.helper.map(str::to_string) != want {
                problems.push(format!(
                    "answer: the ready helper is {:?}, the recording's ensure answered {want:?}",
                    answer.helper
                ));
            }
        } else if answer.helper.is_some() {
            problems.push("a launch that did not start names no ready helper".to_string());
        }

        // The frames the op and the deadline's effects sent, in the order they were sent, are the step's `emits`. The
        // monitor's own `launching` status frame is a seam translation (see the module docs).
        let mut frames: Vec<(String, Value)> = Vec::new();
        for event in timeline.take() {
            if event["kind"] != json!("frame") {
                continue;
            }
            let detail = &event["detail"];
            let channel = detail["channel"].as_str().unwrap_or_default().to_string();
            let args = detail["args"].clone();
            if channel == "gameStatusUpdate" && args[0]["status"] == json!("launching") {
                continue;
            }
            frames.push((channel, args));
        }
        for late in timeline.take_late() {
            let channel = late["channel"].as_str().unwrap_or_default().to_string();
            frames.push((channel, late["args"].clone()));
        }
        for (channel, args) in frames {
            Frontend::emit(&*scripted, &channel, args);
        }

        let result = step.result();
        let launches = wine.take_seen();
        if answer.started {
            let generation = answer.generation;
            // The session is `Starting`, its launch record held and its deadline armed.
            if ctx.registry.phase(&app_id) != Some(Phase::Starting) {
                problems.push(format!(
                    "the session is {:?}, not starting",
                    ctx.registry.phase(&app_id).map(Phase::as_str)
                ));
            }
            if ctx.registry.launch_bottle(&app_id).is_none() {
                problems.push("the session holds no launch record".to_string());
            }
            let armed = json!([{ "key": app_id, "state": "armed" }]);
            if rig.deadline_states() != armed {
                problems.push(format!(
                    "deadlines: {}, the recording armed one",
                    rig.deadline_states()
                ));
            }

            // The wine launch, as recorded.
            let recorded_launches = home.expand(&result["wineLaunches"]);
            let spawned = Value::Array(launches.iter().map(|l| l.spec.clone()).collect());
            if recorded_launches != spawned {
                problems.push(format!(
                    "wine launch: recorded {recorded_launches}, the Rust spawned {spawned}"
                ));
            }
            for seen in &launches {
                if !seen.monitor_attached {
                    problems
                        .push("the spawn ran before the monitor was attached (51-23)".to_string());
                }
                if !seen.launch_held {
                    problems.push("the spawn ran before the launch record was held".to_string());
                }
            }

            // The monitor, as recorded: its command prefixes come from the recorded bottle directory and install path.
            let starts = result["monitorStarts"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            let handle = generation.and_then(|g| ctx.registry.monitor_of(&app_id, g));
            match (starts.len(), &handle) {
                (1, Some(handle)) => {
                    let start = &starts[0];
                    let want = derive_prefixes(
                        Path::new(&text_of(&home, &start["bottleDir"])),
                        Path::new(&text_of(&home, &start["installPath"])),
                    );
                    if want.as_deref() != Some(handle.prefixes()) {
                        problems.push(format!(
                            "monitor: recorded prefixes {want:?}, the Rust watches {:?}",
                            handle.prefixes()
                        ));
                    }
                    if start["hasServerWatch"] != json!(handle.has_server_watch()) {
                        problems.push(format!(
                            "monitor: recorded hasServerWatch {}, the Rust started it with {}",
                            start["hasServerWatch"],
                            handle.has_server_watch()
                        ));
                    }
                    if start["kind"] != json!("bridge") {
                        problems.push(
                            "monitor: the recording's monitor is not a bridge one".to_string(),
                        );
                    }
                }
                (0, None) => {}
                (recorded, found) => problems.push(format!(
                    "monitor: the recording started {recorded}, the Rust has {} attached",
                    usize::from(found.is_some())
                )),
            }

            // The cfg files, as recorded: the same paths, the same lines (the secret is the helper's own).
            let cfgs = cfg_files_under(home.path());
            let recorded_cfgs: BTreeSet<String> = result["cfg"]
                .as_array()
                .cloned()
                .unwrap_or_default()
                .iter()
                .map(|c| text_of(&home, &c["path"]))
                .collect();
            if cfgs.iter().cloned().collect::<BTreeSet<_>>() != recorded_cfgs {
                problems.push(format!(
                    "cfg files: recorded {} paths, the Rust wrote {}",
                    recorded_cfgs.len(),
                    cfgs.len()
                ));
            }
            for recorded in result["cfg"].as_array().cloned().unwrap_or_default() {
                let path = text_of(&home, &recorded["path"]);
                let want: Vec<String> = recorded["lines"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default()
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect();
                if recorded_cfg_lines(Path::new(&path)).as_ref() != Some(&want) {
                    problems.push("cfg: the lines written differ from the recording's".to_string());
                }
            }

            // The step is over: the monitor ends silently and the session ends, so nothing is left held.
            if let Some(handle) = handle {
                handle.cancel();
            }
            if let Some(generation) = generation {
                ctx.registry.end_if_current(&app_id, generation);
            }
        } else {
            if !launches.is_empty() {
                problems.push(format!(
                    "a launch that did not start spawned {} wine launcher(s)",
                    launches.len()
                ));
            }
            if fires && rig.deadline_states() != json!([{ "key": app_id, "state": "fired" }]) {
                problems.push(format!(
                    "deadlines: {}, the recording's deadline fired",
                    rig.deadline_states()
                ));
            }
            if !fires {
                let cfgs = cfg_files_under(home.path());
                if !cfgs.is_empty() {
                    problems.push(format!("a cfg file was written: {} file(s)", cfgs.len()));
                }
            }
            let live = ctx.registry.live_app_ids();
            if !live.is_empty() {
                problems.push(format!("sessions left registered: {live:?}"));
            }
        }
        if let Err(found) = scripted.finish() {
            problems.extend(found);
        }
        let holding = ctx.shutdown.drain(Duration::ZERO);
        if !holding.is_empty() {
            problems.push(format!("registrants left held: {holding:?}"));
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
    assert_eq!(REPLAYED.len(), REPLAYED_CASES);
    assert_eq!(pending.len(), PENDING_CASES);
    assert_eq!(
        PENDING.iter().filter(|(_, plan)| *plan == PLAN_08).count(),
        PENDING_08_CASES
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
        // A launch with a helper starts at its ensure; one with none (no shim, a withheld one, without Steam) at the arm.
        let first = if first_call(&calls, "steambridge_helper_ensure").is_some() {
            "steambridge_helper_ensure"
        } else {
            "engine_deadline_arm"
        };
        assert_eq!(
            channels_of(&calls)[start],
            first,
            "{name}'s first op channel is {first}"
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
    assert_eq!(
        replayed_steps, REPLAYED_CASES,
        "each replayed case is one step"
    );
    assert_eq!(head_steps + replayed_steps + pending_steps, STEPS_TOTAL);
    assert_eq!(
        cases.iter().map(|c| c.steps().len()).sum::<usize>(),
        STEPS_TOTAL,
        "the family holds {STEPS_TOTAL} steps"
    );
}

#[test]
fn the_replayed_cases_run_through_the_op_exactly_as_recorded() {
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
    assert_eq!(steps_replayed, REPLAYED_CASES);
    report(FAMILY, REPLAYED.len(), REPLAYED_CASES);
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

    // The ensure's reply: a helper that answers ready makes the op write the cfg and go on to the deadline arm, where the
    // recording refused and marked the app failed.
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
            .any(|p| p.starts_with("engine_deadline_arm:") && p.contains("steamlib_bridge_failed")),
        "{found:?}"
    );
    assert!(found.iter().any(|p| p.starts_with("answer:")), "{found:?}");
    assert!(found.iter().any(|p| p.starts_with("emits:")), "{found:?}");

    // A cfg refusal answers a started game: caught by the answer, and no cfg is written either way.
    let started = tampered(cfg, |v| v["steps"][0]["result"]["answer"] = json!(true));
    let found = replay_case(&started).problems;
    assert!(found.iter().any(|p| p.starts_with("answer:")), "{found:?}");
}

#[test]
fn a_tampered_launch_that_ends_at_the_spawn_fails_the_replay_naming_what_differs() {
    let cases = family();
    let tcp = case_named(&cases, "tcp-bridge-launch-succeeds");

    // The wine command's parts, start folder and settings are the head's data, handed on as they came (the replay builds
    // the op's input from the recorded launch, so these are held by the decode and the spawn spec, not by a tamper here).
    // The spawn's flags: the op never waits for the game, and skips the prefix check.
    for (member, flipped) in [
        ("wait", json!(true)),
        ("protonVerb", json!("waitforexitandrun")),
        ("skipPrefixCheck", json!(false)),
        ("hasOutputSink", json!(true)),
    ] {
        let found = replay_case(&tampered(tcp, |v| {
            v["steps"][0]["result"]["wineLaunches"][0][member] = flipped.clone()
        }))
        .problems;
        assert!(
            found.iter().any(|p| p.starts_with("wine launch:")),
            "{member}: {found:?}"
        );
    }

    // The monitor: another install path, and one started with no server watch.
    let found = replay_case(&tampered(tcp, |v| {
        v["steps"][0]["result"]["monitorStarts"][0]["installPath"] =
            json!("<HOME>/Library/Application Support/CrossOver/Bottles/GameLibSteamBridge-206060/drive_c/Elsewhere")
    }))
    .problems;
    assert!(found.iter().any(|p| p.starts_with("monitor:")), "{found:?}");
    let found = replay_case(&tampered(tcp, |v| {
        v["steps"][0]["result"]["monitorStarts"][0]["hasServerWatch"] = json!(false)
    }))
    .problems;
    assert!(found.iter().any(|p| p.starts_with("monitor:")), "{found:?}");

    // The shared-redist call: another `allowLogon`, and another order of the calls the op makes.
    let found = replay_case(&tampered(tcp, |v| {
        v["steps"][0]["rust"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|c| c["channel"] == json!("steambridge_redist_install"))
            .unwrap()["args"][0]["allowLogon"] = json!(true)
    }))
    .problems;
    assert!(
        found
            .iter()
            .any(|p| p.starts_with("steambridge_redist_install:")),
        "{found:?}"
    );
    let found = replay_case(&tampered(tcp, |v| {
        let calls = v["steps"][0]["rust"].as_array_mut().unwrap();
        let at = calls
            .iter()
            .position(|c| c["channel"] == json!("steambridge_redist_install"))
            .unwrap();
        calls.swap(at, at + 1);
    }))
    .problems;
    assert!(
        !found.is_empty(),
        "the ledger mark before the redist step is caught"
    );

    // The answer, and a session the recording says never started.
    let found = replay_case(&tampered(tcp, |v| {
        v["steps"][0]["result"]["answer"] = json!(false)
    }))
    .problems;
    assert!(found.iter().any(|p| p.starts_with("answer:")), "{found:?}");
}

#[test]
fn a_tampered_arm_of_the_launch_fails_the_replay_naming_what_differs() {
    let cases = family();

    // The identity fallback: the op's answer is what tells the head to send its limited-functionality notice.
    let fallback = case_named(&cases, "fallback-identity-launches-with-limited-notice");
    let found = replay_case(&tampered(fallback, |v| {
        let calls = v["steps"][0]["rust"].as_array_mut().unwrap();
        let ensure = calls
            .iter_mut()
            .find(|c| c["channel"] == json!("steambridge_helper_ensure"))
            .unwrap();
        ensure["reply"]["status"] = json!("ready");
    }))
    .problems;
    assert!(
        found
            .iter()
            .any(|p| p.contains("limited-functionality notice")),
        "{found:?}"
    );

    // A direct launch makes no ensure and no cfg: a recording that wrote one is caught.
    let direct = case_named(&cases, "no-steam-api-direct-launch");
    let found = replay_case(&tampered(direct, |v| {
        v["steps"][0]["result"]["cfg"] = json!([{
            "path": "<HOME>/Library/Application Support/CrossOver/Bottles/GameLibSteamBridge-206060/drive_c/Program Files (x86)/Steam/steamapps/common/Launch Fixture Game/gamelib_bridge.cfg",
            "lines": ["port=1", "appid=206060", "secret=<secret>"]
        }]);
    }))
    .problems;
    assert!(found.iter().any(|p| p.starts_with("cfg")), "{found:?}");

    // The cfg's lines are the recording's: a changed port is caught.
    let tcp = case_named(&cases, "tcp-bridge-launch-succeeds");
    let found = replay_case(&tampered(tcp, |v| {
        v["steps"][0]["result"]["cfg"][0]["lines"][0] = json!("port=1");
    }))
    .problems;
    assert!(found.iter().any(|p| p.starts_with("cfg:")), "{found:?}");

    // The redist step is run once, and a launch with no recorded ledger mark makes none.
    let settled = case_named(&cases, SETTLED_CASE);
    let found = replay_case(&tampered(settled, |v| {
        let calls = v["steps"][0]["rust"].as_array_mut().unwrap();
        calls.retain(|c| c["channel"] != json!("engine_ledger_mark_running"));
    }))
    .problems;
    assert!(
        found
            .iter()
            .any(|p| p.starts_with("engine_ledger_mark_running:")),
        "{found:?}"
    );
}

/// Which of the TypeScript head's merges the recording shows ran after the deadline arm (96.2 plan-time decision Q1):
/// `wine-settings` when the settings the wine child was spawned with differ from the ones the shared-redist step ran
/// under, and one word per merge that logged its outcome (`known-fix`, `overlay`, `dll-override`). Empty for a case the
/// reorder does not touch.
fn q1_reasons(case: &Case) -> Vec<&'static str> {
    let step = &case.steps()[0];
    let calls = step.rust();
    let result = step.result();
    let mut reasons = Vec::new();
    if let (Some(redist), Some(launch)) = (
        first_call(&calls, "steambridge_redist_install"),
        result["wineLaunches"].get(0),
    ) {
        let base = &redist["args"][0]["bottleSettings"];
        let wine = &launch["settings"];
        let member = |value: &Value, name: &str| value.get(name).cloned().unwrap_or(Value::Null);
        let env = |value: &Value, name: &str| {
            value
                .get(name)
                .cloned()
                .filter(|v| !v.is_null())
                .unwrap_or_else(|| json!([]))
        };
        let same = member(base, "wineVersion") == member(wine, "wineVersion")
            && member(base, "wineCrossoverBottle") == member(wine, "wineCrossoverBottle")
            && member(base, "winePrefix") == member(wine, "winePrefix")
            && env(base, "enviromentOptions") == env(wine, "env");
        if !same {
            reasons.push("wine-settings");
        }
    }
    for log in result["logs"].as_array().cloned().unwrap_or_default() {
        let message = log["message"].as_str().unwrap_or_default();
        let merge = if message.starts_with("Known fix for '")
            || message.contains("known-fix env applied")
        {
            Some("known-fix")
        } else if message.contains("overlay input fix=") {
            Some("overlay")
        } else if message.contains("DLL override") {
            Some("dll-override")
        } else {
            None
        };
        if let Some(merge) = merge {
            if !reasons.contains(&merge) {
                reasons.push(merge);
            }
        }
    }
    reasons
}

#[test]
fn the_q1_deltas_are_exactly_the_cases_the_reorder_touches_and_deltas_json_names_them() {
    let cases = family();
    let computed: BTreeSet<String> = REPLAYED
        .iter()
        .filter(|name| !q1_reasons(case_named(&cases, name)).is_empty())
        .map(|name| id_of(name))
        .collect();
    let table: BTreeSet<String> = DELTAS.iter().map(|name| id_of(name)).collect();
    assert_eq!(computed, table, "DELTAS is the set the recordings compute");
    assert_eq!(DELTA_NEEDLES.len(), DELTAS.len());

    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(common::GOLDEN_ROOT)
        .join(FAMILY)
        .join("deltas.json");
    let text = fs::read_to_string(&path).expect("launch_flow/deltas.json exists");
    let deltas: Value = serde_json::from_str(&text).expect("deltas.json is JSON");
    let deltas = deltas.as_object().expect("deltas.json is an object");
    let named: BTreeSet<String> = deltas.keys().cloned().collect();
    assert_eq!(named, table, "deltas.json names exactly DELTAS");
    for (name, needles) in DELTA_NEEDLES {
        let reason = deltas[&id_of(name)].as_str().unwrap_or_default();
        assert!(reason.len() > 200, "{name}: a delta carries its reason");
        assert!(
            reason.contains("96.2 plan-time decision Q1"),
            "{name}: the reason names the decision"
        );
        assert!(
            reason.contains("outside the 180 s deadline") && reason.contains("recorded order"),
            "{name}: the reason says what moved and what did not"
        );
        for needle in needles {
            assert!(reason.contains(needle), "{name}: the reason names {needle}");
        }
    }
}

#[test]
fn the_q1_computation_sees_a_merge_and_leaves_a_plain_launch_alone() {
    let cases = family();
    let tcp = case_named(&cases, "tcp-bridge-launch-succeeds");
    assert!(q1_reasons(tcp).is_empty(), "a plain launch is not touched");

    // A merge that changed the wine settings.
    let merged = tampered(tcp, |v| {
        v["steps"][0]["result"]["wineLaunches"][0]["settings"]["env"] =
            json!([{ "key": "A", "value": "b" }])
    });
    assert_eq!(q1_reasons(&merged), ["wine-settings"]);

    // A merge that logged its outcome and changed nothing.
    let logged = tampered(tcp, |v| {
        v["steps"][0]["result"]["logs"]
            .as_array_mut()
            .unwrap()
            .push(json!({ "level": "warn", "message": "Steam 206060: DLL override nvapi64 threw: x" }))
    });
    assert_eq!(q1_reasons(&logged), ["dll-override"]);
}

#[test]
fn a_deadline_that_fires_between_steps_ends_the_launch_and_a_tampered_recording_of_it_fails() {
    let cases = family();
    let fired = case_named(&cases, "deadline-fires-before-first-match");
    let replayed = replay_case(fired);
    assert!(replayed.problems.is_empty(), "{:#?}", replayed.problems);

    // The answer: a deadline that fired before the game started cannot have started it.
    let found = replay_case(&tampered(fired, |v| {
        v["steps"][0]["result"]["answer"] = json!(true)
    }))
    .problems;
    assert!(found.iter().any(|p| p.starts_with("answer:")), "{found:?}");

    // The deadline's dialog is the recording's `emits`: a recording without it is caught.
    let found = replay_case(&tampered(fired, |v| {
        v["steps"][0]["emits"].as_array_mut().unwrap().pop();
    }))
    .problems;
    assert!(found.iter().any(|p| p.starts_with("emits:")), "{found:?}");

    // A recording that holds a ledger mark between the redist step and the kill is a launch that went on, not a deadline
    // that fired inside the step: the op then goes on to the spawn and the recorded kill is never made.
    let found = replay_case(&tampered(fired, |v| {
        let calls = v["steps"][0]["rust"].as_array_mut().unwrap();
        let at = calls
            .iter()
            .position(|c| c["channel"] == json!("steambridge_redist_install"))
            .unwrap();
        calls.insert(
            at + 1,
            json!({
                "channel": "engine_ledger_mark_running",
                "args": [{ "bottleName": "GameLibSteamBridge-206060", "key": "206060" }],
                "reply": true
            }),
        );
    }))
    .problems;
    assert!(
        found.iter().any(|p| p.contains("steambridge_bottle_stop")),
        "{found:?}"
    );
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
