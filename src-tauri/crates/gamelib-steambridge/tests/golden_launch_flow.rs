//! The launch_flow family (96.2-07, 96.2-08, 96.2-09) replayed through the Rust launch op (`session::launch`) and the
//! session's exit reactions (`session::effects`), held to the TypeScript goldens `steamBridgeLaunchFlow.oracle.test.ts`
//! recorded from `gameBridgeLaunch.ts` and `gameBridgeWineLaunch.ts`.
//!
//! **What a recorded step is, and what the Rust op owns of it.** A `launch` step records the whole TypeScript Play: the
//! head (resolve the exe, pick the engine, place the shim, the DRM and CEG checks) and the body the Rust op takes over
//! (the helper ensure and the cfg write, the deadline arm, the shared-redist step, the ledger mark, the monitor start and
//! the wine spawn). The op's answer comes right after the spawn: the replay's wine child exits only when a recorded step
//! says so, so a replay that passes has shown the op does not wait for the game.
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
//! - the launch resolves the quit's `wineserver -k` through the engine (`engine_cx_resolve_bin_dir`, 96.4-15, D-964-07)
//!   right after its record begins, a call the TypeScript never made (its quit spawned nothing and killed no bottle). It
//!   has no recorded entry, so the scripted engine answers it outside the recording (`Scripted::answer_unrecorded_cx_resolve`)
//!   and the replay holds no crossing for it: not an op channel (it never ends the head) and not a Q1 delta (no recorded call moved);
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
//! **The whole family is replayed (96.2-09).** The 56 cases hold 88 steps; the 13 head-only cases end in the TypeScript
//! head (13 steps) and the other 43 cases replay all 75 of theirs ([`STEPS_REPLAYED`] plus the head-only steps is
//! [`STEPS_TOTAL`], and [`OPS`] counts every recorded op). A case's first step is its `launch`; the steps after it are
//! what the TypeScript rig did once the launch returned, and the replay does the same over the session's real wiring:
//! - `monitorFirstMatch`, `monitorGameGone` and `monitorLauncherExitedBeforeMatch` fire the monitor's callbacks by hand
//!   ([`SessionEvents`]), as the rig fired its fake monitor's. The Rust monitor itself stays quiet: its listing never
//!   answers ([`HeldLister`]), so the dead-wineserver lookups the monitor family holds (96.2-04) are not made where the
//!   recording holds none;
//! - `wineSettles` and `wineRejects` deliver the wine child's end ([`ReplayWine`]); the recorded `launcherExited` is the
//!   monitor being asked for one listing;
//! - `monitorServerGone` drives the production [`BridgeServerWatch`] of the session by hand (one `observe` reap names the
//!   server, one `all` reap ends the session, only while the session stands);
//! - `deadlineFires` fires the armed deadline's callback; `playAgain` runs the launch again for the same appId.
//!
//! Each step is held to its recorded `rust` calls (in order, with arguments), `emits`, `notifies`, `settles` and the
//! `state` it left (the launch record held or not, the engine selection held or cleared).
//!
//! **The residue's notices are translated** (seam translation, D-06): the without-Steam direct-launch notices
//! (`steampoll_next_notice_seq`, the `steamRequestNotice` frame) are the TypeScript residue's until 97, so the Rust sends
//! the sidecar one-way `steamBridgeSessionEvent` frames instead. The replay drops the two recorded entries and holds the
//! Rust to the events: every frame is of an allowed shape, and the notice the residue would make of them (an own exit
//! within 15 s of the start needs Steam; a failed wine launcher is a failed direct launch) is the recorded one.
//!
//! **The in-process mode (97.2-08).** A launch that hands the op a [`ReactionPlan`] runs the Rust reactions from the session
//! effects instead of sending the residue frames, so the three without-Steam cases ([`IN_PROCESS_CASES`]) also replay with
//! the recording held unstripped: the Rust makes exactly the recorded `steampoll_next_notice_seq` call and
//! `steamRequestNotice` frame, through [`ProdReactionEffects`] over the head's notice ports, and sends no
//! `steamBridgeSessionEvent` frame. The wire mode above is untouched (it is the live path until 97.3), and so is
//! `deltas.json`.
//!
//! Unix only: a recorded path is `/`-separated.
#![cfg(unix)]

mod common;
mod head_ports;
mod session_ports;

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use common::{load_family, report, Case, FakeHome, Scripted, Step};
use gamelib_core::process::BoxFuture;
use gamelib_core::shutdown::Shutdown;
use gamelib_i18n::Catalog;
use gamelib_steambridge::bottled::waiting::LocalZone;
use gamelib_steambridge::overlay::attach_watch::AttachWatchPorts;
use gamelib_steambridge::overlay::notice::OverlayStep;
use gamelib_steambridge::overlay::steps::{OverlayStatePort, PushRefused};
use gamelib_steambridge::session::effects::{
    is_direct_launch_early_exit, SessionEvents, SESSION_EVENT_CHANNEL,
};
use gamelib_steambridge::session::launch::{decode_launch_input, launch};
use gamelib_steambridge::session::monitor::{
    derive_prefixes, stop_all_monitors, MonitorEvents, StopReason,
};
use gamelib_steambridge::session::reactions::{ProdReactionEffects, ReactionPlan};
use gamelib_steambridge::session::registry::{Generation, Phase};
use gamelib_steambridge::session::server_watch::{BridgeServerWatch, ServerWatch};
use gamelib_steambridge::session::SessionCtx;
use gamelib_steaminstall::ports::Frontend;
use head_ports::ReplayNoticePorts;
use serde_json::{json, Value};
use session_ports::{
    DeadlineRig, HeldLister, RecordingSidecar, ReplayRedist, ReplayWine, Timeline,
};

const FAMILY: &str = "launch_flow";

/// How a case is replayed: through the wire launch (the residue's notices stripped and the sidecar's events held to them,
/// the live path until 97.3) or in process (a [`ReactionPlan`] on the input, the Rust reactions making the notices).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Wire,
    InProcess,
}

impl Mode {
    fn in_process(self) -> bool {
        self == Mode::InProcess
    }
}

/// The cases the in-process mode replays: the three without-Steam ones whose recording holds a residue notice.
const IN_PROCESS_CASES: [&str; 3] = [
    "without-steam-early-exit-reported",
    "without-steam-wine-launch-rejects-does-not-poison-the-bridge",
    "without-steam-exits-before-any-match-reports-the-direct-notice-only",
];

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
    // 96.2-09: the sessions the TypeScript rig drove after the launch (the monitor's callbacks, the wine child's end).
    "game-starts-then-exits-on-its-own",
    "builtin-engine-launch-registers-then-clears-the-selection",
    "deadline-fires-after-the-wine-launch-before-first-match",
    "launcher-exit-after-the-game-matched-leaves-the-deadline-alone",
    "launcher-exits-before-any-match",
    "launcher-exits-cleanly-before-any-match-says-nothing",
    "launcher-killed-by-a-signal-before-any-match-counts-as-abnormal",
    "overlay-arm-hands-over-its-data",
    "wine-launch-rejects",
    "superseded-by-a-second-play",
    "headless-wineserver-gone-ends-the-session",
    "headless-server-gone-after-the-record-is-replaced-is-ignored",
    "without-steam-early-exit-reported",
    "without-steam-exits-before-any-match-reports-the-direct-notice-only",
    "without-steam-long-session-reports-nothing",
    "without-steam-wine-launch-rejects-does-not-poison-the-bridge",
];

/// The cases the Q1 reorder touches (96.2 plan-time decision Q1), written out: [`q1_reasons`] computes the set from the
/// recordings and the test holds it, and `launch_flow/deltas.json`, to exactly these. The TypeScript ran the known fixes,
/// the DLL overrides and the DRM and overlay merges after the deadline arm; the Rust op takes their result as input, so
/// they run in the head before the helper ensure and outside the 180 s deadline. A case is touched when its recording
/// shows one of those merges ran: the wine settings it spawned with differ from the settings the shared-redist step ran
/// under, or a merge logged its outcome. No case this plan replays is a behaviour delta beyond that.
const DELTAS: [&str; 5] = [
    "known-fix-env-and-launch-args-ride-the-wine-command",
    "known-fix-exe-override-replaces-the-exe",
    "known-fix-exe-override-that-is-missing-is-ignored",
    "overlay-arm-hands-over-its-data",
    "overlay-unavailable-launches-without-it",
];

/// What each delta's reason must name besides the decision itself: the case's own merge.
const DELTA_NEEDLES: [(&str, &[&str]); 5] = [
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
        "overlay-arm-hands-over-its-data",
        &["overlay", "DYLD_INSERT_LIBRARIES", "session events"],
    ),
    (
        "overlay-unavailable-launches-without-it",
        &["overlay", "unavailable"],
    ),
];

/// A launch whose recording holds a ledger mark and a settled shared-redist step: the tampered replays edit it.
const SETTLED_CASE: &str = "redist-step-settled";

/// How many cases [`REPLAYED`] holds, and how many steps they hold (the family's 88 less the 13 head-only ones), written
/// out so a case moved on its own fails the accounting.
const REPLAYED_CASES: usize = 43;
const STEPS_REPLAYED: usize = 75;

/// Every op the family records, with the number of steps recorded for it.
const OPS: [(&str, usize); 9] = [
    ("launch", 56),
    ("monitorFirstMatch", 10),
    ("monitorGameGone", 5),
    ("wineSettles", 6),
    ("monitorLauncherExitedBeforeMatch", 4),
    ("wineRejects", 2),
    ("playAgain", 2),
    ("monitorServerGone", 2),
    ("deadlineFires", 1),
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
fn launch_input_of(step: &Step, first: &Step, home: &FakeHome) -> Value {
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

    // The arm is the head's decision, read from the case's first step (`opts`); the overlay arm is the launch whose wine
    // child has an output sink and is not a without-Steam launch.
    let without_steam = first.input()["opts"]["withoutSteam"].is_object();
    let overlay = !without_steam
        && result["logs"].as_array().is_some_and(|logs| {
            logs.iter().any(|l| {
                l["message"]
                    .as_str()
                    .is_some_and(|m| m.contains("overlay launch appId"))
            })
        });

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
        "arms": { "withoutSteam": without_steam, "drm": false, "overlay": overlay },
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

/// What one replayed case observed.
struct Replayed {
    /// The channels of the recorded calls dropped as the TypeScript head's, and as the gate's (the first launch step's).
    head: Vec<String>,
    gate: Vec<String>,
    problems: Vec<String>,
}

/// The recorded call of the TypeScript residue's notice sequence number, and the frame it pushes: the without-Steam
/// direct-launch notices are the residue's until 97, so the Rust sends the sidecar a session event instead and the replay
/// holds Rust to the notice those events would make (see [`residue_notices`]).
const RESIDUE_NOTICE_SEQ: &str = "steampoll_next_notice_seq";
const RESIDUE_NOTICE_FRAME: &str = "steamRequestNotice";

/// The members a session event frame may carry (T-96.2-19): nothing else, so no path, setting or secret rides it.
const EVENT_MEMBERS: [&str; 9] = [
    "appId",
    "generation",
    "event",
    "atMs",
    "monitored",
    "reason",
    "endedOnItsOwn",
    "wrapperCode",
    "failure",
];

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

/// Waits until every recorded call of the step in hand has been made, then lets the tasks run. A reaction that reaches
/// the engine does it on a plain OS thread, so the wait yields and sleeps real milliseconds (the clock is paused).
async fn quiesce(run: &Run) {
    for _ in 0..400 {
        if run.scripted.next_channel().is_none() {
            break;
        }
        tokio::task::yield_now().await;
        std::thread::sleep(Duration::from_millis(1));
    }
    settle().await;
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

/// The world one case replays in: every port the session runs against, over the recording.
struct Run {
    home: FakeHome,
    scripted: Arc<Scripted>,
    timeline: Arc<Timeline>,
    rig: Arc<DeadlineRig>,
    redist: Arc<ReplayRedist>,
    wine: Arc<ReplayWine>,
    lister: Arc<HeldLister>,
    sidecar: Arc<RecordingSidecar>,
    ctx: Arc<SessionCtx>,
    mode: Mode,
}

/// The overlay's two engine pushes, never reached by a without-Steam case: both answer "not pushed".
struct NoOverlayState;

impl OverlayStatePort for NoOverlayState {
    fn publish_overlay_notice(
        &self,
        _app_id: String,
        _step: OverlayStep,
    ) -> BoxFuture<Result<bool, PushRefused>> {
        Box::pin(async { Ok(false) })
    }

    fn publish_overlay_exit_notice(&self, _app_id: String) -> BoxFuture<Result<bool, PushRefused>> {
        Box::pin(async { Ok(false) })
    }
}

/// The local zone of the attach watch: UTC.
struct Utc;

impl LocalZone for Utc {
    fn offset_secs(&self, _unix_secs: i64) -> i64 {
        0
    }
}

/// The attach watch's tail reader, never reached by a without-Steam case: it reads nothing.
struct NoWatch;

impl AttachWatchPorts for NoWatch {
    fn read_tail(&self, _path: &Path, _max: u64) -> String {
        String::new()
    }

    fn zone(&self) -> &dyn LocalZone {
        &Utc
    }
}

/// Builds the world for `case`. Runs inside the paused runtime.
fn run_for(case: &Case, mode: Mode) -> Run {
    let home = FakeHome::for_case(case);
    let scripted = Scripted::new(case, &home);
    // The launch's quit-kill resolution is no recorded call (96.4-15, see the module docs).
    scripted.answer_unrecorded_cx_resolve(true);
    let timeline = Timeline::new();
    let rig = DeadlineRig::new(timeline.clone(), scripted.clone(), FIXTURE_TITLE);
    let shutdown = Shutdown::new();
    let base = SessionCtx::new(shutdown.clone());
    let redist = ReplayRedist::new(scripted.clone());
    let wine = ReplayWine::new(base.registry.clone());
    let lister = HeldLister::new();
    let sidecar = RecordingSidecar::new();
    let mut ctx = base
        .with_platform(case.platform())
        .with_frontend(timeline.clone())
        .with_deadline(rig.clone())
        .with_bottle(rig.clone())
        .with_helper(rig.clone())
        .with_library(rig.clone())
        .with_dialogs(rig.clone())
        .with_engine(scripted.clone())
        .with_redist(redist.clone())
        .with_wine(wine.clone())
        .with_lister(lister.clone())
        .with_sidecar(sidecar.clone())
        .with_user_home(home.path().to_path_buf())
        .with_task_handle(tokio::runtime::Handle::current());
    if mode.in_process() {
        // The head's own notice ports, over the recording: the notice counter is the recorded `steampoll_next_notice_seq`
        // call and the notice frame is the recorded `steamRequestNotice` emit (the library's title is empty, as recorded).
        let notices = ReplayNoticePorts::new(scripted.clone(), Catalog::default(), String::new());
        ctx = ctx.with_reaction_effects(Arc::new(ProdReactionEffects {
            notices: Arc::new(notices),
            state: Arc::new(NoOverlayState),
            watch: Arc::new(NoWatch),
            user_home: home.path().to_path_buf(),
            shutdown,
            handle: tokio::runtime::Handle::current(),
        }));
    }
    let ctx = Arc::new(ctx);
    Run {
        mode,
        home,
        scripted,
        timeline,
        rig,
        redist,
        wine,
        lister,
        sidecar,
        ctx,
    }
}

/// `step` with the TypeScript residue's notices taken out: the recorded `steampoll_next_notice_seq` calls and the
/// `steamRequestNotice` frames. Answers the notice kinds those frames carried, in order.
fn strip_residue(step: &Step) -> (Step, Vec<String>) {
    let mut out = step.clone();
    let mut kinds = Vec::new();
    if let Some(object) = out.value.as_object_mut() {
        if let Some(Value::Array(calls)) = object.get_mut("rust") {
            calls.retain(|c| c["channel"] != json!(RESIDUE_NOTICE_SEQ));
        }
        if let Some(Value::Array(emits)) = object.get_mut("emits") {
            emits.retain(|e| {
                if e["channel"] != json!(RESIDUE_NOTICE_FRAME) {
                    return true;
                }
                if let Some(kind) = e["args"][0]["kind"].as_str() {
                    kinds.push(kind.to_string());
                }
                false
            });
        }
    }
    (out, kinds)
}

/// The frames the session sent the renderer since the last call, in order, as the step's `emits`: the monitor's own
/// `gameStatusUpdate` frames (`launching`, `playing`, `done`) are the monitor family's and are not part of this one
/// (a seam translation); the deadline's own `done`, the dialogs and the setup frames are. Answers how many `done` frames
/// the monitor sent.
fn flush_frames(run: &Run) -> usize {
    let mut monitor_done = 0;
    for event in run.timeline.take() {
        if event["kind"] != json!("frame") {
            continue;
        }
        let detail = &event["detail"];
        let channel = detail["channel"].as_str().unwrap_or_default().to_string();
        let args = detail["args"].clone();
        if channel == "gameStatusUpdate" {
            if args[0]["status"] == json!("done") {
                monitor_done += 1;
            }
            continue;
        }
        Frontend::emit(&*run.scripted, &channel, args);
    }
    for late in run.timeline.take_late() {
        let channel = late["channel"].as_str().unwrap_or_default().to_string();
        Frontend::emit(&*run.scripted, &channel, late["args"].clone());
    }
    monitor_done
}

/// The events a step sent the sidecar, as payloads, after holding each to the frame's shape: the one channel, an object of
/// the allowed members, the session's app and generation and a number for `atMs`.
fn take_events(
    run: &Run,
    at: &str,
    app_id: &str,
    generation: Option<Generation>,
    problems: &mut Vec<String>,
) -> Vec<Value> {
    let mut events = Vec::new();
    for (channel, payload) in run.sidecar.take() {
        if channel != SESSION_EVENT_CHANNEL {
            problems.push(format!("{at}: a sidecar frame on `{channel}`"));
            continue;
        }
        let Some(object) = payload.as_object() else {
            problems.push(format!("{at}: a session event that is not an object"));
            continue;
        };
        if let Some(extra) = object.keys().find(|k| !EVENT_MEMBERS.contains(&k.as_str())) {
            problems.push(format!("{at}: a session event carries `{extra}`"));
        }
        if object["appId"] != json!(app_id)
            || generation.is_some_and(|g| object["generation"] != json!(g.value()))
            || !object["atMs"].is_u64()
        {
            problems.push(format!(
                "{at}: a session event with the wrong identity: {payload}"
            ));
        }
        events.push(payload);
    }
    events
}

/// Holds the events a step sent to the ones it must send: `want` is each event's word and the members it must carry.
fn hold_events(at: &str, got: &[Value], want: &[Value], problems: &mut Vec<String>) {
    let words = |events: &[Value]| -> Vec<String> {
        events
            .iter()
            .map(|e| e["event"].as_str().unwrap_or_default().to_string())
            .collect()
    };
    if words(got) != words(want) {
        problems.push(format!(
            "{at}: session events {:?}, expected {:?}",
            words(got),
            words(want)
        ));
        return;
    }
    for (got, want) in got.iter().zip(want) {
        for (member, value) in want.as_object().into_iter().flatten() {
            if got.get(member) != Some(value) {
                problems.push(format!(
                    "{at}: event {} has {member} {}, expected {value}",
                    got["event"],
                    got.get(member).unwrap_or(&Value::Null)
                ));
            }
        }
        // `wrapperCode` is present only when a code ended the launcher.
        if want.get("wrapperCode").is_none() && got.get("wrapperCode").is_some() {
            problems.push(format!(
                "{at}: event {} carries a wrapper code the launcher did not have",
                got["event"]
            ));
        }
    }
}

/// The residue notices the TypeScript would make from `step_events` (97 ports them): a without-Steam launch that ends on its
/// own within 15 s of its start needs Steam (`direct-launch-needs-steam`), and one whose wine launcher fails is
/// `direct-launch-failed`. `all` is every event so far, for the start time (`first-match`, else `spawned`).
fn residue_notices(without_steam: bool, step_events: &[Value], all: &[Value]) -> Vec<String> {
    if !without_steam {
        return Vec::new();
    }
    let at = |word: &str| -> Option<u64> {
        all.iter()
            .find(|e| e["event"] == json!(word))
            .and_then(|e| e["atMs"].as_u64())
    };
    let mut kinds = Vec::new();
    for event in step_events {
        match event["event"].as_str() {
            Some("stopped") if event["endedOnItsOwn"] == json!(true) => {
                let started = at("first-match").or_else(|| at("spawned")).unwrap_or(0);
                if is_direct_launch_early_exit(started, event["atMs"].as_u64().unwrap_or(0)) {
                    kinds.push("direct-launch-needs-steam".to_string());
                }
            }
            Some("launch-failed") => kinds.push("direct-launch-failed".to_string()),
            _ => {}
        }
    }
    kinds
}

/// What a launch step answered.
struct LaunchOut {
    head: Vec<String>,
    gate: Vec<String>,
    arms_any: bool,
    started: bool,
    generation: Option<Generation>,
    app_id: String,
}

/// Replays one `launch` (or `playAgain`) step through the Rust op. `first` is the case's first step. `cleanup` ends the
/// monitor and the session when the step is over (a case that is only a launch); a driven case ends them itself.
async fn launch_step(
    run: &Run,
    case: &Case,
    step: &Step,
    index: usize,
    cleanup: bool,
    problems: &mut Vec<String>,
) -> Option<LaunchOut> {
    let ctx = &run.ctx;
    let first = case.steps().remove(0);
    let at = format!("{} step {index} ({})", case.id, step.op());
    let calls = step.rust();
    let Some(start) = op_start(&calls) else {
        problems.push("the step holds no op channel: it is a head-only case".to_string());
        return None;
    };
    // The toasts of a step are the TypeScript head's (the limited-functionality notice, the overlay's), except the ones a
    // fired deadline's dialog sends: the op sends none of its own. They are held apart (see the module docs), and the
    // limited-functionality one is tied to what the op answers.
    let fires = deadline_fires_in_redist(&calls[start..]);
    // A fired deadline's own selection clear is the one recorded clear: the TypeScript gate's was a no-op after it.
    let gate_calls = if fires { 0 } else { gate_tail(&calls) };
    let head_notifies = if fires { Vec::new() } else { step.notifies() };
    // The wire launch's recording is held with the residue's notices taken out; the in-process one holds them (the Rust
    // reactions make them).
    let mut loaded = if run.mode.in_process() {
        step.clone()
    } else {
        strip_residue(step).0
    };
    if !fires {
        if let Some(object) = loaded.value.as_object_mut() {
            object.remove("notifies");
        }
    }
    run.scripted.begin(&loaded);
    let (head, gate) = run.scripted.trim_recorded(start, gate_calls);
    let op_calls = &calls[start..calls.len() - gate.len()];

    let input = launch_input_of(step, &first, &run.home);
    let app_id = input["appId"].as_str().unwrap_or_default().to_string();
    let arms = &input["arms"];
    let arms_any = arms["withoutSteam"] == json!(true)
        || arms["drm"] == json!(true)
        || arms["overlay"] == json!(true);
    let plan = run.mode.in_process().then(|| ReactionPlan {
        drm_trace: None,
        overlay: arms["overlay"] == json!(true),
        without_steam: arms["withoutSteam"] == json!(true),
        launch_started_ms: 0,
    });
    let mut input = match decode_launch_input(&[input]) {
        Ok(input) => input,
        Err(word) => {
            problems.push(format!("the op's input did not decode: {word}"));
            return Some(LaunchOut {
                head,
                gate,
                arms_any,
                started: false,
                generation: None,
                app_id,
            });
        }
    };
    input.plan = plan;
    // A second Play of a live appId supersedes it: the first session's monitor is cancelled silently.
    let old_handle = ctx
        .registry
        .generation_of(&app_id)
        .and_then(|g| ctx.registry.monitor_of(&app_id, g));
    if fires {
        let (rig, app_id) = (run.rig.clone(), app_id.clone());
        run.redist.fire_after(Box::new(move || rig.fire(&app_id)));
    }
    let answer = launch(ctx, input).await;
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

    // The frames the op and the deadline's effects sent, in the order they were sent, are the step's `emits`.
    let monitor_done = flush_frames(run);
    if let Some(old) = &old_handle {
        // The superseded session's monitor ends with no `onStopped` and no `done`, and nothing of its record is left.
        if old.phase().is_some() {
            problems.push("the superseded session's monitor is still live".to_string());
        }
        if monitor_done != 0 {
            problems.push("the superseded session's monitor sent a `done`".to_string());
        }
    }

    let result = step.result();
    let launches = run.wine.take_seen();
    let events = take_events(run, &at, &app_id, answer.generation, problems);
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
        let armed = json!({ "key": app_id, "state": "armed" });
        let states = run.rig.deadline_states();
        if states.as_array().and_then(|s| s.last()) != Some(&armed) {
            problems.push(format!("deadlines: {states}, the recording armed one"));
        }
        // What the head registered (the engine selection) the session holds until its end clears it.
        run.rig.select("crossover");

        // The wine launch, as recorded.
        let recorded_launches = run.home.expand(&result["wineLaunches"]);
        let spawned = Value::Array(launches.iter().map(|l| l.spec.clone()).collect());
        if recorded_launches != spawned {
            problems.push(format!(
                "wine launch: recorded {recorded_launches}, the Rust spawned {spawned}"
            ));
        }
        for seen in &launches {
            if !seen.monitor_attached {
                problems.push("the spawn ran before the monitor was attached (51-23)".to_string());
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
                    Path::new(&text_of(&run.home, &start["bottleDir"])),
                    Path::new(&text_of(&run.home, &start["installPath"])),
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
                    problems
                        .push("monitor: the recording's monitor is not a bridge one".to_string());
                }
            }
            (0, None) => {}
            (recorded, found) => problems.push(format!(
                "monitor: the recording started {recorded}, the Rust has {} attached",
                usize::from(found.is_some())
            )),
        }

        // The sidecar was told the launcher is spawned, for a launch with an arm set; a plain bridge launch is told nothing.
        // An in-process launch is told nothing: its reactions hear of the spawn themselves.
        let want: Vec<Value> = if arms_any && !run.mode.in_process() {
            vec![json!({ "event": "spawned", "monitored": starts.len() == 1 })]
        } else {
            Vec::new()
        };
        hold_events(&at, &events, &want, problems);

        // The cfg files, as recorded: the same paths, the same lines (the secret is the helper's own).
        let cfgs = cfg_files_under(run.home.path());
        let recorded_cfgs: BTreeSet<String> = result["cfg"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .map(|c| text_of(&run.home, &c["path"]))
            .collect();
        if cfgs.iter().cloned().collect::<BTreeSet<_>>() != recorded_cfgs {
            problems.push(format!(
                "cfg files: recorded {} paths, the Rust wrote {}",
                recorded_cfgs.len(),
                cfgs.len()
            ));
        }
        for recorded in result["cfg"].as_array().cloned().unwrap_or_default() {
            let path = text_of(&run.home, &recorded["path"]);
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

        // A launch that is only a launch ends here: the monitor ends silently and the session ends, so nothing is left held.
        if cleanup {
            if let Some(handle) = handle {
                handle.cancel();
            }
            if let Some(generation) = generation {
                ctx.registry.end_if_current(&app_id, generation);
            }
        }
    } else {
        if !launches.is_empty() {
            problems.push(format!(
                "a launch that did not start spawned {} wine launcher(s)",
                launches.len()
            ));
        }
        if !events.is_empty() {
            problems.push(format!(
                "a launch that did not start sent {} event(s)",
                events.len()
            ));
        }
        if fires && run.rig.deadline_states() != json!([{ "key": app_id, "state": "fired" }]) {
            problems.push(format!(
                "deadlines: {}, the recording's deadline fired",
                run.rig.deadline_states()
            ));
        }
        if !fires {
            let cfgs = cfg_files_under(run.home.path());
            if !cfgs.is_empty() {
                problems.push(format!("a cfg file was written: {} file(s)", cfgs.len()));
            }
        }
        let live = ctx.registry.live_app_ids();
        if !live.is_empty() {
            problems.push(format!("sessions left registered: {live:?}"));
        }
    }
    if let Err(found) = run.scripted.finish() {
        problems.extend(found);
    }
    Some(LaunchOut {
        head,
        gate,
        arms_any,
        started: answer.started,
        generation: answer.generation,
        app_id,
    })
}

/// Everything a driven case carries from one step to the next.
struct Drive {
    app_id: String,
    /// The generation of each launch, in order (`session` of a recorded step indexes it).
    generations: Vec<Generation>,
    /// The arm of the case's launch (the first step's `opts`).
    without_steam: bool,
    arms_any: bool,
    /// Every session event the case has sent, in order.
    events: Vec<Value>,
}

/// Replays one follow-up step of a driven case: what the monitor, the wine child or the clock did after the launch
/// returned. The monitor's callbacks are fired by hand, as the TypeScript rig fired its fake monitor's, over the session's
/// real wiring ([`SessionEvents`]); the wine child's exit is delivered through [`ReplayWine`].
async fn drive_step(
    run: &Run,
    case: &Case,
    step: &Step,
    index: usize,
    drive: &mut Drive,
    problems: &mut Vec<String>,
) {
    let ctx = &run.ctx;
    let at = format!("{} step {index} ({})", case.id, step.op());
    let input = step.input();
    let app_id = drive.app_id.clone();
    let (loaded, residue_kinds) = if run.mode.in_process() {
        (step.clone(), Vec::new())
    } else {
        strip_residue(step)
    };
    run.scripted.begin(&loaded);
    run.timeline.take_late();
    run.timeline.take_order();
    if let Some(ms) = input["afterMs"].as_u64() {
        tokio::time::advance(Duration::from_millis(ms)).await;
        settle().await;
    }
    let generation = match input["session"].as_u64() {
        Some(session) => drive.generations.get(session as usize).copied(),
        None => drive.generations.last().copied(),
    };
    let Some(generation) = generation else {
        problems.push(format!("{at}: no launch to drive"));
        return;
    };
    let current = ctx.registry.is_current(&app_id, generation);
    let held_before = current && ctx.registry.launch_bottle(&app_id).is_some();
    let events = SessionEvents::new(ctx.clone(), &app_id, generation);
    let lister_before = run.lister.calls();
    let recorded = step.result();
    let mut want_events: Vec<Value> = Vec::new();
    let mut launcher_exited_asked = false;
    let mut server_pid: Option<Option<String>> = None;
    let fired_handle = ctx.registry.monitor_of(&app_id, generation);

    match step.op() {
        "monitorFirstMatch" => {
            events.on_first_match();
            if current && drive.arms_any {
                want_events.push(json!({ "event": "first-match" }));
            }
        }
        op @ ("monitorGameGone" | "monitorLauncherExitedBeforeMatch") => {
            let reason = if op == "monitorGameGone" {
                StopReason::GameGone
            } else {
                StopReason::LauncherExitedBeforeMatch
            };
            events.on_stopped(reason);
            if current && drive.arms_any {
                want_events.push(json!({
                    "event": "stopped",
                    "reason": reason.as_str(),
                    "endedOnItsOwn": held_before,
                }));
            }
        }
        op @ ("wineSettles" | "wineRejects") => {
            let session = input["session"].as_u64().map(|s| s as usize);
            let delivered = if op == "wineSettles" {
                let code = input["code"].as_i64().and_then(|c| i32::try_from(c).ok());
                run.wine.settle(session, code)
            } else {
                run.wine.reject(session)
            };
            if !delivered {
                problems.push(format!("{at}: the wine child had already ended"));
            }
            if current && drive.arms_any {
                if op == "wineSettles" {
                    let mut event = json!({ "event": "launcher-settled" });
                    if let Some(code) = input["code"].as_i64() {
                        event["wrapperCode"] = json!(code);
                    }
                    want_events.push(event);
                } else {
                    want_events
                        .push(json!({ "event": "launch-failed", "failure": "wine-launch-failed" }));
                }
            }
            launcher_exited_asked = true;
        }
        "monitorServerGone" => {
            // The production watch of the session, driven by hand as the TypeScript rig drove its server watch: the lookup
            // names the server (one `observe` reap), and a server named is declared gone (one `all` reap, only while the
            // session stands).
            let watch = BridgeServerWatch::new(
                ctx.engine.clone(),
                ctx.registry.clone(),
                ctx.shutdown.clone(),
                &app_id,
                generation,
                &format!("GameLibSteamBridge-{app_id}"),
            );
            match watch {
                Some(watch) => {
                    let pid = watch.lookup().await;
                    match pid {
                        Ok(pid) => {
                            if let Some(pid) = &pid {
                                if let Err(word) = watch.on_gone(pid) {
                                    problems.push(format!("{at}: the gone action failed: {word}"));
                                }
                            }
                            server_pid = Some(pid);
                        }
                        Err(word) => problems.push(format!("{at}: the lookup failed: {word}")),
                    }
                }
                None => problems.push(format!("{at}: the bottle is not the app's own")),
            }
        }
        "deadlineFires" => {
            run.rig.fire(&app_id);
        }
        other => problems.push(format!("{at}: an op this replay does not know: {other}")),
    }
    quiesce(run).await;
    flush_frames(run);

    // The launcher-exit check: the recorded `launcherExited` is the monitor being asked for one listing.
    let asked = run.lister.calls() - lister_before;
    let recorded_events = recorded["monitorEvents"].clone();
    let want_monitor_events = match step.op() {
        "deadlineFires" => json!([format!("stop {app_id}")]),
        _ if launcher_exited_asked && asked == 1 => json!(["launcherExited"]),
        _ => json!([]),
    };
    if recorded_events != want_monitor_events {
        problems.push(format!(
            "{at}: the monitor was told {want_monitor_events}, the recording holds {recorded_events}"
        ));
    }
    if step.op() == "deadlineFires" {
        if fired_handle.as_ref().is_none_or(|h| h.phase().is_some()) {
            problems.push(format!("{at}: the fired deadline left the monitor live"));
        }
        if recorded["fired"] != json!(true)
            || run.rig.deadline_states().as_array().and_then(|s| s.last())
                != Some(&json!({ "key": app_id, "state": "fired" }))
        {
            problems.push(format!("{at}: the deadline did not fire as recorded"));
        }
    }
    if let Some(pid) = server_pid {
        if recorded["serverPid"] != json!(pid) {
            problems.push(format!(
                "{at}: the server pid is {pid:?}, the recording holds {}",
                recorded["serverPid"]
            ));
        }
    }

    // The settle the session scheduled, the launch record and the engine selection, after the step.
    let settles = run.rig.take_settles();
    if recorded["settles"] != Value::Array(settles.clone()) {
        problems.push(format!(
            "{at}: settles {}, the recording holds {}",
            Value::Array(settles),
            recorded["settles"]
        ));
    }
    let record_held = ctx.registry.launch_bottle(&app_id).is_some();
    if recorded["state"]["launchRecordHeld"] != json!(record_held) {
        problems.push(format!(
            "{at}: launchRecordHeld {record_held}, the recording holds {}",
            recorded["state"]["launchRecordHeld"]
        ));
    }
    let selection = run.rig.selection_name().is_some();
    if recorded["state"]["engineSelection"].is_null() == selection {
        problems.push(format!(
            "{at}: the engine selection is {}, the recording holds {}",
            if selection { "held" } else { "cleared" },
            recorded["state"]["engineSelection"]
        ));
    }

    // What the sidecar was told, and the notice the residue would make of it.
    let sent = take_events(run, &at, &app_id, Some(generation), problems);
    // An in-process session sends the sidecar no event: the notice is the Rust reactions' own, held by `finish` below.
    if run.mode.in_process() {
        want_events.clear();
    }
    hold_events(&at, &sent, &want_events, problems);
    drive.events.extend(sent.iter().cloned());
    let notices = residue_notices(drive.without_steam, &sent, &drive.events);
    if !run.mode.in_process() && notices != residue_kinds {
        problems.push(format!(
            "{at}: the residue would report {notices:?} from the session events, the recording holds {residue_kinds:?}"
        ));
    }
    if let Err(found) = run.scripted.finish() {
        problems.extend(found.into_iter().map(|p| format!("{at}: {p}")));
    }
}

/// Replays one case through the Rust op on a paused current-thread runtime: its `launch` step, then every step the
/// TypeScript rig drove after it.
fn replay_case(case: &Case) -> Replayed {
    replay_case_in(case, Mode::Wire)
}

/// [`replay_case`] in `mode`.
fn replay_case_in(case: &Case, mode: Mode) -> Replayed {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .start_paused(true)
        .build()
        .expect("build the paused runtime");
    runtime.block_on(async {
        let steps = case.steps();
        let mut problems = Vec::new();
        let mut head = Vec::new();
        let mut gate = Vec::new();
        if steps.is_empty() || steps[0].op() != "launch" {
            problems.push("a replayed case starts with a `launch` step".to_string());
            return Replayed {
                head,
                gate,
                problems,
            };
        }
        let run = run_for(case, mode);
        let driven = steps.len() > 1;
        let opts = steps[0].input()["opts"].clone();
        let mut drive = Drive {
            app_id: String::new(),
            generations: Vec::new(),
            without_steam: opts["withoutSteam"].is_object(),
            arms_any: false,
            events: Vec::new(),
        };
        for (index, step) in steps.iter().enumerate() {
            match step.op() {
                "launch" | "playAgain" => {
                    if step.op() == "playAgain" {
                        if let Some(ms) = step.input()["afterMs"].as_u64() {
                            tokio::time::advance(Duration::from_millis(ms)).await;
                            settle().await;
                        }
                    }
                    let Some(out) =
                        launch_step(&run, case, step, index, !driven, &mut problems).await
                    else {
                        break;
                    };
                    if index == 0 {
                        head = out.head;
                        gate = out.gate;
                    }
                    drive.app_id = out.app_id;
                    if let Some(generation) = out.generation.filter(|_| out.started) {
                        drive.generations.push(generation);
                    }
                    drive.arms_any = out.arms_any;
                    if !out.started {
                        break;
                    }
                }
                _ => drive_step(&run, case, step, index, &mut drive, &mut problems).await,
            }
        }

        // The case is over. A second child's late exit changes nothing: the first launch's wine child ends after the
        // second Play superseded it, and the session of the second is untouched (T-96.2-20).
        if run.wine.children() >= 2 {
            let app_id = drive.app_id.clone();
            let newest = drive.generations.last().copied();
            run.scripted.begin(&Step { value: json!({}) });
            let delivered = run.wine.settle(Some(0), Some(0));
            quiesce(&run).await;
            flush_frames(&run);
            if !delivered {
                problems.push("the first wine child had already ended".to_string());
            }
            if newest.is_none_or(|g| {
                !run.ctx.registry.is_current(&app_id, g)
                    || run.ctx.registry.launch_bottle(&app_id).is_none()
            }) {
                problems
                    .push("a superseded session's late exit touched the new session".to_string());
            }
            if !run.sidecar.take().is_empty() {
                problems
                    .push("a superseded session's late exit sent the sidecar a frame".to_string());
            }
            if let Err(found) = run.scripted.finish() {
                problems.extend(
                    found
                        .into_iter()
                        .map(|p| format!("a superseded session's late exit: {p}")),
                );
            }
        }
        if driven {
            stop_all_monitors(&run.ctx);
            for generation in &drive.generations {
                run.ctx.registry.end_if_current(&drive.app_id, *generation);
            }
        }
        let live = run.ctx.registry.live_app_ids();
        if !live.is_empty() {
            problems.push(format!("sessions left registered: {live:?}"));
        }
        let holding = run.ctx.shutdown.drain(Duration::ZERO);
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
fn every_recorded_case_is_head_only_or_replayed_and_the_head_cases_hold_no_op_channel() {
    let cases = family();
    let named = |names: &[&str]| -> Vec<String> { names.iter().map(|n| id_of(n)).collect() };
    let head: Vec<String> = named(HEAD_ONLY);
    let replayed: Vec<String> = named(REPLAYED);

    assert_eq!(
        HEAD_ONLY.len(),
        HEAD_ONLY_CASES,
        "HEAD_ONLY_CASES counts HEAD_ONLY"
    );
    assert_eq!(REPLAYED.len(), REPLAYED_CASES);

    let mut all: Vec<&String> = head.iter().chain(&replayed).collect();
    all.sort();
    let before = all.len();
    all.dedup();
    assert_eq!(all.len(), before, "a case is in both sets");
    let recorded: Vec<String> = cases.iter().map(|c| c.id.clone()).collect();
    for id in &all {
        assert!(recorded.contains(id), "{id} is listed but not recorded");
    }
    for id in &recorded {
        assert!(
            all.contains(&id),
            "{id} is recorded but is in neither HEAD_ONLY nor REPLAYED"
        );
    }

    // The head-only cases hold no op-owned channel; every replayed case holds one, and its first is the ensure.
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

    // The steps: every recorded one is accounted as head-only or replayed, and the ops are the recorded ones.
    let steps_of = |names: &mut dyn Iterator<Item = &str>| -> usize {
        names.map(|n| case_named(&cases, n).steps().len()).sum()
    };
    let head_steps = steps_of(&mut HEAD_ONLY.iter().copied());
    let replayed_steps = steps_of(&mut REPLAYED.iter().copied());
    assert_eq!(head_steps, 13, "each head-only case is one step");
    assert_eq!(replayed_steps, STEPS_REPLAYED);
    assert_eq!(
        replayed_steps + head_steps,
        STEPS_TOTAL,
        "STEPS_REPLAYED plus the head-only steps is every step the family records"
    );
    assert_eq!(
        cases.iter().map(|c| c.steps().len()).sum::<usize>(),
        STEPS_TOTAL,
        "the family holds {STEPS_TOTAL} steps"
    );
    let mut ops: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    for case in &cases {
        for step in case.steps() {
            *ops.entry(step.op().to_string()).or_default() += 1;
        }
    }
    let want: std::collections::BTreeMap<String, usize> = OPS
        .iter()
        .map(|(op, count)| (op.to_string(), *count))
        .collect();
    assert_eq!(ops, want, "the family records exactly these ops");
    assert_eq!(OPS.iter().map(|(_, n)| n).sum::<usize>(), STEPS_TOTAL);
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
    assert_eq!(steps_replayed, STEPS_REPLAYED);
    report(FAMILY, REPLAYED.len(), REPLAYED_CASES);
    // How the family is accounted, past libtest's capture.
    common::print_line(&format!(
        "launch_flow accounted: head-only {HEAD_ONLY_CASES} replayed {} cases, {steps_replayed} steps (+ {} head-only = {STEPS_TOTAL}) of {} cases",
        REPLAYED.len(),
        HEAD_ONLY_CASES,
        cases.len()
    ));
}

/// The without-Steam cases in process (97.2-08): the recording is held with its residue notices in it, so the Rust reactions
/// must make the recorded `steampoll_next_notice_seq` call and `steamRequestNotice` frame themselves, and send the sidecar
/// no event.
#[test]
fn the_without_steam_cases_replay_in_process_with_the_rust_reactions_making_the_recorded_notices() {
    let cases = family();
    let mut failures = Vec::new();
    for name in IN_PROCESS_CASES {
        let case = case_named(&cases, name);
        // The recording really holds the residue's notice (the case would prove nothing without it).
        let held = case.steps().iter().any(|s| {
            s.rust()
                .iter()
                .any(|c| c["channel"] == json!(RESIDUE_NOTICE_SEQ))
                && s.emits()
                    .iter()
                    .any(|e| e["channel"] == json!(RESIDUE_NOTICE_FRAME))
        });
        assert!(held, "{name} records no residue notice");
        for problem in replay_case_in(case, Mode::InProcess).problems {
            failures.push(format!("{}: {problem}", case.id));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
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

/// The recorded calls of step `step` of `case`, as a mutable array.
fn rust_of(value: &mut Value, step: usize) -> &mut Vec<Value> {
    value["steps"][step]["rust"].as_array_mut().unwrap()
}

#[test]
fn a_tampered_exit_reaction_fails_the_replay_naming_what_differs() {
    let cases = family();
    let own = case_named(&cases, "game-starts-then-exits-on-its-own");

    // The replay is not vacuous: the untouched case passes.
    assert!(replay_case(own).problems.is_empty());

    // A reaction the recording does not hold (the helper's stop), and one the Rust must make and the recording holds.
    let found = replay_case(&tampered(own, |v| {
        rust_of(v, 2).retain(|c| c["channel"] != json!("steambridge_helper_stop"));
    }))
    .problems;
    assert!(
        found.iter().any(|p| p.contains("steambridge_helper_stop")),
        "{found:?}"
    );
    // The order: the ledger mark before the selection clear.
    let found = replay_case(&tampered(own, |v| rust_of(v, 2).swap(1, 2))).problems;
    assert!(
        !found.is_empty(),
        "an order the recording does not hold is caught"
    );
    // The settle: a self-exit schedules it once, with the bottle's name and the 6 s delay.
    let found = replay_case(&tampered(own, |v| {
        v["steps"][2]["result"]["settles"][0]["delayMs"] = json!(1000)
    }))
    .problems;
    assert!(found.iter().any(|p| p.contains("settles")), "{found:?}");
    let found = replay_case(&tampered(own, |v| {
        v["steps"][2]["result"]["settles"] = json!([])
    }))
    .problems;
    assert!(found.iter().any(|p| p.contains("settles")), "{found:?}");
    // The state after the exit: the record is released and the selection cleared.
    let found = replay_case(&tampered(own, |v| {
        v["steps"][2]["result"]["state"]["launchRecordHeld"] = json!(true)
    }))
    .problems;
    assert!(
        found.iter().any(|p| p.contains("launchRecordHeld")),
        "{found:?}"
    );
}

#[test]
fn a_tampered_notice_wine_exit_or_event_fails_the_replay_naming_what_differs() {
    let cases = family();

    // The exited-before-start notice: due for a nonzero code and for a signal, skipped for code 0.
    let abnormal = case_named(&cases, "launcher-exits-before-any-match");
    let found = replay_case(&tampered(abnormal, |v| {
        v["steps"][2]["emits"] = json!([]);
        v["steps"][2]["notifies"] = json!([]);
    }))
    .problems;
    assert!(found.iter().any(|p| p.contains("emits")), "{found:?}");
    let clean = case_named(
        &cases,
        "launcher-exits-cleanly-before-any-match-says-nothing",
    );
    let found = replay_case(&tampered(clean, |v| {
        v["steps"][1]["input"]["code"] = json!(1)
    }))
    .problems;
    assert!(found.iter().any(|p| p.contains("emits")), "{found:?}");

    // The rejected launcher: the mark and the setup frame are the plain bridge launch's.
    let rejects = case_named(&cases, "wine-launch-rejects");
    let found = replay_case(&tampered(rejects, |v| {
        rust_of(v, 1).retain(|c| c["channel"] != json!("steamlib_bridge_failed"));
    }))
    .problems;
    assert!(
        found.iter().any(|p| p.contains("steamlib_bridge_failed")),
        "{found:?}"
    );
    let found = replay_case(&tampered(rejects, |v| v["steps"][1]["emits"] = json!([]))).problems;
    assert!(
        found
            .iter()
            .any(|p| p.starts_with("emits:") || p.contains("emits")),
        "{found:?}"
    );

    // A without-Steam launch's notice is the residue's: told by event, never a mark.
    let direct_rejects = case_named(
        &cases,
        "without-steam-wine-launch-rejects-does-not-poison-the-bridge",
    );
    let found = replay_case(&tampered(direct_rejects, |v| {
        rust_of(v, 1).push(json!({
            "channel": "steamlib_bridge_failed",
            "args": [{ "appId": "206060", "op": "mark" }],
            "reply": { "bridgeFailed": true }
        }));
    }))
    .problems;
    assert!(
        found.iter().any(|p| p.contains("steamlib_bridge_failed")),
        "{found:?}"
    );
    let found = replay_case(&tampered(direct_rejects, |v| {
        v["steps"][1]["emits"][0]["args"][0]["kind"] = json!("direct-launch-needs-steam")
    }))
    .problems;
    assert!(
        found.iter().any(|p| p.contains("the residue would report")),
        "{found:?}"
    );

    // The early exit window: a without-Steam game that played 10 minutes is no early exit, one gone in 3 s is.
    let early = case_named(&cases, "without-steam-early-exit-reported");
    let found = replay_case(&tampered(early, |v| {
        v["steps"][2]["input"]["afterMs"] = json!(600000)
    }))
    .problems;
    assert!(
        found.iter().any(|p| p.contains("the residue would report")),
        "{found:?}"
    );
    let long = case_named(&cases, "without-steam-long-session-reports-nothing");
    let found = replay_case(&tampered(long, |v| {
        v["steps"][2]["input"]["afterMs"] = json!(3000)
    }))
    .problems;
    assert!(
        found.iter().any(|p| p.contains("the residue would report")),
        "{found:?}"
    );

    // The launcher's end after the game matched leaves the deadline alone: a recorded cancel here is caught.
    let matched = case_named(
        &cases,
        "launcher-exit-after-the-game-matched-leaves-the-deadline-alone",
    );
    let found = replay_case(&tampered(matched, |v| {
        rust_of(v, 2).push(json!({
            "channel": "engine_deadline_cancel",
            "args": [{ "key": "206060", "reason": "launcher-exited" }],
            "reply": true
        }));
    }))
    .problems;
    assert!(
        found.iter().any(|p| p.contains("engine_deadline_cancel")),
        "{found:?}"
    );
}

#[test]
fn a_superseded_session_and_a_replaced_record_change_nothing_and_a_tampered_recording_of_them_fails(
) {
    let cases = family();
    let second = case_named(&cases, "superseded-by-a-second-play");
    assert!(replay_case(second).problems.is_empty());
    // The first launch's deadline is superseded by the engine with no cancel: a recorded one is caught.
    let found = replay_case(&tampered(second, |v| {
        rust_of(v, 1).push(json!({
            "channel": "engine_deadline_cancel",
            "args": [{ "key": "206060", "reason": "launch-error" }],
            "reply": true
        }));
    }))
    .problems;
    assert!(
        found.iter().any(|p| p.contains("engine_deadline_cancel")),
        "{found:?}"
    );

    // The superseded session's server gone is ignored: a recorded second reap (the `all` one) is never made.
    let replaced = case_named(
        &cases,
        "headless-server-gone-after-the-record-is-replaced-is-ignored",
    );
    assert!(replay_case(replaced).problems.is_empty());
    let found = replay_case(&tampered(replaced, |v| {
        let call = json!({
            "channel": "engine_bottle_reap_survivors",
            "args": [{ "bottleName": "GameLibSteamBridge-206060", "scope": "all" }],
            "reply": { "found": [], "terminated": 0, "killed": 0, "kept": [] }
        });
        rust_of(v, 3).push(call);
    }))
    .problems;
    assert!(
        found
            .iter()
            .any(|p| p.contains("engine_bottle_reap_survivors")),
        "{found:?}"
    );

    // The headless session that stands reaps once the server is confirmed gone, and ends normally after.
    let headless = case_named(&cases, "headless-wineserver-gone-ends-the-session");
    assert!(replay_case(headless).problems.is_empty());
    let found = replay_case(&tampered(headless, |v| {
        rust_of(v, 2).pop();
    }))
    .problems;
    assert!(
        found
            .iter()
            .any(|p| p.contains("engine_bottle_reap_survivors")),
        "{found:?}"
    );
}

#[test]
fn a_deadline_that_fires_after_the_spawn_runs_the_recorded_effects_and_leaves_the_session_ended() {
    let cases = family();
    let fired = case_named(
        &cases,
        "deadline-fires-after-the-wine-launch-before-first-match",
    );
    assert!(replay_case(fired).problems.is_empty());
    // The dialog is the deadline's own: a recording without it is caught.
    let found = replay_case(&tampered(fired, |v| {
        v["steps"][1]["emits"].as_array_mut().unwrap().pop();
    }))
    .problems;
    assert!(found.iter().any(|p| p.contains("emits")), "{found:?}");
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
