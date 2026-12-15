//! The arms of `ProdOverlaySeam::merge_for_launch` no head recording can hold (97.2-05).
//!
//! The recorded `overlay-on-*` head cases (`golden_launch_head`) hold what the TypeScript head did, end to end. Three arms of
//! the fire step's overlay merge are not reachable from it: no real known fix, DLL override or user setting swaps the wine
//! runner of a launch (the restore is the TypeScript's defence in depth, T-60-08-04), and the tokens the preparation builds
//! cannot hold a quote (`safePath` refuses one), so the merge's own refusal never fires. They are held here, over the same
//! doubles the preparation's replays use.
#![cfg(unix)]

mod common;

use std::path::Path;
use std::sync::Arc;

use common::overlay_steps::{
    FixedSource, Recorder, RecordingNotices, RecordingOverlayState, ScriptedOverlaySteps,
    ScriptedTools, StepScript,
};
use common::FakeHome;
use gamelib_core::shutdown::Shutdown;
use gamelib_i18n::Catalog;
use gamelib_steambridge::clone::flights::RunnerFlights;
use gamelib_steambridge::head::ports::{OverlayLaunch, OverlayMergeRequest, OverlaySeam};
use gamelib_steambridge::head::settings::RunnerRegistry;
use gamelib_steambridge::overlay::prepare::{OverlayContext, OverlayEnv};
use gamelib_steambridge::overlay::seam::{OverlayDylibs, ProdOverlaySeam, ProdOverlaySeamParts};
use gamelib_wine::wine_cmd::env::{EnvEntry, GameSettingsView};
use serde_json::json;

const APP: &str = "206060";
const NOW: u64 = 1_795_953_600_000;
const CLONE_WINE: &str = "/r/overlay/runners/crossover-1.2.3/CrossOver/bin/wine";

fn settings(wine: &str, env: &[(&str, &str)]) -> GameSettingsView {
    serde_json::from_value(json!({
        "wineVersion": { "bin": wine, "name": "w", "type": "crossover" },
        "wineCrossoverBottle": "GameLibSteamBridge-206060",
        "enviromentOptions": env
            .iter()
            .map(|(k, v)| json!({ "key": k, "value": v }))
            .collect::<Vec<_>>(),
    }))
    .expect("settings that read")
}

fn entry(key: &str, value: &str) -> EnvEntry {
    EnvEntry {
        key: key.to_string(),
        value: value.to_string(),
    }
}

struct Built {
    seam: ProdOverlaySeam,
    recorder: Arc<Recorder>,
    home: FakeHome,
}

/// A seam over the doubles. `registered` is what the bridge settings read answers (the registered clone's settings).
fn seam(registered: &GameSettingsView) -> Built {
    let home = FakeHome::new();
    let recorder = Recorder::new();
    let wine = &registered.wine_version;
    let script = StepScript {
        stored_override: None,
        known_fix_off: false,
        policy_throws: false,
        cx_bin_dir: None,
        settings: vec![json!({ "result": {
            "wineVersion": { "bin": wine.bin, "name": wine.name, "type": "crossover" },
            "wineCrossoverBottle": "GameLibSteamBridge-206060",
        } })],
        killed: Vec::new(),
    };
    let steps = ScriptedOverlaySteps::new(recorder.clone(), script);
    let catalog = Catalog::load(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../public/locales"),
        "en",
    );
    let seam = ProdOverlaySeam::new(ProdOverlaySeamParts {
        context: OverlayContext {
            platform: "darwin".to_string(),
            app_folder: home.path().join("Library/Application Support/GameLib"),
            user_home: home.path().to_path_buf(),
            shim: home.path().join("built/overlay_shim.dylib"),
            input_dylib: home.path().join("built/overlay_input.dylib"),
            probe_dylib: home.path().join("built/overlay_input_probe.dylib"),
            env: OverlayEnv::default(),
        },
        steps,
        state: RecordingOverlayState::new(recorder.clone(), &[]),
        notices: RecordingNotices::new(recorder.clone(), catalog),
        settings: Arc::new(FixedSource {
            global: json!({}),
            crossover: None,
        }),
        runners: Arc::new(RunnerRegistry::new()),
        tools: ScriptedTools::new(recorder.clone(), &[], &home),
        flights: Arc::new(RunnerFlights::new()),
        shutdown: Shutdown::new(),
        clock_ms: Arc::new(|| NOW),
        partial_suffix: None,
    });
    Built {
        seam,
        recorder,
        home,
    }
}

fn block_on<F: std::future::Future>(future: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime")
        .block_on(future)
}

fn merge(
    built: &Built,
    settings: GameSettingsView,
    overlay: Option<OverlayLaunch>,
) -> gamelib_steambridge::head::ports::OverlayMerged {
    block_on(built.seam.merge_for_launch(OverlayMergeRequest {
        app_id: APP.to_string(),
        settings,
        overlay,
    }))
}

fn lines(built: &Built, level: &str) -> Vec<String> {
    built
        .recorder
        .logs()
        .iter()
        .filter(|l| l["level"] == level)
        .map(|l| l["line"].as_str().unwrap_or_default().to_string())
        .collect()
}

#[test]
fn a_launch_step_that_changed_the_wine_gets_the_clone_runner_back_before_the_tokens() {
    let clone = settings(CLONE_WINE, &[]);
    let built = seam(&clone);
    let swapped = settings("/some/other/wine", &[("CX_ENV", "KEEP=1")]);
    let merged = merge(
        &built,
        swapped,
        Some(OverlayLaunch::CxEnv {
            tokens: vec!["SteamAppId=206060".to_string()],
            runner_bin: CLONE_WINE.to_string(),
        }),
    );
    assert!(merged.injected);
    assert_eq!(
        merged.settings.wine_version.bin, CLONE_WINE,
        "the registered clone's wine is back"
    );
    assert_eq!(
        merged.settings.environment_options,
        vec![entry("CX_ENV", "KEEP=1 SteamAppId=206060")],
        "the player's CX_ENV stays first, the tokens follow"
    );
    assert!(lines(&built, "warn").iter().any(|l| l
        == &format!(
            "SteamGame: a launch step changed the wine runner for appId {APP}; restoring the overlay clone runner"
        )));
}

#[test]
fn a_launch_whose_wine_is_the_clone_runner_restores_nothing() {
    let clone = settings(CLONE_WINE, &[]);
    let built = seam(&clone);
    let merged = merge(
        &built,
        settings(CLONE_WINE, &[]),
        Some(OverlayLaunch::CxEnv {
            tokens: vec!["A=1".to_string()],
            runner_bin: CLONE_WINE.to_string(),
        }),
    );
    assert!(merged.injected);
    assert!(lines(&built, "warn").is_empty(), "no restore, no warning");
}

#[test]
fn a_restore_that_cannot_read_the_bridge_settings_launches_without_the_overlay() {
    // The scripted read holds one answer: spend it, so the restore's read finds none.
    let clone = settings(CLONE_WINE, &[]);
    let built = seam(&clone);
    let _ = merge(
        &built,
        settings("/other/wine", &[]),
        Some(OverlayLaunch::CxEnv {
            tokens: vec!["A=1".to_string()],
            runner_bin: CLONE_WINE.to_string(),
        }),
    );
    let merged = merge(
        &built,
        settings("/other/wine", &[]),
        Some(OverlayLaunch::CxEnv {
            tokens: vec!["A=1".to_string()],
            runner_bin: CLONE_WINE.to_string(),
        }),
    );
    assert!(!merged.injected);
    assert!(merged.wine_log.is_none());
    assert_eq!(merged.settings.wine_version.bin, "/other/wine");
    assert!(merged.settings.environment_options.is_empty());
}

#[test]
fn a_token_the_merge_refuses_notifies_step_env_and_launches_without_the_overlay() {
    let clone = settings(CLONE_WINE, &[]);
    let built = seam(&clone);
    // A value that holds a second quote could close the quoted value early.
    let refused = "DYLD_INSERT_LIBRARIES='/a'b'".to_string();
    let merged = merge(
        &built,
        settings(CLONE_WINE, &[("CX_ENV", "KEEP=1")]),
        Some(OverlayLaunch::CxEnv {
            tokens: vec![refused],
            runner_bin: CLONE_WINE.to_string(),
        }),
    );
    assert!(!merged.injected);
    assert!(merged.wine_log.is_none(), "no wine log without an overlay");
    assert_eq!(
        merged.settings.environment_options,
        vec![entry("CX_ENV", "KEEP=1")],
        "the settings come back as they went in"
    );
    let calls = built.recorder.calls();
    let pushes: Vec<_> = calls
        .iter()
        .filter(|c| c["kind"] == "publish-notice")
        .collect();
    assert_eq!(pushes.len(), 1, "one in-app push");
    assert_eq!(pushes[0]["request"]["step"], json!("env"));
    assert!(calls.iter().any(|c| c["kind"] == "notify"), "and one toast");
}

#[test]
fn the_fallback_engines_variables_are_merged_with_no_runner_restore() {
    let clone = settings(CLONE_WINE, &[]);
    let built = seam(&clone);
    let merged = merge(
        &built,
        settings(
            "/engine/wine",
            &[
                ("SteamAppId", "1"),
                ("DYLD_INSERT_LIBRARIES", "\"/user/lib.dylib\""),
                ("KEEP", "yes"),
            ],
        ),
        Some(OverlayLaunch::Env {
            vars: vec![
                entry("DYLD_INSERT_LIBRARIES", "/shim.dylib"),
                entry("SteamAppId", "206060"),
            ],
        }),
    );
    assert!(merged.injected);
    assert_eq!(
        merged.settings.wine_version.bin, "/engine/wine",
        "the fallback engine's own runner stands"
    );
    assert_eq!(
        merged.settings.environment_options,
        vec![
            entry("KEEP", "yes"),
            entry("DYLD_INSERT_LIBRARIES", "/shim.dylib:/user/lib.dylib"),
            entry("SteamAppId", "206060"),
        ]
    );
    assert!(lines(&built, "warn").is_empty());
}

#[test]
fn no_overlay_answers_the_settings_as_they_went_in_with_no_wine_log() {
    let clone = settings(CLONE_WINE, &[]);
    let built = seam(&clone);
    let merged = merge(&built, settings("/w", &[("A", "1")]), None);
    assert!(!merged.injected);
    assert!(merged.wine_log.is_none());
    assert!(merged.shim_lines.is_empty());
    assert_eq!(merged.settings.environment_options, vec![entry("A", "1")]);
    assert!(
        !built
            .home
            .path()
            .join("Library/Application Support/GameLib/steam-bridge")
            .exists(),
        "no trace root is made for a launch with no overlay"
    );
}

#[test]
fn an_injected_launch_is_handed_a_confined_wine_log_path_and_its_line_names_no_path() {
    let clone = settings(CLONE_WINE, &[]);
    let built = seam(&clone);
    let merged = merge(
        &built,
        settings(CLONE_WINE, &[]),
        Some(OverlayLaunch::CxEnv {
            tokens: vec!["A=1".to_string()],
            runner_bin: CLONE_WINE.to_string(),
        }),
    );
    let path = merged.wine_log.expect("an injected launch has a wine log");
    let root = built
        .home
        .path()
        .join("Library/Application Support/GameLib/steam-bridge/overlay/trace");
    assert_eq!(
        Path::new(&path),
        root.join(format!("{APP}-{NOW}.overlay.wine.log")),
        "under the trace root, named from the app id and the clock"
    );
    assert!(
        !Path::new(&path).exists(),
        "the path only: the launch op's O_NOFOLLOW open creates the file (D-11)"
    );
    let info = lines(&built, "info");
    let line = info
        .iter()
        .find(|l| l.contains("wine log"))
        .expect("the wine log line");
    assert_eq!(
        line,
        &format!("SteamGame: overlay launch appId {APP}: wine log ready")
    );
    assert!(!line.contains('/'), "T-97.2-19: the line names no path");
}

#[test]
fn the_overlay_dylibs_are_the_three_built_files_of_one_directory() {
    let built = Path::new("/built/bin/arm64/darwin");
    assert_eq!(
        OverlayDylibs::under(built),
        OverlayDylibs {
            shim: built.join("overlay_shim.dylib"),
            input: built.join("overlay_input.dylib"),
            input_probe: built.join("overlay_input_probe.dylib"),
        }
    );
}
