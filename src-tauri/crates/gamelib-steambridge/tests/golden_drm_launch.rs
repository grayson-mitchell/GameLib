//! The `drm_launch` family (97.1-10) replayed through the Rust head's DRM arm: `head::run` over the head replay ports
//! (`tests/head_ports`) and a DRM seam, held to the goldens `steamBridgeDrmLaunch.oracle.test.ts` recorded from the real
//! TypeScript head (`launchBridgeGameBody`, `launchDrmModeGame`, `fireBridgeWineLaunch`'s DRM branch).
//!
//! **What a recorded step is.** One DRM-mode Play over the 97-01 head rig, with `drmLaunchSetup` scripted (97.1-09 holds the
//! setup itself): `seed.config.setupScript` is the setup script of the case (the 97.1-09 shape) and `seed.config.bottleSettings`
//! the settings the scripted setup registered, in full. The replay builds the same ready by running the Rust setup
//! (`drm::setup::run_setup`) over `ScriptedSteps` built from that script, then holds everything after it to the recording:
//! every `rust` call in order with its arguments, the frames and toasts, and the launch op's input
//! (`launch_input_problems`: it must decode through `decode_launch_input`, stay within GameLib's own paths and equal the
//! recorded payload).
//!
//! **The seam.** The calls the TypeScript made between the DRM arm's hand-off and the launch (the marker reconcile, the offline
//! pre-check's CrossOver lookup, the CrossOver preflight, the session phase, the bottle prepare and the other-session read)
//! are the seam's: the preflight (`drm::preflight`) and the launch preparation (`drm::launch`) make them, and the replay holds
//! each to the recording in order with its arguments. Every refusal's notice, frames and window raise are held the same way.
//!
//! **The terminal `done`.** A launch that did not start sends one `{status: 'done'}` (WR-01), except a setup failure: the
//! setup ends the card's status itself and only when a `drm-setup` progress frame went out (IN-01), and these cases fail
//! before any is sent, so the recording holds none. No DRM case marks the bridge failed or sends the bottled-Steam
//! reroute (D-12).
//!
//! The two things only the DRM arm adds to the one fire step are held here: the anchor and the DRM launch line are logged
//! before the op, and the trace file reaches the op's input as `LaunchParts::drm_trace` (97.2's session reactions relog it).
//!
//! Logs (`result.logs`) are not compared line for line: every TypeScript line names a function and the paths of files; the
//! Rust names an appId and a word (T-28-04), the same stance as `golden_launch_head.rs`.
//!
//! Unix only: a recorded path is `/`-separated.
#![cfg(unix)]

mod common;
mod head_ports;
mod head_rig;

use std::future::Future;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use common::drm_setup::ScriptedSteps;
use common::{load_family, report, Case, Step, BASE_MS};
use gamelib_core::process::BoxFuture;
use gamelib_core::shutdown::Shutdown;
use gamelib_steambridge::drm::launch::{prepare_drm_launch, DrmLaunchPorts, DrmLaunchStop};
use gamelib_steambridge::drm::mode::drm_step_error;
use gamelib_steambridge::drm::seam::{ProdDrmSeam, ProdDrmSeamParts};
use gamelib_steambridge::drm::setup::{run_setup, DrmSetupCtx, DrmSetupResult, SetupFlights};
use gamelib_steambridge::drm_stamp::Wrapper;
use gamelib_steambridge::head::notices::DrmStep;
use gamelib_steambridge::head::ports::{DrmPrepared, DrmSeam, DrmSetupArgs};
use gamelib_steambridge::head::run::{run, HeadOptions, HeadOutcome};
use gamelib_steambridge::head::settings::RunnerRegistry;
use gamelib_steambridge::helper::cloud_sync::{CloudOff, CloudVerdict, HasCloud};
use head_rig::{rig_with, Rig, SeamInputs};
use serde_json::{json, Value};

const FAMILY: &str = "drm_launch";

/// The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count of the
/// family: every case is replayed.
const DRM_LAUNCH_FLOOR: usize = 22;

/// The tracer: one DRM-mode Play from the head's DRM arm through the seam and the fire step to the launch op's input.
const TRACER: &str = "drm_launch--grim-dawn-shape-plays";

/// Runs `future` to its end on a current-thread runtime.
fn block_on<F: Future>(future: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("build the test runtime")
        .block_on(future)
}

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

// ---------------------------------------------------------------------------------------------
// The seam
// ---------------------------------------------------------------------------------------------

/// What the launch preparation reads of the machine, over the case's fake HOME, the recorded clock and the recorded
/// other-session reading.
struct ReplayLaunchPorts {
    home: PathBuf,
    scripted: Arc<common::Scripted>,
    cloud: CloudVerdict,
}

impl DrmLaunchPorts for ReplayLaunchPorts {
    fn cloud_sync(&self, _app_id: &str, _offline: bool) -> BoxFuture<CloudVerdict> {
        let verdict = self.cloud;
        Box::pin(async move { verdict })
    }

    fn user_home(&self) -> PathBuf {
        self.home.clone()
    }

    fn file_exists(&self, path: &std::path::Path) -> bool {
        path.exists()
    }

    fn now_ms(&self) -> u64 {
        BASE_MS
    }

    fn other_session_playing(&self, app_id: &str) -> BoxFuture<bool> {
        let reply = self.scripted.take(
            "steambridge_other_session",
            vec![json!({ "appId": app_id })],
        );
        // Only a positive `playing` reading blocks; a rejected or unreadable one does not.
        let playing = reply.is_ok_and(|reply| reply["kind"] == json!("playing"));
        Box::pin(async move { playing })
    }
}

/// The production seam over the case's scripted pieces: [`ProdDrmSeam`] with the engine, the notices and the settings of the
/// head rig, the setup's sub-steps scripted below the [`DrmSteps`] port (not the seam), and the launch preparation's ports
/// over the fake HOME. It records what the head handed it.
struct RecordingSeam {
    prod: ProdDrmSeam,
    /// The scripted sub-steps: the setup reached them only when the preflight let the launch through.
    steps: Arc<ScriptedSteps>,
    last: Mutex<Option<Value>>,
}

impl RecordingSeam {
    /// The recordings predate the Steam Cloud download (261230-vn4), so a replay asks for none.
    fn new(inputs: &SeamInputs<'_>, case: &Case) -> RecordingSeam {
        RecordingSeam::with_cloud(inputs, case, CloudVerdict::NOT_ASKED)
    }

    fn with_cloud(inputs: &SeamInputs<'_>, case: &Case, cloud: CloudVerdict) -> RecordingSeam {
        let config = case.seed_config().cloned().unwrap_or(Value::Null);
        let mut script = config["setupScript"].clone();
        script["bottleSettings"] = config["bottleSettings"].clone();
        let steps = Arc::new(ScriptedSteps::new(&script));
        let prod = ProdDrmSeam::new(ProdDrmSeamParts {
            steps: steps.clone(),
            engine: inputs.engine.clone(),
            settings: inputs.settings.clone(),
            notices: inputs.notices.clone(),
            runners: inputs.runners.clone(),
            launch: Arc::new(ReplayLaunchPorts {
                home: inputs.home.path().to_path_buf(),
                scripted: inputs.scripted.clone(),
                cloud,
            }),
            shutdown: Shutdown::new(),
            overlay: inputs.overlay.clone(),
        });
        RecordingSeam {
            prod,
            steps,
            last: Mutex::new(None),
        }
    }

    /// The setups the head handed the seam that reached the setup, in `drmLaunchSetup`'s input shape (the TypeScript recorded
    /// that call only for a launch the preflight let through).
    fn take_seen(&self) -> Vec<Value> {
        let call = locked(&self.last).take();
        match call {
            Some(call) if self.steps.call_count() > 0 => vec![call],
            _ => Vec::new(),
        }
    }
}

fn setup_args_of(args: &DrmSetupArgs) -> gamelib_steambridge::drm::setup::DrmSetupArgs {
    gamelib_steambridge::drm::setup::DrmSetupArgs {
        app_id: args.app_id.clone(),
        app_folder: args.app_folder.clone(),
        bottle_name: args.bottle_name.clone(),
        exe_path: args.exe_path.clone(),
        install_root: args.install_root.clone(),
        installdir: args.installdir.clone(),
        wrapper: args.drm_wrapper,
        ceg_markers: args.ceg_markers.clone(),
        drm_exe: Some(args.drm_exe.clone()),
    }
}

impl DrmSeam for RecordingSeam {
    fn prepare(&self, args: DrmSetupArgs) -> BoxFuture<DrmPrepared> {
        let text = |p: &std::path::Path| json!(p.to_string_lossy());
        *locked(&self.last) = Some(json!({
            "appId": args.app_id,
            "appFolder": text(&args.app_folder),
            "bottleName": args.bottle_name,
            "exePath": text(&args.exe_path),
            "installRoot": text(&args.install_root),
            "installdir": args.installdir,
            "drmWrapper": args.drm_wrapper.map_or("none", Wrapper::as_str),
            "cegMarkers": args.ceg_markers,
            "drmExe": text(&args.drm_exe),
        }));
        self.prod.prepare(args)
    }
}

// ---------------------------------------------------------------------------------------------
// The replay
// ---------------------------------------------------------------------------------------------

/// What one replay found.
struct Replayed {
    outcome: HeadOutcome,
    launched: Vec<Value>,
    traces: Vec<Option<PathBuf>>,
    logs: Vec<String>,
    problems: Vec<String>,
}

fn lines_of(step: &Step) -> Vec<String> {
    step.result()["logs"]
        .as_array()
        .map(|logs| {
            logs.iter()
                .filter_map(|l| l["message"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// Runs `case`'s step through `head::run` and holds it to the recording.
fn replay(case: &Case) -> Replayed {
    let slot: Mutex<Option<Arc<RecordingSeam>>> = Mutex::new(None);
    let rig: Rig = rig_with(case, Shutdown::new(), |inputs| {
        let seam = Arc::new(RecordingSeam::new(inputs, case));
        *locked(&slot) = Some(seam.clone());
        seam
    });
    let seam = locked(&slot).take().expect("the rig built its seam");
    let outcome = block_on(run(&rig.ctx, &rig.app_id, HeadOptions::default()));
    let step = &rig.step;

    let mut problems = rig.scripted.finish().err().unwrap_or_default();
    problems.extend(rig.ops.take_problems());
    let launched = rig.ops.take_launched();
    let traces = rig.ops.take_drm_traces();

    let want_started = step.result()["answer"].as_bool() == Some(true);
    if outcome.started() != want_started {
        problems.push(format!(
            "the recorded answer is {}, the head answered {outcome:?}",
            step.result()["answer"]
        ));
    }
    let want_commands = step.result()["wineCommands"].clone();
    let got_commands = rig
        .home
        .normalise(&Value::Array(rig.known.take_wine_commands()));
    if want_commands != got_commands {
        problems.push(format!(
            "wineCommands: recorded {want_commands}, the Rust ran {got_commands}"
        ));
    }
    let want_setups = step.result()["drmSetups"].clone();
    let got_setups = rig.home.normalise(&Value::Array(seam.take_seen()));
    if want_setups != got_setups {
        problems.push(format!(
            "drmSetups: recorded {want_setups}, the seam was handed {got_setups}"
        ));
    }
    let raises = rig.notices.take_raises();
    if Some(u64::from(raises)) != step.result()["windowRaises"].as_u64() {
        problems.push(format!(
            "windowRaises: recorded {}, the Rust raised {raises}",
            step.result()["windowRaises"]
        ));
    }
    let logs = rig
        .notices
        .take_logs()
        .into_iter()
        .map(|(_, line)| {
            rig.home
                .normalise(&json!(line))
                .as_str()
                .unwrap_or_default()
                .to_string()
        })
        .collect();
    Replayed {
        outcome,
        launched,
        traces,
        logs,
        problems,
    }
}

fn cases() -> Vec<Case> {
    let (cases, _) = load_family(FAMILY).expect("load the drm_launch family");
    cases
}

// ---------------------------------------------------------------------------------------------
// The tracer
// ---------------------------------------------------------------------------------------------

/// The tracer: one DRM-mode Play from the head's DRM arm through the two-phase seam and the one fire step to a launch op
/// input equal to the TypeScript's: the DRM env, no helper, the command parts `[wrapper args, helper, game]`, the wine log
/// beside the trace file; and the anchor and the DRM launch line are logged before the op.
#[test]
fn the_tracer_takes_one_drm_play_from_the_drm_arm_to_the_launch_op() {
    let cases = cases();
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
    assert_eq!(replayed.outcome, HeadOutcome::Started { generation: None });
    assert_eq!(replayed.launched.len(), 1, "the op is handed one input");
    let input = &replayed.launched[0];
    assert_eq!(input["arms"]["drm"], json!(true));
    assert_eq!(input["helper"], Value::Null);
    assert!(
        input["commandParts"][0]
            .as_str()
            .is_some_and(|p| p.starts_with("--dll=")),
        "the wrapper's own argument comes first: {input}"
    );

    // The trace file is handed through for 97.2's reactions, and the wine log sits beside it with the same stamp.
    let trace = replayed.traces[0]
        .clone()
        .expect("the DRM launch carries its trace file");
    let wine_log = input["wineLog"]["path"].as_str().expect("a wine log");
    assert_eq!(
        wine_log,
        trace.to_string_lossy().replace(".log", ".wine.log"),
        "one stamp for the trace file and the wine log"
    );

    // The anchor and the launch line come before the op, in that order (the recorded ones are held by `finish`).
    let anchor = replayed
        .logs
        .iter()
        .position(|l| l.starts_with("[bridge-drm] appId=206060 mode=steamclient-layer"))
        .expect("the anchor is logged");
    let launching = replayed
        .logs
        .iter()
        .position(|l| l.contains("launching appId 206060 in steamclient-layer DRM mode"))
        .expect("the DRM launch line is logged");
    assert!(anchor < launching);
    let recorded_anchor = lines_of(&case.steps().remove(0))
        .into_iter()
        .find(|l| l.starts_with("[bridge-drm]"))
        .expect("the recorded anchor");
    assert_eq!(replayed.logs[anchor], recorded_anchor);
    report("drm_launch tracer", 1, 1);
}

// ---------------------------------------------------------------------------------------------
// The overlay on the DRM clone (97.2-06)
// ---------------------------------------------------------------------------------------------

/// The `CX_ENV` value of a recorded or built launch input's settings.
fn cx_env_of(input: &Value) -> Option<String> {
    input["settings"]["enviromentOptions"]
        .as_array()?
        .iter()
        .find(|entry| entry["key"] == json!("CX_ENV"))
        .and_then(|entry| entry["value"].as_str().map(str::to_string))
}

/// A DRM launch with the overlay on carries the overlay's tokens in its `CX_ENV` and the overlay arm on the op's input, the
/// two things the fire step dropped before 97.2-06 (RESEARCH Pitfall 2, delta 6); the launch's own environment stays first.
#[test]
fn an_overlay_on_drm_launch_carries_the_tokens_and_the_overlay_arm() {
    let cases = cases();
    let case = cases
        .iter()
        .find(|c| c.id == "drm_launch--overlay-on-tokens")
        .expect("the overlay-on case is recorded");
    let replayed = replay(case);
    assert!(
        replayed.problems.is_empty(),
        "{}",
        replayed.problems.join("\n")
    );
    assert_eq!(replayed.outcome, HeadOutcome::Started { generation: None });
    let input = &replayed.launched[0];
    assert_eq!(input["arms"]["drm"], json!(true));
    assert_eq!(input["arms"]["overlay"], json!(true));
    assert_eq!(input["overlayShimLines"], json!([]));
    let cx_env = cx_env_of(input).expect("the launch carries CX_ENV");
    assert!(
        cx_env.starts_with("DYLD_INSERT_LIBRARIES='") && cx_env.contains("overlay_shim.dylib"),
        "the overlay's tokens are in CX_ENV: {cx_env}"
    );
    // The DRM wine log is the one beside the trace file, not a second overlay log.
    let trace = replayed.traces[0].clone().expect("a DRM trace file");
    assert_eq!(
        input["wineLog"]["path"].as_str(),
        Some(
            trace
                .to_string_lossy()
                .replace(".log", ".wine.log")
                .as_str()
        )
    );
    // The `off` cases carry none of it.
    let plain = cases
        .iter()
        .find(|c| c.id == TRACER)
        .expect("the tracer is recorded");
    let off = replay(plain);
    assert_eq!(off.launched[0]["arms"]["overlay"], json!(false));
    assert!(cx_env_of(&off.launched[0]).is_none());
    report("drm_launch overlay-on", 1, 1);
}

/// The overlay route is fail-open on the DRM clone: an un-re-signed wineloader (T-97.2-22), a missing shim and missing Steam
/// dylibs each launch the game without tokens and without the overlay arm; the DRM launch itself still fires.
#[test]
fn every_overlay_refusal_on_the_drm_clone_still_launches_without_the_overlay() {
    let all = cases();
    for name in [
        "wineloader-not-resigned",
        "shim-missing",
        "steam-dylibs-missing",
    ] {
        let id = format!("drm_launch--overlay-on-{name}");
        let case = all.iter().find(|c| c.id == id).expect("recorded");
        let replayed = replay(case);
        assert!(
            replayed.problems.is_empty(),
            "{id}: {:?}",
            replayed.problems
        );
        assert_eq!(
            replayed.outcome,
            HeadOutcome::Started { generation: None },
            "{id}: the DRM launch goes on"
        );
        let input = &replayed.launched[0];
        assert_eq!(input["arms"]["drm"], json!(true), "{id}");
        assert_eq!(input["arms"]["overlay"], json!(false), "{id}");
        assert!(
            cx_env_of(input).is_none(),
            "{id}: no overlay token reached the environment"
        );
    }
}

/// The dev probe's dylib is the last of the token's `DYLD_INSERT_LIBRARIES` on the DRM route too.
#[test]
fn the_armed_probe_rides_last_on_the_drm_clone() {
    let all = cases();
    let case = all
        .iter()
        .find(|c| c.id == "drm_launch--overlay-on-probe-armed")
        .expect("recorded");
    let replayed = replay(case);
    assert!(replayed.problems.is_empty(), "{:?}", replayed.problems);
    let cx_env = cx_env_of(&replayed.launched[0]).expect("CX_ENV");
    let libraries = cx_env
        .split('\'')
        .nth(1)
        .expect("a quoted DYLD_INSERT_LIBRARIES value");
    assert!(
        libraries.ends_with("overlay_input_probe.dylib"),
        "the probe is last: {libraries}"
    );
}

// ---------------------------------------------------------------------------------------------
// The whole family
// ---------------------------------------------------------------------------------------------

/// Every case of the family replays through the Rust head.
#[test]
fn every_drm_launch_case_replays_through_the_rust_head() {
    let (all, manifest) = load_family(FAMILY).expect("load the drm_launch family");
    let mut failures = Vec::new();
    for case in &all {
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
    assert!(
        all.len() >= DRM_LAUNCH_FLOOR,
        "{} cases, floor {DRM_LAUNCH_FLOOR}",
        all.len()
    );
    assert!(manifest.floor <= DRM_LAUNCH_FLOOR);
    report("drm_launch", all.len(), DRM_LAUNCH_FLOOR);
}

/// The recorded `done` statuses of a step.
fn done_count(step: &Step) -> usize {
    step.emits()
        .iter()
        .filter(|frame| {
            frame["channel"] == json!("gameStatusUpdate")
                && frame["args"][0]["status"] == json!("done")
        })
        .count()
}

/// Every pre-launch refusal sends the terminal `done` exactly once and a launch that started sends none; a setup failure
/// sends its own notice and no second `done` (its progress was never sent). No DRM case marks the bridge failed (D-12).
#[test]
fn every_refusal_sends_done_exactly_once_and_nothing_marks_the_bridge_failed() {
    let mut checked = 0;
    for case in cases() {
        let step = case.steps().remove(0);
        let started = step.result()["answer"].as_bool() == Some(true);
        let setup_failure = case.id.contains("--setup-fails-");
        let want = usize::from(!started && !setup_failure);
        assert_eq!(
            done_count(&step),
            want,
            "{}: the recorded `done` count",
            case.id
        );
        assert!(
            step.rust()
                .iter()
                .all(|e| e["channel"] != json!("steamlib_bridge_failed")),
            "{}: a DRM refusal never marks the bridge failed",
            case.id
        );
        // The replay holds the same count: its frames are compared with the recording's by `finish`.
        let replayed = replay(&case);
        assert!(
            replayed.problems.is_empty(),
            "{}: {:?}",
            case.id,
            replayed.problems
        );
        assert_eq!(replayed.outcome.started(), started, "{}", case.id);
        if !started {
            assert!(
                replayed.launched.is_empty(),
                "{}: the op was never reached",
                case.id
            );
        }
        checked += 1;
    }
    assert!(checked >= DRM_LAUNCH_FLOOR);
}

/// An unreadable other-session reading is not a block: only a positive `playing` is.
#[test]
fn only_a_positive_other_session_reading_blocks_the_launch() {
    let all = cases();
    let playing = all
        .iter()
        .find(|c| c.id == "drm_launch--other-session-playing")
        .expect("recorded");
    let unknown = all
        .iter()
        .find(|c| c.id == "drm_launch--other-session-unknown-still-plays")
        .expect("recorded");
    let blocked = replay(playing);
    assert!(blocked.problems.is_empty(), "{:?}", blocked.problems);
    assert_eq!(blocked.outcome, HeadOutcome::NotStarted);
    let frame = playing.steps().remove(0).emits();
    assert_eq!(
        frame[0]["args"][0]["reason"],
        json!("other-session-playing")
    );
    assert_eq!(frame[0]["args"][0]["fallbackAvailable"], json!(false));
    let open = replay(unknown);
    assert!(open.problems.is_empty(), "{:?}", open.problems);
    assert!(open.outcome.started());
}

// ---------------------------------------------------------------------------------------------
// The refusals no recording can hold
// ---------------------------------------------------------------------------------------------

/// Ports over a real directory with nothing scripted: the dylib is there, no other session plays.
struct PlainPorts {
    home: PathBuf,
    other_session: bool,
}

impl DrmLaunchPorts for PlainPorts {
    fn cloud_sync(&self, _app_id: &str, _offline: bool) -> BoxFuture<CloudVerdict> {
        Box::pin(async { CloudVerdict::NOT_ASKED })
    }

    fn user_home(&self) -> PathBuf {
        self.home.clone()
    }
    fn file_exists(&self, _path: &std::path::Path) -> bool {
        true
    }
    fn now_ms(&self) -> u64 {
        BASE_MS
    }
    fn other_session_playing(&self, _app_id: &str) -> BoxFuture<bool> {
        let playing = self.other_session;
        Box::pin(async move { playing })
    }
}

/// The tracer's ready value, built by the Rust setup over the recorded script, and the args the head handed the seam, with
/// `app_folder` and `exe_path` of the caller's choosing.
fn ready_and_args(
    app_folder: PathBuf,
    exe_path: PathBuf,
) -> (
    gamelib_steambridge::drm::setup::DrmLaunchReady,
    DrmSetupArgs,
) {
    let all = cases();
    let tracer = all.iter().find(|c| c.id == TRACER).expect("recorded");
    let config = tracer.seed_config().cloned().unwrap_or(Value::Null);
    let mut script = config["setupScript"].clone();
    script["bottleSettings"] = config["bottleSettings"].clone();
    let args = DrmSetupArgs {
        app_id: "206060".to_string(),
        app_folder,
        bottle_name: "GameLibSteamBridge-206060".to_string(),
        exe_path,
        install_root: PathBuf::from("/g"),
        installdir: "g".to_string(),
        drm_wrapper: Some(Wrapper::Steamstub),
        ceg_markers: Vec::new(),
        drm_exe: PathBuf::from("/g/game.exe"),
        offline: false,
    };
    let steps = ScriptedSteps::new(&script);
    let notices = common::drm_setup::RecordingNotices::default();
    let runners = RunnerRegistry::new();
    let flights = SetupFlights::new();
    let shutdown = Shutdown::new();
    let ctx = DrmSetupCtx {
        steps: &steps,
        notices: &notices,
        runners: &runners,
        flights: &flights,
        shutdown: &shutdown,
    };
    match block_on(run_setup(&ctx, &setup_args_of(&args))) {
        DrmSetupResult::Ready(ready) => (*ready, args),
        other => panic!("the recorded setup is ready: {other:?}"),
    }
}

/// A trace root that is a file, not a directory, stops the launch at `bottle-stage` with a fixed word (never an OS message
/// or a path): the TypeScript's cause was `String(error)`.
#[test]
fn a_trace_root_that_is_not_a_directory_stops_the_launch_at_bottle_stage() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let app_folder = dir.path().join("GameLib");
    std::fs::create_dir_all(app_folder.join("steam-bridge/drm")).expect("the drm dir");
    std::fs::write(app_folder.join("steam-bridge/drm/trace"), "a file").expect("a file");
    let (ready, args) = ready_and_args(app_folder, dir.path().join("g.exe"));
    let ports = PlainPorts {
        home: dir.path().to_path_buf(),
        other_session: false,
    };
    let stop = block_on(prepare_drm_launch(&ports, &ready, &args))
        .err()
        .expect("the launch stops");
    let DrmLaunchStop::Failed(error) = stop else {
        panic!("a step failed, not the other-session guard");
    };
    assert_eq!(error.step, DrmStep::BottleStage);
    assert!(
        !error.cause.contains(dir.path().to_str().expect("utf-8")),
        "the cause names no path: {}",
        error.cause
    );
}

/// An exe outside the bottle's `drive_c` has no `C:\` path: `bottle-stage`, as the TypeScript's `drmBottleWinPath` refused.
#[test]
fn an_exe_outside_the_bottle_stops_the_launch_at_bottle_stage() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let app_folder = dir.path().join("GameLib");
    let (ready, args) = ready_and_args(app_folder, dir.path().join("elsewhere/g.exe"));
    let ports = PlainPorts {
        home: dir.path().to_path_buf(),
        other_session: false,
    };
    let stop = block_on(prepare_drm_launch(&ports, &ready, &args))
        .err()
        .expect("the launch stops");
    assert_eq!(
        stop,
        DrmLaunchStop::Failed(drm_step_error(
            DrmStep::BottleStage,
            "game exe is not under the bottle's drive_c"
        ))
    );
}

/// A positive other-session reading stops the launch before anything is read or made on disk.
#[test]
fn the_other_session_guard_runs_before_the_trace_file_is_made() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let app_folder = dir.path().join("GameLib");
    let (ready, args) = ready_and_args(app_folder.clone(), dir.path().join("g.exe"));
    let ports = PlainPorts {
        home: dir.path().to_path_buf(),
        other_session: true,
    };
    let stop = block_on(prepare_drm_launch(&ports, &ready, &args))
        .err()
        .expect("the launch stops");
    assert_eq!(stop, DrmLaunchStop::OtherSession);
    assert!(
        !app_folder.join("steam-bridge/drm/trace").exists(),
        "no trace root was made for a launch that did not go on"
    );
}

/// The helper starts the game with the rest of its own command line, so Steam's arguments follow the game's path.
#[test]
fn a_drm_launch_carries_steams_arguments_after_the_game() {
    let mut case = cases()
        .into_iter()
        .find(|c| c.id == TRACER)
        .expect("the tracer case is recorded");
    case.value["seed"]["stores"] = json!({ "steam_metadata": { "206060": {
        "art_cover": "", "art_square": "", "extra": {},
        "bridge": { "launchTarget": {
            "executable": "LaunchFixture.exe",
            "installdir": "Launch Fixture Game",
            "arguments": "-game portal"
        } }
    } } });
    let replayed = replay(&case);
    assert_eq!(replayed.launched.len(), 1, "the op is handed one input");
    let parts = replayed.launched[0]["commandParts"]
        .as_array()
        .expect("command parts")
        .clone();
    assert_eq!(parts.len(), 5, "{parts:?}");
    assert!(parts[2]
        .as_str()
        .is_some_and(|p| p.ends_with("LaunchFixture.exe")));
    assert_eq!(parts[3..], [json!("-game"), json!("portal")]);
}

// ---------------------------------------------------------------------------------------------
// The Steam Cloud download (261230-vn4): it gates nothing on this route, and only decides a notice
// ---------------------------------------------------------------------------------------------

const DRM_STALE_TITLE: &str = "gamelib:steam.bridge.cloudStale.title";

/// The tracer's DRM Play with `cloud` as the download's answer: the outcome, the launch ops made and the toasts.
fn drm_play_with(cloud: CloudVerdict) -> (HeadOutcome, usize, Vec<Value>) {
    let all = cases();
    let case = all.iter().find(|c| c.id == TRACER).expect("recorded");
    let rig: Rig = rig_with(case, Shutdown::new(), |inputs| {
        Arc::new(RecordingSeam::with_cloud(inputs, case, cloud))
    });
    let outcome = block_on(run(&rig.ctx, &rig.app_id, HeadOptions::default()));
    (
        outcome,
        rig.ops.take_launched().len(),
        rig.scripted.notifies(),
    )
}

#[test]
fn a_failed_download_still_launches_the_drm_game_and_says_the_saves_may_be_old() {
    for (reason, sentences) in [(CloudOff::Timeout, 1), (CloudOff::Conflict, 2)] {
        let (outcome, launched, notifies) = drm_play_with(CloudVerdict::Off {
            reason,
            has_cloud: HasCloud::Yes,
        });
        assert!(outcome.started(), "{reason:?}");
        assert_eq!(launched, 1);
        let stale: Vec<&Value> = notifies
            .iter()
            .filter(|n| n["title"] == json!(DRM_STALE_TITLE))
            .collect();
        assert_eq!(stale.len(), 1, "{reason:?}: {notifies:?}");
        let body = stale[0]["body"].as_str().expect("a body");
        assert_eq!(body.split(' ').count(), sentences, "{body}");
        assert!(
            !notifies
                .iter()
                .any(|n| n["title"] == json!("gamelib:steam.bridge.cloudOff.title")),
            "cloud is not off on this route"
        );
    }
    for quiet in [
        CloudVerdict::Ready {
            has_cloud: HasCloud::Yes,
        },
        CloudVerdict::NOT_ASKED,
        CloudVerdict::Off {
            reason: CloudOff::CloudDisabled,
            has_cloud: HasCloud::Yes,
        },
    ] {
        let (outcome, _, notifies) = drm_play_with(quiet);
        assert!(outcome.started());
        assert!(
            !notifies
                .iter()
                .any(|n| n["title"] == json!(DRM_STALE_TITLE)),
            "{quiet:?}"
        );
    }
}

/// [`PlainPorts`] with a download that takes `takes_ms` of clock time, and a second device that may have started
/// playing while it ran.
struct SlowCloudPorts {
    home: PathBuf,
    takes_ms: u64,
    now: std::sync::atomic::AtomicU64,
    playing_after: bool,
    asked: Mutex<Vec<String>>,
}

impl DrmLaunchPorts for SlowCloudPorts {
    fn user_home(&self) -> PathBuf {
        self.home.clone()
    }
    fn file_exists(&self, _path: &std::path::Path) -> bool {
        true
    }
    fn now_ms(&self) -> u64 {
        self.now.load(std::sync::atomic::Ordering::SeqCst)
    }
    fn other_session_playing(&self, _app_id: &str) -> BoxFuture<bool> {
        let mut asked = locked(&self.asked);
        let playing = self.playing_after && asked.iter().any(|a| a.starts_with("cloud"));
        asked.push("guard".to_string());
        Box::pin(async move { playing })
    }
    fn cloud_sync(&self, app_id: &str, offline: bool) -> BoxFuture<CloudVerdict> {
        locked(&self.asked).push(format!("cloud {app_id} offline={offline}"));
        self.now
            .fetch_add(self.takes_ms, std::sync::atomic::Ordering::SeqCst);
        Box::pin(async {
            CloudVerdict::Ready {
                has_cloud: HasCloud::Yes,
            }
        })
    }
}

#[test]
fn the_drm_download_follows_the_guard_and_a_long_one_asks_it_again() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let exe =
        gamelib_steaminstall::bridge_facts::bottle_dir(dir.path(), "GameLibSteamBridge-206060")
            .join("drive_c/g/game.exe");
    let cloud = "cloud 206060 offline=false".to_string();
    let guard = "guard".to_string();
    for (takes_ms, playing_after, ready, asks) in [
        (0, true, true, vec![&guard, &cloud]),
        (6_000, false, true, vec![&guard, &cloud, &guard]),
        (6_000, true, false, vec![&guard, &cloud, &guard]),
    ] {
        let (ready_value, args) = ready_and_args(dir.path().join("GameLib"), exe.clone());
        let ports = SlowCloudPorts {
            home: dir.path().to_path_buf(),
            takes_ms,
            now: std::sync::atomic::AtomicU64::new(BASE_MS),
            playing_after,
            asked: Mutex::new(Vec::new()),
        };
        match block_on(prepare_drm_launch(&ports, &ready_value, &args)) {
            Ok(launch) => {
                assert!(ready, "{takes_ms}");
                assert_eq!(
                    launch.cloud,
                    CloudVerdict::Ready {
                        has_cloud: HasCloud::Yes
                    }
                );
            }
            Err(stop) => {
                assert!(!ready, "{takes_ms}");
                assert_eq!(stop, DrmLaunchStop::OtherSession);
            }
        }
        assert_eq!(locked(&ports.asked).iter().collect::<Vec<_>>(), asks);
    }
}
