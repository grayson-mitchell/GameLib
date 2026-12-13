//! The DRM stage's production `reg add` (`ProdWineReg`, 97.1-08) over a real child: it is bounded, it ends when the app quits,
//! it holds a `steambridge-drm` registrant for exactly its run, and it leaves no orphan (T-97.1-30, D-09).
//!
//! `ProdWineReg` runs gamelib-wine's `run_wine_command`, which spawns through gamelib-proc's `SpecProcRunner` (helper class).
//! The wine is a small script, so the child is real: it logs its arguments and answers at once, or becomes a `sleep` with a
//! marker no other process uses, so a `pgrep -f` finds it. Each test builds its own wine context over its own `Shutdown`
//! (never the process-wide one, which cannot be reset), so the three tests run side by side, each with its own marker.
//!
//! 97.1-09 adds the DRM setup's contract to this binary (T-97.1-35): `run_setup` and `ensure_downloads` hold one
//! `steambridge-drm` registrant for exactly their duration, refuse to start once shutdown has begun, and a token fired
//! mid-setup ends them with no runner registered and no registrant left. They run over scripted sub-steps and a `Shutdown`
//! of their own; the real-child half is the three tests above.
#![cfg(unix)]

mod common;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gamelib_core::clock::SystemClock;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform};
use gamelib_proc::spec::SpecProcRunner;
use gamelib_steambridge::drm::ports::{BottleTarget, ProdWineReg, RegAddOutcome, WineRegPort};
use gamelib_steambridge::drm::registry::build_drm_registry_commands;
use gamelib_store::host::StoreHost;
use gamelib_wine::ctx::WineCtx;
use gamelib_wine::wine_cmd::WineHost;
use serde_json::json;

const BOTTLE: &str = "GameLibSteamBridge-1000000";

fn wine_ctx(root: &Path, shutdown: &Shutdown) -> Arc<WineCtx> {
    let engine = EngineCtx::new(
        Arc::new(StoreHost::new()),
        Arc::new(SystemClock),
        Platform::Linux,
        EnginePaths {
            app_folder: root.to_path_buf(),
            user_data: root.to_path_buf(),
            tools_path: root.join("tools"),
            user_home: root.join("home"),
            temp: root.join("temp"),
        },
        shutdown.clone(),
    )
    // The production spawn seam: gamelib-proc, helper class.
    .with_proc(Arc::new(SpecProcRunner));
    Arc::new(WineCtx::new(Arc::new(engine), root.join("runtime")))
}

/// Writes the stand-in wine with `body` as its script.
fn write_wine(root: &Path, body: &str) -> PathBuf {
    let path = root.join("engine").join("bin").join("wine");
    fs::create_dir_all(path.parent().expect("a bin directory")).expect("make the bin directory");
    fs::write(&path, format!("#!/bin/sh\n{body}\n")).expect("write the stand-in wine");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).expect("make it executable");
    path
}

fn target(root: &Path, wine_bin: &Path) -> BottleTarget {
    BottleTarget {
        app_id: "1000000".to_string(),
        bottle_name: BOTTLE.to_string(),
        bottle_dir: root.join("home").join(BOTTLE),
        settings: json!({
            "wineCrossoverBottle": BOTTLE,
            "winePrefix": root.join("prefix").to_string_lossy(),
            "wineVersion": { "bin": wine_bin.to_string_lossy(), "name": "stand-in", "type": "crossover" },
        }),
        runner_bin_dir: None,
    }
}

fn port(root: &Path, shutdown: &Shutdown) -> ProdWineReg {
    let ctx = wine_ctx(root, shutdown);
    ProdWineReg::new(
        move || Some(ctx.clone()),
        WineHost::default,
        shutdown.clone(),
    )
}

/// The pid of the one process running `sleep <marker>`, polled for at most `limit`.
fn find_child(marker: &str, limit: Duration) -> Option<u32> {
    let started = Instant::now();
    while started.elapsed() < limit {
        let out = Command::new("pgrep")
            .args(["-f", &format!("sleep {marker}")])
            .output()
            .ok()?;
        let text = String::from_utf8_lossy(&out.stdout);
        if let Some(pid) = text.lines().find_map(|l| l.trim().parse::<u32>().ok()) {
            return Some(pid);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    None
}

/// Whether process `pid` exists (a zombie counts: the runner reaps its child before it answers).
fn pid_alive(pid: u32) -> bool {
    Command::new("kill")
        .args(["-0", &pid.to_string()])
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

fn run(
    rt: &tokio::runtime::Runtime,
    port: &ProdWineReg,
    target: BottleTarget,
    timeout_ms: u64,
) -> RegAddOutcome {
    let argv = build_drm_registry_commands()[0].clone();
    rt.block_on(port.reg_add(target, argv, timeout_ms))
}

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("a runtime")
}

#[test]
fn a_reg_add_that_ends_answers_its_code_and_its_output_and_holds_nothing_after() {
    let dir = tempfile::tempdir().expect("temp dir");
    let root = dir.path().to_path_buf();
    let log = root.join("wine-args.log");
    let wine_bin = write_wine(
        &root,
        &format!(
            "echo \"$@\" >> '{}'\necho wine-said-this\necho wine-complained >&2\nexit 0",
            log.display()
        ),
    );
    let shutdown = Shutdown::new();
    let reg = port(&root, &shutdown);
    let rt = runtime();
    let answer = run(&rt, &reg, target(&root, &wine_bin), 20_000);
    let RegAddOutcome::Done {
        code,
        stderr,
        output,
    } = answer
    else {
        panic!("the reg add timed out: {answer:?}");
    };
    assert_eq!(code, Some(0));
    assert!(stderr.contains("wine-complained"), "{stderr}");
    assert!(output.contains("wine-said-this"), "{output}");
    assert!(output.contains("wine-complained"), "{output}");
    // The command that reached the stand-in is the `reg add` argv, whole.
    let logged = fs::read_to_string(&log).expect("the stand-in logged its arguments");
    for part in ["reg", "add", "SteamClientDll64", "REG_SZ", "/f"] {
        assert!(logged.contains(part), "{part} is not in: {logged}");
    }
    // Nothing is held once the call answered.
    assert!(shutdown.drain(Duration::ZERO).is_empty());
}

#[test]
fn a_reg_add_that_passes_its_bound_is_ended_with_its_tree_and_answers_timed_out() {
    const MARKER: &str = "61.7392";
    let dir = tempfile::tempdir().expect("temp dir");
    let root = dir.path().to_path_buf();
    let wine_bin = write_wine(&root, &format!("exec /bin/sleep {MARKER}"));
    let shutdown = Shutdown::new();
    let reg = port(&root, &shutdown);
    let rt = runtime();
    let started = Instant::now();
    let answer = run(&rt, &reg, target(&root, &wine_bin), 400);
    let elapsed = started.elapsed();
    assert_eq!(answer, RegAddOutcome::TimedOut);
    assert!(elapsed < Duration::from_secs(10), "{elapsed:?}");
    // The sleep was the wine, and it is gone with its tree.
    let waited = Instant::now();
    while let Some(pid) = find_child(MARKER, Duration::from_millis(50)) {
        assert!(
            waited.elapsed() < Duration::from_secs(5),
            "the timed-out child (pid {pid}) outlived its bound"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(shutdown.drain(Duration::ZERO).is_empty());
}

#[test]
fn a_quit_during_a_reg_add_ends_it_within_the_drain_and_leaves_no_orphan() {
    const MARKER: &str = "61.7393";
    let dir = tempfile::tempdir().expect("temp dir");
    let root = dir.path().to_path_buf();
    let wine_bin = write_wine(&root, &format!("exec /bin/sleep {MARKER}"));
    let shutdown = Shutdown::new();
    let reg = Arc::new(port(&root, &shutdown));
    let rt = Arc::new(runtime());
    let target = target(&root, &wine_bin);
    let call = {
        let (reg, rt) = (Arc::clone(&reg), Arc::clone(&rt));
        std::thread::spawn(move || run(&rt, &reg, target, 60_000))
    };
    let pid = find_child(MARKER, Duration::from_secs(10)).expect("the reg add never started");
    assert!(pid_alive(pid), "the child is not running before the quit");

    // The exit path: cancel the token, then wait for the registrants within the drain share of the budget.
    let started = Instant::now();
    let still_held = shutdown.drain(Duration::from_millis(3500));
    let elapsed = started.elapsed();
    // The drain waited for the work (the registrant was held while it ran) and the work ended inside the budget.
    assert!(
        still_held.is_empty(),
        "work was still registered at the deadline: {still_held:?}"
    );
    assert!(elapsed < Duration::from_millis(3500), "{elapsed:?}");
    assert!(
        !pid_alive(pid),
        "the child (pid {pid}) was still alive when the drain returned"
    );
    let answer = call.join().expect("the call's thread");
    assert!(
        matches!(&answer, RegAddOutcome::Done { code: None, .. }),
        "a quit is a cancelled run, not a timeout: {answer:?}"
    );
}

// ---------------------------------------------------------------------------------------------
// The DRM setup's Registrant and token (97.1-09)
// ---------------------------------------------------------------------------------------------

mod setup {
    use std::path::Path;
    use std::time::Duration;

    use gamelib_core::shutdown::Shutdown;
    use gamelib_steambridge::drm::prefetch::{
        run_prefetch, PrefetchArgs, PrefetchCtx, PrefetchStatus, ABORTED_CAUSE,
    };
    use gamelib_steambridge::drm::setup::{
        ensure_downloads, run_setup, DrmDownloadsResult, DrmSetupCtx, DrmSetupResult, SetupFlights,
        SETUP_REGISTRANT,
    };
    use gamelib_steambridge::head::settings::RunnerRegistry;
    use serde_json::Value;

    use crate::common::drm_setup::{
        args_of, downloads_input_of, registered_dir, registry_entry, Hold, HoldAt,
        RecordingNotices, ScriptedSteps, REGISTRY_APP,
    };
    use crate::common::{load_family_in, GOLDEN_ROOT};

    /// The first step of a recorded `drm_setup` case: its input, and the script inside it.
    fn recorded_step(name: &str) -> (Value, Value) {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(GOLDEN_ROOT);
        let (cases, _) = load_family_in(&root, "drm_setup").expect("the drm_setup family loads");
        let case = cases
            .into_iter()
            .find(|c| c.id == name)
            .unwrap_or_else(|| panic!("the recorded case {name}"));
        let step = case.steps().remove(0);
        (step.input().clone(), step.input()["script"].clone())
    }

    struct Rig {
        notices: RecordingNotices,
        registry: RunnerRegistry,
        flights: SetupFlights,
        shutdown: Shutdown,
    }

    impl Rig {
        fn new() -> Rig {
            Rig {
                notices: RecordingNotices::default(),
                registry: RunnerRegistry::new(),
                flights: SetupFlights::new(),
                shutdown: Shutdown::new(),
            }
        }

        fn ctx<'a>(&'a self, steps: &'a ScriptedSteps) -> DrmSetupCtx<'a> {
            DrmSetupCtx {
                steps,
                notices: &self.notices,
                runners: &self.registry,
                flights: &self.flights,
                shutdown: &self.shutdown,
            }
        }
    }

    #[test]
    fn the_setups_registrant_is_the_stages_own_name() {
        assert_eq!(SETUP_REGISTRANT, "steambridge-drm");
    }

    #[tokio::test]
    async fn a_setup_in_flight_holds_one_registrant_and_a_quit_ends_it_with_no_runner() {
        let (input, script) = recorded_step("drm_setup--ready");
        let args = args_of(&input);
        let hold = Hold::default();
        let steps = ScriptedSteps::held(&script, hold.clone());
        let rig = Rig::new();
        // A runner an earlier launch registered stays as it was: the quit registers nothing and clears nothing.
        rig.registry.set(
            REGISTRY_APP,
            registry_entry("/home/tester/GameLib/steam-bridge/drm/runners/crossover-26.2.0.1000"),
        );
        let before = registered_dir(&rig.registry, REGISTRY_APP);
        let quit = async {
            hold.entered.notified().await;
            // The exit path: cancel the token and wait for the registrants (no wait here: nothing may be waited for).
            let still_held = rig.shutdown.drain(Duration::ZERO);
            assert_eq!(still_held, vec![SETUP_REGISTRANT]);
        };
        let ctx = rig.ctx(&steps);
        let (result, ()) = tokio::join!(run_setup(&ctx, &args), quit);
        assert_eq!(result, DrmSetupResult::Aborted);
        // The registrant is gone, the flight is forgotten, and nothing was registered or announced.
        assert!(rig.shutdown.drain(Duration::ZERO).is_empty());
        assert!(rig.flights.in_flight_keys().is_empty());
        assert_eq!(registered_dir(&rig.registry, REGISTRY_APP), before);
        assert!(rig.notices.notice_lines().is_empty());
        // Only the Mac Steam check ran: the detection was parked and the token ended it.
        let channels: Vec<Value> = steps.calls().iter().map(|c| c["channel"].clone()).collect();
        assert_eq!(channels, vec![Value::from("drm_setup_steam_check")]);
    }

    #[tokio::test]
    async fn a_quit_after_progress_ends_the_cards_status_once_and_announces_nothing() {
        // The recorded `ready` case downloads everything, so both progress frames went out before the Valve step parks.
        let (input, script) = recorded_step("drm_setup--ready");
        let args = args_of(&input);
        let hold = Hold::default();
        let steps = ScriptedSteps::held_at(&script, HoldAt::Valve, hold.clone());
        let rig = Rig::new();
        let quit = async {
            hold.entered.notified().await;
            let _ = rig.shutdown.drain(Duration::ZERO);
        };
        let ctx = rig.ctx(&steps);
        let (result, ()) = tokio::join!(run_setup(&ctx, &args), quit);
        assert_eq!(result, DrmSetupResult::Aborted);
        let frames: Vec<String> = rig
            .notices
            .statuses
            .lock()
            .unwrap()
            .iter()
            .map(|p| {
                p["context"]
                    .as_str()
                    .unwrap_or_else(|| p["status"].as_str().unwrap_or_default())
                    .to_string()
            })
            .collect();
        assert_eq!(
            frames,
            vec!["Compatibility runner", "Steam client files", "done"]
        );
        assert!(rig.notices.notice_lines().is_empty());
        assert!(registered_dir(&rig.registry, REGISTRY_APP).is_none());
        // No stage ran: the bottle was not touched.
        assert!(!steps
            .calls()
            .iter()
            .any(|c| c["channel"] == "drm_setup_stage_bottle"));
        assert!(rig.shutdown.drain(Duration::ZERO).is_empty());
    }

    #[tokio::test]
    async fn a_setup_started_after_shutdown_began_refuses_at_once_and_calls_no_sub_step() {
        let (input, script) = recorded_step("drm_setup--ready");
        let args = args_of(&input);
        let steps = ScriptedSteps::new(&script);
        let rig = Rig::new();
        assert!(rig.shutdown.drain(Duration::ZERO).is_empty());
        let result = run_setup(&rig.ctx(&steps), &args).await;
        assert_eq!(result, DrmSetupResult::Aborted);
        assert_eq!(steps.call_count(), 0);
        assert!(rig.notices.statuses.lock().unwrap().is_empty());
        assert!(rig.shutdown.drain(Duration::ZERO).is_empty());
    }

    #[tokio::test]
    async fn a_prefetch_started_after_shutdown_began_refuses_at_once() {
        let (input, script) = recorded_step("drm_setup--prefetch-ok");
        let steps = ScriptedSteps::new(&script);
        let rig = Rig::new();
        assert!(rig.shutdown.drain(Duration::ZERO).is_empty());
        let result = ensure_downloads(&rig.ctx(&steps), &downloads_input_of(&input)).await;
        assert_eq!(result, DrmDownloadsResult::Aborted);
        assert_eq!(steps.call_count(), 0);
    }

    #[tokio::test]
    async fn a_quit_mid_prefetch_ends_it_and_releases_its_registrant() {
        let (input, script) = recorded_step("drm_setup--prefetch-ok");
        let hold = Hold::default();
        let steps = ScriptedSteps::held(&script, hold.clone());
        let rig = Rig::new();
        let quit = async {
            hold.entered.notified().await;
            assert_eq!(rig.shutdown.drain(Duration::ZERO), vec![SETUP_REGISTRANT]);
        };
        let ctx = rig.ctx(&steps);
        let wanted = downloads_input_of(&input);
        let (result, ()) = tokio::join!(ensure_downloads(&ctx, &wanted), quit);
        assert_eq!(result, DrmDownloadsResult::Aborted);
        assert!(rig.shutdown.drain(Duration::ZERO).is_empty());
        // A prefetch registers no runner and touches no bottle.
        assert!(rig.registry.is_empty());
    }

    // ---- 97.1-11: the prefetch op's own contract (`run_prefetch`) ----

    fn prefetch_args(input: &Value) -> PrefetchArgs {
        PrefetchArgs {
            app_id: input["appId"].as_str().expect("an appId").to_string(),
            drm_wrapper: Some("steamstub".to_string()),
            ceg_markers: Vec::new(),
        }
    }

    fn app_folder_of(input: &Value) -> std::path::PathBuf {
        std::path::PathBuf::from(input["appFolder"].as_str().expect("an appFolder"))
    }

    #[tokio::test]
    async fn the_prefetch_op_in_flight_holds_one_registrant_and_a_quit_ends_it_with_an_aborted_reply(
    ) {
        let (input, script) = recorded_step("drm_setup--prefetch-ok");
        let hold = Hold::default();
        let steps = ScriptedSteps::held(&script, hold.clone());
        let rig = Rig::new();
        let folder = app_folder_of(&input);
        let ctx = PrefetchCtx {
            steps: &steps,
            notices: &rig.notices,
            shutdown: &rig.shutdown,
            app_folder: &folder,
        };
        let quit = async {
            hold.entered.notified().await;
            // Exactly one registrant, the DRM setup's own name: the op adds none and holds none after.
            assert_eq!(rig.shutdown.drain(Duration::ZERO), vec![SETUP_REGISTRANT]);
        };
        let (reply, ()) = tokio::join!(run_prefetch(&ctx, prefetch_args(&input)), quit);
        assert_eq!(reply.status, PrefetchStatus::Error);
        assert_eq!(reply.step, None);
        assert_eq!(reply.cause.as_deref(), Some(ABORTED_CAUSE));
        assert!(rig.shutdown.drain(Duration::ZERO).is_empty());
        // The quit left no half-built runner, component or Valve client: no step past the parked detection ran, no bottle was
        // touched and no runner was registered.
        let channels: Vec<Value> = steps.calls().iter().map(|c| c["channel"].clone()).collect();
        assert!(channels.is_empty(), "{channels:?}");
        assert!(rig.registry.is_empty());
    }

    #[tokio::test]
    async fn a_quit_in_the_last_download_ends_the_prefetch_after_its_progress_and_registers_nothing(
    ) {
        let (input, script) = recorded_step("drm_setup--prefetch-ok");
        let hold = Hold::default();
        let steps = ScriptedSteps::held_at(&script, HoldAt::Valve, hold.clone());
        let rig = Rig::new();
        let folder = app_folder_of(&input);
        let ctx = PrefetchCtx {
            steps: &steps,
            notices: &rig.notices,
            shutdown: &rig.shutdown,
            app_folder: &folder,
        };
        let quit = async {
            hold.entered.notified().await;
            assert_eq!(rig.shutdown.drain(Duration::ZERO), vec![SETUP_REGISTRANT]);
        };
        let (reply, ()) = tokio::join!(run_prefetch(&ctx, prefetch_args(&input)), quit);
        assert_eq!(reply.cause.as_deref(), Some(ABORTED_CAUSE));
        let frames: Vec<String> = rig
            .notices
            .statuses
            .lock()
            .unwrap()
            .iter()
            .map(|p| p["context"].as_str().unwrap_or_default().to_string())
            .collect();
        assert_eq!(frames, vec!["Compatibility runner", "Steam client files"]);
        // A prefetch never stages a bottle or ends a session.
        assert!(!steps
            .calls()
            .iter()
            .any(|c| c["channel"] == "drm_setup_stage_bottle"));
        assert!(rig.registry.is_empty());
        assert!(rig.shutdown.drain(Duration::ZERO).is_empty());
    }

    #[tokio::test]
    async fn a_prefetch_op_started_after_shutdown_began_answers_aborted_and_calls_no_step() {
        let (input, script) = recorded_step("drm_setup--prefetch-ok");
        let steps = ScriptedSteps::new(&script);
        let rig = Rig::new();
        assert!(rig.shutdown.drain(Duration::ZERO).is_empty());
        let folder = app_folder_of(&input);
        let ctx = PrefetchCtx {
            steps: &steps,
            notices: &rig.notices,
            shutdown: &rig.shutdown,
            app_folder: &folder,
        };
        let reply = run_prefetch(&ctx, prefetch_args(&input)).await;
        assert_eq!(reply.status, PrefetchStatus::Error);
        assert_eq!(reply.cause.as_deref(), Some(ABORTED_CAUSE));
        assert_eq!(steps.call_count(), 0);
        assert!(rig.notices.statuses.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_finished_prefetch_op_answers_ok_and_holds_nothing() {
        let (input, script) = recorded_step("drm_setup--prefetch-ok");
        let steps = ScriptedSteps::new(&script);
        let rig = Rig::new();
        let folder = app_folder_of(&input);
        let ctx = PrefetchCtx {
            steps: &steps,
            notices: &rig.notices,
            shutdown: &rig.shutdown,
            app_folder: &folder,
        };
        let reply = run_prefetch(&ctx, prefetch_args(&input)).await;
        assert_eq!(reply.status, PrefetchStatus::Ok);
        assert_eq!(reply.to_json(), serde_json::json!({ "status": "ok" }));
        assert!(rig.shutdown.drain(Duration::ZERO).is_empty());
        // The Mac Steam check and the stage are not a prefetch's: only the four downloads ran.
        let channels: Vec<String> = steps
            .calls()
            .iter()
            .map(|c| c["channel"].as_str().unwrap_or_default().to_string())
            .collect();
        assert_eq!(
            channels,
            vec![
                "drm_setup_detect_crossover",
                "drm_setup_ensure_component",
                "drm_setup_ensure_runner",
                "drm_setup_ensure_valve_client"
            ]
        );
    }

    #[tokio::test]
    async fn a_finished_setup_holds_nothing_and_a_second_one_runs_its_own_steps() {
        let (input, script) = recorded_step("drm_setup--ready-all-cached");
        let args = args_of(&input);
        let steps = ScriptedSteps::new(&script);
        let rig = Rig::new();
        let first = run_setup(&rig.ctx(&steps), &args).await;
        assert!(matches!(first, DrmSetupResult::Ready(_)), "{first:?}");
        assert!(rig.flights.in_flight_keys().is_empty());
        let after_first = steps.call_count();
        let second = run_setup(&rig.ctx(&steps), &args).await;
        assert!(matches!(second, DrmSetupResult::Ready(_)));
        // A settled flight is forgotten: the second launch ran every step again (the same runner, so no previous-runner end).
        assert_eq!(steps.call_count(), after_first * 2);
        assert!(rig.shutdown.drain(Duration::ZERO).is_empty());
    }
}
