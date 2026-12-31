//! The `launch_head` family (97-01) replayed through the Rust launch head, `head::run` (97-10, SC3), held to the goldens
//! `steamBridgeLaunchHead.oracle.test.ts` recorded from `gameBridgeLaunchGate.ts`, `gameBridgeLaunch.ts` and
//! `gameBridgeWineLaunch.ts`.
//!
//! **What a recorded step is.** One Play over the head rig: every `rust` entry is a `rustInvoke` the TypeScript head made, in
//! order. The replay runs `head::run` over the scripted ports (`tests/head_ports`): [`ReplayHeadOps`] (the settle cancel, the
//! running flag, the exe resolve, the placement, the failed mark, the launch op), [`ReplayEngine`] and [`ReplaySettings`] (97-09),
//! [`ReplayNoticePorts`] and [`ReplayKnownFixPorts`] (97-07, 97-08), the scripted PE scans and `.bridge` store of
//! [`Scripted`], and the two seams. [`Scripted::finish`] holds the whole step to the recording: every call in order with its
//! arguments, the frames, the bus events and the toasts, and a recorded call the head never made is a problem by channel. The
//! launch op's input is held by [`launch_input_problems`]: it must decode through `decode_launch_input`, stay within GameLib's
//! own paths (`within_paths`) and equal the recorded payload.
//!
//! The head never reads `result.answer` to decide anything; the replay compares the outcome to it afterwards. The step's
//! `wineCommands` (the commands the known fixes ran themselves), `windowRaises` and `bridgeRecord` (the `.bridge` record the
//! head left) are held to the result too.
//!
//! **The DRM seam's skips** (97.1 replays what is behind it): in `drm-arm-taken` the head's own part ends at the seam. The seam
//! receives the `DrmSetupArgs` the recording's `drmLaunchSetup` input names, and the recorded calls behind it
//! ([`DRM_SEAM_CHANNELS`]: the marker reconcile, the CrossOver preflight, the session-phase read and the bottle prepare) and its
//! frames and toast are the seam's: they are taken out of the recording without being held to, and the recorded dialog and toast
//! are sent in the seam's place. The case's `windowRaises` is not held either (the dialog's window raise is the seam's).
//!
//! **Seam translations** (not behaviour deltas):
//! - a TCP launch's `drmLaunchSetup` call (`result.drmSetups`) is not made: its one effect on the TCP arm, ending a stale DRM
//!   runner, is the registry's clear, so only the DRM arm's `drmSetups` is held;
//! - the overlay's TCP preparation: every case but the `overlay-on-*` ones had the overlay off, so [`ReplayOverlaySeam`] answers
//!   the settings unchanged and takes the one call the TypeScript's preparation made (`steambridge_bottle_stop`, recorded only
//!   when the engine is CrossOver) with the arguments the head's request implies. An `overlay-on-*` case (97.2-05) runs the
//!   production [`ProdOverlaySeam`] over the head's own ports: the CrossOver locator, the wineserver end and the in-app push
//!   are the recorded `rust` entries (taken in order through [`Scripted`], so they are held against the head's own calls), the
//!   stored choice, the known fix and the bridge settings are read as production reads them over the case's fake HOME, and
//!   the clone core's tool runs are held to the recorded `result.overlayTools` (argv, bound and reply, in order). The seam is
//!   handed the three overlay dylibs of the case's world and the pinned clock, so the wine log's path is the recorded one;
//! - the recorder's rig held no catalogue, so its toasts and dialogs carry the catalogue key (`echoing_keys`), as `head_engine`;
//! - the recording keeps the settings' `false` flags (`autoInstallDxvk: false`) the Rust view omits: both sides are compared
//!   without them;
//! - the recorded scripted op never began a session, so the running flag a run ends on is `clear` (`session_live` is false);
//! - the TypeScript fabricated a `steam_metadata` entry for an app that had none (`getOrCreateEntryForWrite`); the Rust never
//!   creates one (the library owner does), so the replay seeds the empty entry the owner would hold before it compares the
//!   `.bridge` record;
//! - the via-Steam fallback of a without-Steam launch that needs Steam (`steamlaunch_play`) is the 97.3 terminal's, taken out of
//!   the recording before the run.
//!
//! **Not replayed through the head** (97-06's verdict and the route own them, the recording holds no head call): the three
//! `without-steam` cases that end in the verdict or the route before the head runs ([`NO_HEAD`]); each is held to hold nothing
//! the head would have called, so a recording that grew a head call fails here instead of passing unseen.
//!
//! Logs (`result.logs`) are not compared: every TypeScript line names a function and the paths of files; the Rust names an appId
//! and a word and never a path (T-28-04), the same stance as `golden_launch_flow.rs`.
//!
//! **Deltas** (`launch_head/deltas.json`, [`DELTAS`]): where the Rust head differs from a recording on purpose, the case is named
//! here and in the file with its reason. A delta is never a re-record.
//!
//! One case also changes what a player reads (95 IN-05, quick 261223-ib9): [`common::BOTTLE_BUSY_CASE`] recorded the
//! shared-bottle text for a busy bottle, which told the player to reinstall. [`common::with_bottle_busy_delta`] puts the
//! bottle-busy key and tag in a clone of the recorded step before the replay.
//!
//! Unix only: a recorded path is `/`-separated.
#![cfg(unix)]

mod common;
mod head_ports;

use std::collections::BTreeSet;
use std::fs;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;

use common::overlay_steps::{seed_clone_tree, Recorder};
use common::{build_ctx, load_family, report, Case, FakeHome, Scripted, Step};
use gamelib_core::clock::SystemClock;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform};
use gamelib_i18n::Catalog;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_steambridge::head::ports::{DrmSeam, HeadOps, SettingsSource};
use gamelib_steambridge::head::run::{run, HeadCtx, HeadOptions, HeadOutcome, InFlight};
use gamelib_steambridge::head::settings::RunnerRegistry;
use gamelib_store::host::StoreHost;
use head_ports::{
    crossover_wine_fixture, engine_ctx, overlay_seam, wine_ok, OverlayRigParts, ReplayConnectivity,
    ReplayDrmSeam, ReplayEngine, ReplayHeadOps, ReplayKnownFixPorts, ReplayLog, ReplayNoticePorts,
    ReplaySettings,
};
use serde_json::{json, Value};

const FAMILY: &str = "launch_head";

/// The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count of the
/// family: every case is replayed, through the head or, for [`NO_HEAD`], held to hold no head call.
const LAUNCH_HEAD_FLOOR: usize = 56;

/// The tracer: one TCP Play from the gate to the launch op.
const TRACER: &str = "launch_head--tcp-plain-plays";

/// The game's title in the head rig.
const TITLE: &str = "Launch Fixture";

/// GameLib's app folder in the head rig (the recorded `drmSetups.appFolder`).
const APP_FOLDER: &str = "Library/Application Support/GameLib";

/// The known-fix layer's app folder in the rig, where the recorder's profile put the local fixes.
const FIX_APP_FOLDER: &str = "Library/Application Support/GameLib/appData/GameLib";

/// The cases the verdict and the route answer before the head runs, with the reason.
const NO_HEAD: [(&str, &str); 3] = [
    (
        "launch_head--without-steam-fallback-hands-back-a-route",
        "the route handed back is the via-Steam launch (`steamlaunch_play`); no head step ran",
    ),
    (
        "launch_head--without-steam-once-does-not-qualify",
        "a once-only route does not qualify for a direct launch: the verdict (97-06) answers before the head",
    ),
    (
        "launch_head--without-steam-verdict-does-not-apply-uses-steam",
        "the direct-launch verdict does not apply: the route is the via-Steam launch, no head step ran",
    ),
];

/// The cases the Rust head differs from on purpose: every case whose recording leaves a `.bridge` record for an app the seed
/// gave no `steam_metadata` entry (see the module doc). `deltas.json` names exactly these, and the replay computes the same set
/// from the recordings ([`computed_deltas`]).
const DELTAS: [&str; 36] = [
    "launch_head--ceg-refused",
    "launch_head--dll-override-overlooting",
    "launch_head--drm-arm-taken",
    "launch_head--engine-builtin-dxvk-failed-continues",
    "launch_head--engine-builtin-when-crossover-missing",
    "launch_head--engine-crossover-restore-dxvk-failed",
    "launch_head--engine-offline-crossover-missing-refused",
    "launch_head--engine-override-unavailable",
    "launch_head--engine-prepare-bottle-busy",
    "launch_head--engine-prepare-marker-newer",
    "launch_head--engine-prepare-other-reason-refuses-silently",
    "launch_head--engine-prepare-shared-bottle",
    "launch_head--engine-record-decision-rejects-still-launches",
    "launch_head--engine-selection-rejected",
    "launch_head--head-step-throws-reports-launch-failed",
    "launch_head--in-flight-join",
    "launch_head--known-fix-env-and-launch-args",
    "launch_head--known-fix-exe-override-applied",
    "launch_head--known-fix-exe-override-missing-ignored",
    "launch_head--known-fix-run-in-prefix-runs-a-wine-command",
    "launch_head--known-fix-shim-lines-in-helper",
    "launch_head--known-fix-winetricks-verb",
    "launch_head--no-steam-api-direct",
    "launch_head--offline-uses-stored-target",
    "launch_head--op-not-started",
    "launch_head--op-rejects",
    "launch_head--per-game-env-replaces-a-global-entry",
    "launch_head--placed-miss-launches-with-every-shim-path",
    "launch_head--placed-persists-scan-verdict",
    "launch_head--shim-not-built-x86-reads-as-refresh-failed",
    "launch_head--shim-refresh-failed",
    "launch_head--shim-reply-malformed-reads-as-refresh-failed",
    "launch_head--tcp-plain-plays",
    "launch_head--win64-no-shim",
    "launch_head--withheld-direct",
    "launch_head--without-steam-applies",
];

/// Runs `future` to its end on a current-thread runtime.
fn block_on<F: Future>(future: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("build the test runtime")
        .block_on(future)
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn channel_of(entry: &Value) -> &str {
    entry["channel"].as_str().unwrap_or_default()
}

fn recorded<'a>(entries: &'a [Value], channel: &str) -> Vec<&'a Value> {
    entries
        .iter()
        .filter(|e| channel_of(e) == channel)
        .collect()
}

/// What the recording held of the global settings and of CrossOver's wine, which a seed does not carry (the rig held them in
/// memory): the global settings are the `fallbackSettings` of the bottle prepare, and CrossOver's wine is the wine installation
/// the CrossOver `crossoverSettings` or the launch settings were recorded with. A launch refused before the engine holds
/// neither, and CrossOver's wine is then the fixture's.
fn recorded_settings_inputs(entries: &[Value]) -> (Value, Option<Value>) {
    let prepares = recorded(entries, "engine_bottle_prepare");
    let launches = recorded(entries, "steambridge_launch");
    let global = prepares
        .first()
        .map_or_else(|| json!({}), |p| p["args"][0]["fallbackSettings"].clone());
    let crossover = prepares
        .iter()
        .find_map(|p| p["args"][0].get("crossoverSettings"))
        .map(|s| s["wineVersion"].clone())
        .or_else(|| {
            launches.first().and_then(|launch| {
                let wine = &launch["args"][0]["redistSettings"]["wineVersion"];
                (wine["type"] == json!("crossover")).then(|| wine.clone())
            })
        })
        .or_else(|| (prepares.is_empty() && launches.is_empty()).then(crossover_wine_fixture));
    (global, crossover)
}

/// A known-fix context over `home`: the bundled fixes in place, the local layer where the recorder's profile put it.
fn known_fix_ctx(home: &FakeHome, log: &Arc<ReplayLog>) -> KnownFixCtx {
    let root = home.path().to_path_buf();
    let app_folder = root.join(FIX_APP_FOLDER);
    let engine = EngineCtx::new(
        Arc::new(StoreHost::new()),
        Arc::new(SystemClock),
        Platform::Mac,
        EnginePaths {
            tools_path: app_folder.join("tools"),
            user_data: root
                .join("Library")
                .join("Application Support")
                .join("GameLib"),
            app_folder,
            user_home: root.clone(),
            temp: root.join("tmp"),
        },
        Shutdown::new(),
    )
    .with_log(log.clone());
    KnownFixCtx::new(
        Arc::new(engine),
        Some(repo_root().join("public").join("fixes")),
        "https://relay.test",
        "0.0.0",
    )
}

// ---------------------------------------------------------------------------------------------
// The rig
// ---------------------------------------------------------------------------------------------

/// One case's head over its scripted ports.
struct Rig {
    home: FakeHome,
    scripted: Arc<Scripted>,
    ops: Arc<ReplayHeadOps>,
    drm: Arc<ReplayDrmSeam>,
    notices: Arc<ReplayNoticePorts>,
    known: Arc<ReplayKnownFixPorts>,
    ctx: Arc<HeadCtx>,
    app_id: String,
    step: Step,
    /// The clone core's tool runs an `overlay-on-*` case's seam made (its own recorder); `None` for the other cases.
    overlay_tools: Option<Arc<Recorder>>,
}

fn rig(case: &Case) -> Rig {
    let home = FakeHome::for_case(case);
    seed_clone_tree(case, &home);
    let scripted = Scripted::new(case, &home);
    let mut step = case.steps().remove(0);
    if case.id == common::BOTTLE_BUSY_CASE {
        step = common::with_bottle_busy_delta(&step);
    }
    scripted.begin(&step);
    let entries = step.rust();
    let app_id = step.input()["appId"]
        .as_str()
        .unwrap_or("206060")
        .to_string();
    scripted.seed_metadata_entry(&app_id);
    // The via-Steam fallback of a launch that needs Steam is the 97.3 terminal's, not the head's.
    while scripted.take_internal("steamlaunch_play").is_some() {}

    let app_folder = home.path().join(APP_FOLDER);
    let engine = engine_ctx(home.path());
    let (global, crossover) = recorded_settings_inputs(&entries);
    // An overlay-on recording names CrossOver's wine under the fake HOME, which a recording holds as `<HOME>`.
    let global = home.expand(&global);
    let crossover = crossover.map(|wine| home.expand(&wine));
    let runners = Arc::new(RunnerRegistry::new());
    let ops = Arc::new(ReplayHeadOps::new(
        scripted.clone(),
        build_ctx(&scripted, &home),
        engine.clone(),
        runners.clone(),
        home.path().to_path_buf(),
        app_folder.clone(),
    ));
    let drm = Arc::new(ReplayDrmSeam::new(
        scripted.clone(),
        step.emits(),
        step.notifies(),
    ));
    let notices = Arc::new(
        ReplayNoticePorts::new(scripted.clone(), Catalog::default(), TITLE.to_string())
            .echoing_keys()
            .renderer_only(),
    );
    let known =
        Arc::new(ReplayKnownFixPorts::new(scripted.clone(), Box::new(wine_ok)).renderer_only());
    let log = ReplayLog::new();
    let offline = step.input()["offline"].as_bool().unwrap_or(false);
    let ops_dyn: Arc<dyn HeadOps> = ops.clone();
    let drm_dyn: Arc<dyn DrmSeam> = drm.clone();
    let settings: Arc<dyn SettingsSource> =
        Arc::new(ReplaySettings::new(engine.clone(), global, crossover));
    let (overlay, overlay_tools) = overlay_seam(
        case,
        &step,
        &home,
        &scripted,
        &app_folder,
        OverlayRigParts {
            engine: engine.clone(),
            settings: settings.clone(),
            runners: runners.clone(),
            notices: notices.clone(),
            known_fix: known_fix_ctx(&home, &log),
        },
    );
    let ctx = Arc::new(HeadCtx {
        ops: ops_dyn,
        engine: Arc::new(ReplayEngine::new(scripted.clone(), engine.clone())),
        settings,
        notices: notices.clone(),
        connectivity: Arc::new(ReplayConnectivity { offline }),
        known_fix_ports: known.clone(),
        known_fix: known_fix_ctx(&home, &log),
        bridge: build_ctx(&scripted, &home),
        runners,
        drm: drm_dyn,
        overlay,
        app_folder,
        in_flight: InFlight::new(),
    });
    Rig {
        home,
        scripted,
        ops,
        drm,
        notices,
        known,
        ctx,
        app_id,
        step,
        overlay_tools,
    }
}

/// The without-Steam args of a recorded route step: what follows the head's own command part in the recorded launch.
fn without_steam_args(step: &Step) -> Option<Vec<String>> {
    if step.op() != "withoutSteamRoute" {
        return None;
    }
    let entries = step.rust();
    let args = recorded(&entries, "steambridge_launch")
        .first()
        .map(|launch| {
            launch["args"][0]["commandParts"]
                .as_array()
                .map(|parts| {
                    parts
                        .iter()
                        .skip(1)
                        .filter_map(|p| p.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default()
        })
        .unwrap_or_default();
    Some(args)
}

/// What one replay found.
struct Replayed {
    outcomes: Vec<HeadOutcome>,
    launched: Vec<Value>,
    problems: Vec<String>,
}

/// Whether the case takes the DRM arm: its recorded `drmSetups` names an install root (a TCP launch's names none).
fn is_drm_case(step: &Step) -> bool {
    step.result()["drmSetups"].as_array().is_some_and(|setups| {
        setups
            .iter()
            .any(|s| s["installRoot"].as_str().is_some_and(|r| !r.is_empty()))
    })
}

/// Runs `case`'s step through `head::run` and holds it to the recording.
fn replay(case: &Case) -> Replayed {
    replay_with(case, &[])
}

/// [`replay`] with the user's launch arguments, which no recording has.
fn replay_with(case: &Case, user_args: &[&str]) -> Replayed {
    let rig = rig(case);
    let opts = HeadOptions {
        without_steam: without_steam_args(&rig.step),
        user_args: user_args.iter().map(|a| a.to_string()).collect(),
    };
    let plays = rig.step.input()["plays"].as_u64().unwrap_or(1);
    let outcomes = block_on(async {
        if plays == 2 {
            // A second Play while the first is in flight: the settle's first wait yields, so the first run is still in the
            // table when the second one asks.
            rig.ops
                .switches
                .yield_in_settle
                .store(true, Ordering::SeqCst);
            let (a, b) = tokio::join!(
                run(&rig.ctx, &rig.app_id, opts.clone()),
                run(&rig.ctx, &rig.app_id, opts.clone())
            );
            vec![a, b]
        } else {
            if case.id.ends_with("head-step-throws-reports-launch-failed") {
                rig.ops
                    .switches
                    .facts_unreadable
                    .store(true, Ordering::SeqCst);
            }
            vec![run(&rig.ctx, &rig.app_id, opts.clone()).await]
        }
    });
    finish(&rig, case, outcomes)
}

/// The end of a step: every difference between what the head did and what the recording holds.
fn finish(rig: &Rig, case: &Case, outcomes: Vec<HeadOutcome>) -> Replayed {
    let step = &rig.step;
    let mut problems = rig.scripted.finish().err().unwrap_or_default();
    problems.extend(rig.ops.take_problems());
    let launched = rig.ops.take_launched();

    // The outcome: a Play answers whether the game started; a without-Steam route that needs Steam answers `NeedsSteam`, where
    // the route's own answer is the fallback's.
    let needs_steam = case.id.ends_with("without-steam-late-drm-falls-back");
    let want_started = step.result()["answer"].as_bool() == Some(true) && !needs_steam;
    for outcome in &outcomes {
        let ok = if needs_steam {
            *outcome == HeadOutcome::NeedsSteam
        } else if step.op() == "playTwice" {
            outcome.started()
        } else {
            outcome.started() == want_started && *outcome != HeadOutcome::NeedsSteam
        };
        if !ok {
            problems.push(format!(
                "the recorded answer is {}, the head answered {outcome:?}",
                step.result()["answer"]
            ));
        }
    }
    if outcomes.len() == 2 && outcomes[0] != outcomes[1] {
        problems.push(format!("the joined run answered {outcomes:?}"));
    }

    // The commands the known fixes ran themselves.
    let want_commands = step.result()["wineCommands"].clone();
    let got_commands = rig
        .home
        .normalise(&Value::Array(rig.known.take_wine_commands()));
    if want_commands != got_commands {
        problems.push(format!(
            "wineCommands: recorded {want_commands}, the Rust ran {got_commands}"
        ));
    }

    // The `.bridge` record the head left.
    let want_record = step.result()["bridgeRecord"].clone();
    let got_record = rig
        .scripted
        .metadata_entry(&rig.app_id)
        .and_then(|entry| entry.get("bridge").cloned())
        .map_or(Value::Null, |record| rig.home.normalise(&record));
    if want_record != got_record {
        problems.push(format!(
            "bridgeRecord: recorded {want_record}, the Rust left {got_record}"
        ));
    }

    // The overlay's clone core: the tool runs it made are the recorded ones, in order, with their bounds.
    if let Some(recorder) = &rig.overlay_tools {
        let want = step.result()["overlayTools"].clone();
        let got: Vec<Value> = recorder
            .calls()
            .iter()
            .map(|call| {
                json!({
                    "argv": call["argv"],
                    "timeoutMs": call["timeoutMs"],
                    "reply": call["reply"],
                })
            })
            .collect();
        let got = rig.home.normalise(&Value::Array(got));
        if want != got {
            problems.push(format!("overlayTools: recorded {want}, the Rust ran {got}"));
        }
    }

    // The DRM arm: the seam's input, and nothing of the window raise (the dialog is the seam's).
    if is_drm_case(step) {
        let want_setups = step.result()["drmSetups"].clone();
        let got_setups = rig.home.normalise(&Value::Array(rig.drm.take_seen()));
        if want_setups != got_setups {
            problems.push(format!(
                "drmSetups: recorded {want_setups}, the seam was handed {got_setups}"
            ));
        }
    } else {
        let raises = rig.notices.take_raises();
        if Some(u64::from(raises)) != step.result()["windowRaises"].as_u64() {
            problems.push(format!(
                "windowRaises: recorded {}, the Rust raised {raises}",
                step.result()["windowRaises"]
            ));
        }
    }
    Replayed {
        outcomes,
        launched,
        problems,
    }
}

fn head_cases() -> Vec<Case> {
    let (cases, _) = load_family(FAMILY).expect("load the launch_head family");
    let skipped: BTreeSet<&str> = NO_HEAD.iter().map(|(id, _)| *id).collect();
    cases
        .into_iter()
        .filter(|c| !skipped.contains(c.id.as_str()))
        .collect()
}

// ---------------------------------------------------------------------------------------------
// The tracer
// ---------------------------------------------------------------------------------------------

/// The tracer: one TCP Play runs through the Rust head, from the gate to the launch op, and the input the op is handed equals
/// the recording (decoded through `decode_launch_input`, within GameLib's own paths).
#[test]
fn the_tracer_takes_one_tcp_play_from_the_gate_to_the_launch_op() {
    let (cases, _) = load_family(FAMILY).expect("load the launch_head family");
    let case = cases
        .iter()
        .find(|c| c.id == TRACER)
        .expect("the tracer case is recorded");
    let replayed = replay(case);
    assert!(
        replayed.problems.is_empty(),
        "{}",
        replayed.problems.join("\n")
    );
    assert_eq!(
        replayed.outcomes,
        vec![HeadOutcome::Started { generation: None }]
    );
    assert_eq!(replayed.launched.len(), 1, "the op is handed one input");
    assert_eq!(replayed.launched[0]["appId"], json!("206060"));
    report("launch_head tracer", 1, 1);
}

// ---------------------------------------------------------------------------------------------
// The whole family
// ---------------------------------------------------------------------------------------------

/// Every case of the family replays: the refusals with their frames and marks, the arms, the in-flight join, the settings,
/// the known fixes and the engine cases.
#[test]
fn every_launch_head_case_replays_through_the_rust_head() {
    let cases = head_cases();
    let mut failures = Vec::new();
    for case in &cases {
        let replayed = replay(case);
        if !replayed.problems.is_empty() {
            failures.push(format!(
                "{}:\n  {}",
                case.id,
                replayed.problems.join("\n  ")
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));

    // The cases the head does not run hold no head call in the recording.
    let (all, manifest) = load_family(FAMILY).expect("load the launch_head family");
    let mut held = 0;
    for (id, reason) in NO_HEAD {
        let case = all.iter().find(|c| c.id == id).expect(id);
        let entries = case.steps().remove(0).rust();
        let head_calls: Vec<&str> = entries
            .iter()
            .map(channel_of)
            .filter(|c| *c != "steamlaunch_play")
            .collect();
        assert!(
            head_calls.is_empty(),
            "{id} ({reason}) holds head calls {head_calls:?}"
        );
        held += 1;
    }

    let replayed = cases.len() + held;
    assert_eq!(replayed, all.len(), "no case is skipped");
    assert!(
        replayed >= LAUNCH_HEAD_FLOOR,
        "{replayed} cases, floor {LAUNCH_HEAD_FLOOR}"
    );
    assert!(manifest.floor <= LAUNCH_HEAD_FLOOR);
    report("launch_head", replayed, LAUNCH_HEAD_FLOOR);
}

// ---------------------------------------------------------------------------------------------
// The arms and the edges
// ---------------------------------------------------------------------------------------------

fn case_named<'a>(cases: &'a [Case], id: &str) -> &'a Case {
    cases
        .iter()
        .find(|c| c.id == format!("launch_head--{id}"))
        .unwrap_or_else(|| panic!("{id} is recorded"))
}

/// `in-flight-join`: a second Play for an app already in flight joins the first, sends the `alreadyLaunching` toast, makes one
/// resolve and one launch, and both answer the same outcome; the in-flight entry is released when the run settles.
#[test]
fn a_second_play_joins_the_first_and_the_entry_is_released() {
    let (cases, _) = load_family(FAMILY).expect("load the launch_head family");
    let case = case_named(&cases, "in-flight-join");
    let rig = rig(case);
    rig.ops
        .switches
        .yield_in_settle
        .store(true, Ordering::SeqCst);
    let opts = HeadOptions::default();
    let outcomes = block_on(async {
        tokio::join!(
            run(&rig.ctx, &rig.app_id, opts.clone()),
            run(&rig.ctx, &rig.app_id, opts.clone())
        )
    });
    assert_eq!(outcomes.0, outcomes.1, "both answer the same outcome");
    assert!(outcomes.0.started());
    assert_eq!(rig.ops.take_launched().len(), 1, "one launch");
    assert!(
        rig.ctx.in_flight.is_empty(),
        "released when the run settles"
    );
    let problems = rig.scripted.finish().err().unwrap_or_default();
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// `drm-arm-taken`: the mode verdict `steamclient-layer` is written and the DRM seam receives the `DrmSetupArgs` the recording's
/// `drmLaunchSetup` input names.
#[test]
fn the_drm_arm_stops_at_the_seam_with_the_recorded_setup() {
    let (cases, _) = load_family(FAMILY).expect("load the launch_head family");
    let case = case_named(&cases, "drm-arm-taken");
    let replayed = replay(case);
    assert!(
        replayed.problems.is_empty(),
        "{}",
        replayed.problems.join("\n")
    );
    assert_eq!(replayed.outcomes, vec![HeadOutcome::NotStarted]);
    assert!(
        replayed.launched.is_empty(),
        "the head hands the op nothing on the DRM arm"
    );
    let want = case.steps()[0].result()["bridgeRecord"]["mode"].clone();
    assert_eq!(want, json!("steamclient-layer"));
}

/// The without-Steam cases the head runs: the launch runs no placement, no verdict write and no helper, and a `.bind` exe
/// answers `NeedsSteam`.
#[test]
fn a_launch_without_steam_places_nothing_and_a_bind_exe_needs_steam() {
    let (cases, _) = load_family(FAMILY).expect("load the launch_head family");
    let applies = replay(case_named(&cases, "without-steam-applies"));
    assert!(
        applies.problems.is_empty(),
        "{}",
        applies.problems.join("\n")
    );
    assert_eq!(applies.launched.len(), 1);
    assert_eq!(applies.launched[0]["helper"], Value::Null);
    assert_eq!(applies.launched[0]["arms"]["withoutSteam"], json!(true));

    let late = replay(case_named(&cases, "without-steam-late-drm-falls-back"));
    assert!(late.problems.is_empty(), "{}", late.problems.join("\n"));
    assert_eq!(late.outcomes, vec![HeadOutcome::NeedsSteam]);
    assert!(late.launched.is_empty());
}

/// The refusal arms answer `NotStarted` and carry the recorded failed-this-session mark or its absence (the scripted
/// `steamlib_bridge_failed` entry is a problem when missing and when unrecorded).
#[test]
fn every_refusal_arm_answers_not_started_with_its_recorded_mark() {
    let (cases, _) = load_family(FAMILY).expect("load the launch_head family");
    let marked = [
        "exe-not-resolved",
        "exe-not-resolved-when-the-resolver-rejects",
        "win64-no-shim",
        "shim-refresh-failed",
        "shim-not-built-x86-reads-as-refresh-failed",
        "shim-reply-malformed-reads-as-refresh-failed",
        "ceg-refused",
        "head-step-throws-reports-launch-failed",
    ];
    let unmarked = [
        "bridge-not-installed",
        "bridge-not-installed-exe-gone",
        "op-not-started",
        "op-rejects",
    ];
    for id in marked.iter().chain(unmarked.iter()) {
        let case = case_named(&cases, id);
        let replayed = replay(case);
        assert!(
            replayed.problems.is_empty(),
            "{id}: {}",
            replayed.problems.join("\n")
        );
        assert_eq!(replayed.outcomes, vec![HeadOutcome::NotStarted], "{id}");
        let entries = case.steps()[0].rust();
        let marks = recorded(&entries, "steamlib_bridge_failed").len();
        assert_eq!(
            marks,
            usize::from(marked.contains(id)),
            "{id}: the recorded mark"
        );
    }
}

/// D-14 and D-13: the head holds no update gate and nothing calls it live; checked at the source level by the acceptance
/// greps, restated here for the head's own module.
#[test]
fn the_head_is_dark_and_holds_no_update_gate() {
    let run_rs = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/head/run.rs"))
        .expect("read run.rs");
    let code: String = run_rs
        .lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(!code.contains("update_gate") && !code.contains("pre_launch_update"));
}

// ---------------------------------------------------------------------------------------------
// The deltas
// ---------------------------------------------------------------------------------------------

/// The cases whose recording leaves a `.bridge` record for an app the seed holds no `steam_metadata` entry for.
fn computed_deltas() -> Vec<String> {
    let (cases, _) = load_family(FAMILY).expect("load the launch_head family");
    cases
        .iter()
        .filter(|case| {
            let step = case.steps().remove(0);
            let app_id = step.input()["appId"]
                .as_str()
                .unwrap_or("206060")
                .to_string();
            let seeded = case
                .seed_stores()
                .get("steam_metadata")
                .and_then(|store| store.get(&app_id))
                .is_some();
            !step.result()["bridgeRecord"].is_null() && !seeded
        })
        .map(|case| case.id.clone())
        .collect()
}

/// `launch_head/deltas.json` names exactly [`DELTAS`], each with a reason.
#[test]
fn deltas_json_names_exactly_the_deltas_table() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/golden")
        .join(FAMILY)
        .join("deltas.json");
    let text = fs::read_to_string(&path).expect("launch_head/deltas.json exists");
    let deltas: Value = serde_json::from_str(&text).expect("deltas.json is JSON");
    let deltas = deltas.as_object().expect("deltas.json is an object");
    let named: BTreeSet<&str> = deltas.keys().map(String::as_str).collect();
    let table: BTreeSet<&str> = DELTAS.iter().copied().collect();
    assert_eq!(named, table, "deltas.json names exactly DELTAS");
    let computed = computed_deltas();
    let computed: BTreeSet<&str> = computed.iter().map(String::as_str).collect();
    assert_eq!(computed, table, "DELTAS is the set the recordings compute");
    for (name, reason) in deltas {
        assert!(
            reason.as_str().is_some_and(|r| r.len() > 40),
            "{name} carries a reason"
        );
    }
}

// ---------------------------------------------------------------------------------------------
// Idempotency
// ---------------------------------------------------------------------------------------------

/// Two sequential runs over the same seed hand the op byte-equal inputs (the second placement answers `already-placed`).
#[test]
fn two_sequential_runs_hand_the_op_byte_equal_inputs() {
    let (cases, _) = load_family(FAMILY).expect("load the launch_head family");
    let case = case_named(&cases, "already-placed-reuses-persisted-versions");
    let rig = rig(case);
    let opts = HeadOptions::default();
    let mut inputs = Vec::new();
    for pass in 0..2 {
        if pass == 1 {
            rig.scripted.begin(&rig.step);
            rig.scripted.seed_metadata_entry(&rig.app_id);
        }
        let outcome = block_on(run(&rig.ctx, &rig.app_id, opts.clone()));
        assert!(outcome.started(), "pass {pass}: {outcome:?}");
        inputs.extend(rig.ops.take_launched());
        let problems = rig.scripted.finish().err().unwrap_or_default();
        let mut all = problems;
        all.extend(rig.ops.take_problems());
        assert!(all.is_empty(), "pass {pass}: {}", all.join("\n"));
    }
    assert_eq!(inputs.len(), 2);
    assert_eq!(
        serde_json::to_string(&inputs[0]).expect("serialise"),
        serde_json::to_string(&inputs[1]).expect("serialise"),
        "the two inputs are byte-equal"
    );
}

// ---------------------------------------------------------------------------------------------
// Steam's launch arguments
// ---------------------------------------------------------------------------------------------

/// The command parts after the exe that `id`'s launch hands to the op when Steam's launch entry has `arguments`. The
/// recordings predate the arguments, so only the op's input is read here, not the recorded differences.
fn launched_args(id: &str, arguments: &str) -> Vec<String> {
    launched_args_with(id, arguments, &[])
}

/// [`launched_args`] when the user typed `user_args` for the game.
fn launched_args_with(id: &str, arguments: &str, user_args: &[&str]) -> Vec<String> {
    let (cases, _) = load_family(FAMILY).expect("load the launch_head family");
    let mut case = cases.into_iter().find(|c| c.id == id).expect("the case");
    let stores = &mut case.value["seed"]["stores"];
    if stores.is_null() {
        *stores = json!({});
    }
    stores["steam_metadata"] = json!({ "206060": {
        "art_cover": "", "art_square": "", "extra": {},
        "bridge": { "launchTarget": {
            "executable": "LaunchFixture.exe",
            "installdir": "Launch Fixture Game",
            "arguments": arguments
        } }
    } });
    let replayed = replay_with(&case, user_args);
    assert_eq!(replayed.launched.len(), 1, "{id}: one launch");
    replayed.launched[0]["commandParts"]
        .as_array()
        .expect("command parts")
        .iter()
        .skip(1)
        .filter_map(|p| p.as_str().map(str::to_string))
        .collect()
}

/// Portal is `hl2.exe -game portal`: without the arguments the engine looks for `hl2/gameinfo.txt` and stops.
#[test]
fn a_bridge_launch_carries_the_arguments_steam_starts_the_game_with() {
    assert_eq!(launched_args(TRACER, "-game portal"), ["-game", "portal"]);
    assert_eq!(
        launched_args(TRACER, r#"-name "Oracle Player""#),
        ["-name", "Oracle Player"]
    );
}

#[test]
fn a_known_fixs_arguments_follow_steams() {
    assert_eq!(
        launched_args("launch_head--known-fix-env-and-launch-args", "-game portal"),
        ["-game", "portal", "-skipintro", "-windowed"]
    );
}

/// They were written for the exe the fix replaces.
#[test]
fn an_overridden_exe_does_not_get_steams_arguments() {
    assert_eq!(
        launched_args(
            "launch_head--known-fix-exe-override-applied",
            "-game portal"
        ),
        ["-safe"]
    );
}

/// A launch without Steam brings the same arguments in its verdict (`-windowed` here), so they must not come twice.
#[test]
fn a_launch_without_steam_does_not_get_the_arguments_twice() {
    assert_eq!(
        launched_args("launch_head--without-steam-applies", "-windowed"),
        ["-windowed"]
    );
}

/// Quick 261230-vqa: after Steam's and the known fix's on a normal launch, also when the fix names another exe, and
/// after the verdict's on a launch without Steam.
#[test]
fn the_users_arguments_come_last_on_every_arm() {
    for (id, steams, want) in [
        (
            TRACER,
            "-game portal",
            vec!["-game", "portal", "-mine", "a b"],
        ),
        (
            "launch_head--known-fix-env-and-launch-args",
            "-game portal",
            vec!["-game", "portal", "-skipintro", "-windowed", "-mine", "a b"],
        ),
        (
            "launch_head--known-fix-exe-override-applied",
            "-game portal",
            vec!["-safe", "-mine", "a b"],
        ),
        (
            "launch_head--without-steam-applies",
            "-windowed",
            vec!["-windowed", "-mine", "a b"],
        ),
    ] {
        assert_eq!(
            launched_args_with(id, steams, &["-mine", "a b"]),
            want,
            "{id}"
        );
    }
}

// ---------------------------------------------------------------------------------------------
// The missing-imports warning
// ---------------------------------------------------------------------------------------------

/// Quick 261230-r7h: an `already-placed` shim whose stored scan names a missing import warns, and the game still starts.
#[test]
fn a_stored_missing_import_warns_and_the_launch_goes_on() {
    let (cases, _) = load_family(FAMILY).expect("load the launch_head family");
    let mut case = cases
        .into_iter()
        .find(|c| c.id == "launch_head--already-placed-reuses-persisted-versions")
        .expect("the case");
    let scan = &mut case.value["seed"]["stores"]["steam_metadata"]["206060"]["bridge"]["scan"];
    assert!(scan.is_object(), "the case seeds a scan");
    scan["missingImports"] = json!(["NotInTheShim"]);
    let rig = rig(&case);
    let outcome = block_on(run(
        &rig.ctx,
        &rig.app_id,
        HeadOptions {
            without_steam: None,
            ..HeadOptions::default()
        },
    ));
    assert!(outcome.started());
    assert!(rig
        .notices
        .take_logs()
        .iter()
        .any(|(level, line)| level == "warn"
            && line == "[bridge-notice] appId=206060 reason=missing-imports:NotInTheShim"));
}
