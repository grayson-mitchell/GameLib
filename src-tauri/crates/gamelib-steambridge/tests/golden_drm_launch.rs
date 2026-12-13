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
//! **The seam's skips (Task 1).** The calls the TypeScript made between the DRM arm's hand-off and the launch (the marker
//! reconcile, the CrossOver preflight, the session phase, the bottle prepare and the other-session read) are the seam's
//! preflight: this replay takes them out of the recording without holding to them until the preflight is ported
//! (`drm::preflight`, Task 2).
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
use gamelib_steambridge::drm::launch::{prepare_drm_launch, DrmLaunchPorts};
use gamelib_steambridge::drm::setup::{run_setup, DrmSetupCtx, DrmSetupResult, SetupFlights};
use gamelib_steambridge::drm_stamp::Wrapper;
use gamelib_steambridge::head::ports::{DrmPrepared, DrmSeam, DrmSetupArgs};
use gamelib_steambridge::head::run::{run, HeadOptions, HeadOutcome};
use gamelib_steambridge::head::settings::RunnerRegistry;
use head_ports::{ReplayNoticePorts, DRM_SEAM_CHANNELS};
use head_rig::{rig_with, Rig, SeamInputs};
use serde_json::{json, Value};

const FAMILY: &str = "drm_launch";

/// The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count of the
/// family: every case is replayed.
const DRM_LAUNCH_FLOOR: usize = 1;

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

/// What the launch preparation reads of the machine, over the case's fake HOME and the recorded clock.
struct ReplayLaunchPorts {
    home: PathBuf,
}

impl DrmLaunchPorts for ReplayLaunchPorts {
    fn user_home(&self) -> PathBuf {
        self.home.clone()
    }

    fn file_exists(&self, path: &std::path::Path) -> bool {
        path.exists()
    }

    fn now_ms(&self) -> u64 {
        BASE_MS
    }
}

/// The DRM seam of the replay: the Rust setup over the case's scripted sub-steps, then the launch preparation.
struct ScriptedSetupSeam {
    inner: Arc<Inner>,
}

/// What a `prepare` future owns (a [`BoxFuture`] is `'static`).
struct Inner {
    scripted: Arc<common::Scripted>,
    script: Value,
    runners: Arc<RunnerRegistry>,
    notices: Arc<ReplayNoticePorts>,
    ports: ReplayLaunchPorts,
    flights: SetupFlights,
    shutdown: Shutdown,
    seen: Mutex<Vec<Value>>,
}

impl ScriptedSetupSeam {
    fn new(inputs: &SeamInputs<'_>, case: &Case) -> ScriptedSetupSeam {
        let config = case.seed_config().cloned().unwrap_or(Value::Null);
        let mut script = config["setupScript"].clone();
        script["bottleSettings"] = config["bottleSettings"].clone();
        ScriptedSetupSeam {
            inner: Arc::new(Inner {
                scripted: inputs.scripted.clone(),
                script,
                runners: inputs.runners.clone(),
                notices: inputs.notices.clone(),
                ports: ReplayLaunchPorts {
                    home: inputs.home.path().to_path_buf(),
                },
                flights: SetupFlights::new(),
                shutdown: Shutdown::new(),
                seen: Mutex::new(Vec::new()),
            }),
        }
    }

    /// The setups the head handed the seam, in `drmLaunchSetup`'s input shape.
    fn take_seen(&self) -> Vec<Value> {
        std::mem::take(&mut *locked(&self.inner.seen))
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

impl DrmSeam for ScriptedSetupSeam {
    fn prepare(&self, args: DrmSetupArgs) -> BoxFuture<DrmPrepared> {
        let text = |p: &std::path::Path| json!(p.to_string_lossy());
        let inner = self.inner.clone();
        locked(&inner.seen).push(json!({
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
        // The preflight's recorded calls are the seam's, and not held to yet.
        for channel in DRM_SEAM_CHANNELS {
            inner.scripted.take_internal(channel);
        }
        inner.scripted.take_internal("steambridge_other_session");
        Box::pin(async move {
            let steps = ScriptedSteps::new(&inner.script);
            let ctx = DrmSetupCtx {
                steps: &steps,
                notices: &*inner.notices,
                runners: &inner.runners,
                flights: &inner.flights,
                shutdown: &inner.shutdown,
            };
            match run_setup(&ctx, &setup_args_of(&args)).await {
                DrmSetupResult::Ready(ready) => {
                    match prepare_drm_launch(&inner.ports, &ready, &args).await {
                        Ok(ready) => DrmPrepared::Ready(Box::new(ready)),
                        Err(_) => DrmPrepared::NotStarted,
                    }
                }
                _ => DrmPrepared::NotStarted,
            }
        })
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
    let slot: Mutex<Option<Arc<ScriptedSetupSeam>>> = Mutex::new(None);
    let rig: Rig = rig_with(case, Shutdown::new(), |inputs| {
        let seam = Arc::new(ScriptedSetupSeam::new(inputs, case));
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
