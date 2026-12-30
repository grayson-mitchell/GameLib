//! The known_fixes family (97-02) replayed through the Rust known-fix applier (`head::known_fixes`, 97-07), held to the
//! TypeScript goldens `steamBridgeKnownFixes.oracle.test.ts` recorded from `bridgeKnownFixes.ts`, `bottleDllOverrides.ts`,
//! `gameMakerRunner.ts` and `withUserGameEnv`.
//!
//! **What a recorded step is.** One of five ops, each over a fake HOME that holds the app's per-game bridge bottle and the
//! case's local and remote fix files; the bundled layer is the repo's own committed `public/fixes`, read in place (as the
//! recorder read it, `seed.config.bundledLayer` names the files a case reads):
//! - `apply`: `applySteamBridgeKnownFixes` (tier-1 env, winetricks verbs and `runInPrefix`; tier-2 registry, dllOverrides and
//!   GStreamer overlays; the GameMaker default) over the settings in `input`;
//! - `dllOverrides`: `applyBridgeBottleDllOverrides`, the one measured `reg add`;
//! - `cfgLines`: `steamShimFeatureCfgLines`, the `fix.<feature>=<value>` lines of the helper config;
//! - `commandParts`: `steamBridgeLaunchCommandParts`, the launch arguments and the contained exe override;
//! - `userEnv`: `withUserGameEnv`, the per-game env folded into the bottle settings.
//!
//! **How a step is held.** The Rust function runs on a current-thread runtime over [`ReplayKnownFixPorts`]
//! (`tests/head_ports`). Every call across the TypeScript-to-Rust boundary (the winetricks install, the registry step, the
//! overlay env, the PE import scan) is asserted against the step's next recorded `rust` entry, channel and arguments, in
//! order, and answered with its recorded reply or rejection; the `emits` and `bus` frames are the recorded ones; the
//! wine commands the applier ran itself (`result.wineCommands`) and the logged lines (`result.logs`) are held to the
//! recording, and the answer to `result.answer`.
//!
//! **Named deltas** (none changes what a launch does; each is also in the module doc of `head::known_fixes`):
//! - *Order of tier-1 entries.* The reader hands a fix on as a `serde_json::Value`, whose objects iterate key-sorted; the
//!   TypeScript walked the file's own key order. [`ORDER_DELTA_CASES`] names the cases whose recorded order differs from the
//!   sorted one: the tier-1 span of the answer's env list and the env line's tier-1 items are compared sorted, and the
//!   case's log lines are compared as a sorted set. Distinct keys are independent in the wine environment.
//! - *Lines that named a path.* The Rust logs name no path (T-28-04): the PE scan's failure line omits the exe it
//!   printed, an `exeOverride` is named by the fix file's relative spelling, and the "could not be verified" warning
//!   carries the OS error's own text where the TypeScript carried Node's, with the path in it
//!   (`golden/launch_overrides/deltas.json`). [`rust_line_of`] turns a recorded line into the line the Rust writes.
//! - *Lines that carried wine's stderr: WR-04, 97.1-13.* The DLL-override warning printed the first 200 units of a failed
//!   write's stderr after its exit code, and wine prints bottle paths there; the Rust logs the exit code alone, and
//!   [`rust_line_of`] cuts the recorded line at its stderr clause. No recording is edited.
//! - *Wine replies.* A recording holds no reply for a wine command the applier ran itself; [`wine_script`] mirrors the
//!   TypeScript case's `wine:` member.
//!
//! Unix only: a recorded path is `/`-separated, and the OS error text a delta names is the unix one.
#![cfg(unix)]

mod common;
mod head_ports;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use common::{load_family, report, Case, FakeHome, Scripted, Step};
use gamelib_core::clock::SystemClock;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform};
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_steambridge::head::known_fixes::{
    apply, apply_dll_overrides, apply_godot_default, launch_command_parts, settings_value,
    shim_feature_cfg_lines, with_user_game_env,
};
use gamelib_steambridge::head::ports::WineRun;
use gamelib_store::host::StoreHost;
use gamelib_wine::wine_cmd::env::{EnvEntry, GameSettingsView};
use head_ports::{wine_ok, ReplayKnownFixPorts, ReplayLog, WineScript};
use serde_json::{json, Value};

/// The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorder's own case
/// floor (`KNOWN_FIXES_FLOOR` in the oracle) is the recorded count.
const KNOWN_FIXES_FLOOR: usize = 50;

const FAMILY: &str = "known_fixes";

/// The tracer: the bundled Mining Mechs fix (1603180), end to end from the fix file to the launch settings.
const TRACER: &str = "known_fixes--bundled-mining-mechs-graphics-backend";

/// The cases whose recorded tier-1 order is the file's, not the sorted one (see the module doc).
const ORDER_DELTA_CASES: [&str; 2] = [
    "known_fixes--tier1-env-is-appended-after-the-user-env",
    "known_fixes--tier1-env-value-shapes",
];

/// The app's folder in the fake HOME, where the recorder's profile put it.
const APP_FOLDER: &str = "Library/Application Support/GameLib/appData/GameLib";

// ---------------------------------------------------------------------------------------------
// The rig
// ---------------------------------------------------------------------------------------------

/// The repo root: `public/fixes` is the bundled layer, read in place.
fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

/// A known-fix context over `home`, logging into `log`.
fn build_ctx(home: &FakeHome, log: &Arc<ReplayLog>) -> KnownFixCtx {
    let root = home.path().to_path_buf();
    let app_folder = root.join(APP_FOLDER);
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

/// What each TypeScript case scripted its wine commands to answer (its `wine:` member); `0` for the rest.
fn wine_script(case: &str) -> WineScript {
    match case {
        "known_fixes--run-in-prefix-nonzero-exit-warns-and-goes-on" => Box::new(|parts| {
            if parts.first().is_some_and(|p| p.ends_with("fail.exe")) {
                WineRun {
                    code: Some(3),
                    stderr: String::new(),
                }
            } else {
                wine_ok(parts)
            }
        }),
        "known_fixes--dll-override-other-apps-and-a-failed-write" => Box::new(|_| WineRun {
            code: Some(1),
            stderr: "wine: scripted failure".to_string(),
        }),
        _ => Box::new(wine_ok),
    }
}

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("build the replay runtime")
}

// ---------------------------------------------------------------------------------------------
// The recorded values
// ---------------------------------------------------------------------------------------------

fn settings_of(home: &FakeHome, value: &Value) -> GameSettingsView {
    serde_json::from_value(home.expand(value)).expect("a recorded settings object decodes")
}

fn path_of(home: &FakeHome, value: &Value) -> Option<PathBuf> {
    value.as_str().map(|p| PathBuf::from(home.expand_text(p)))
}

fn env_entries(value: &Value) -> Vec<EnvEntry> {
    value
        .as_array()
        .map(|items| {
            items
                .iter()
                .map(|e| EnvEntry {
                    key: e["key"].as_str().unwrap_or_default().to_string(),
                    value: e["value"].as_str().unwrap_or_default().to_string(),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// `value`'s `enviromentOptions` with every entry after the first `keep` sorted by key (stably): the order delta's
/// canonical form. A value with no such list is left alone.
fn sort_env_after(value: &mut Value, keep: usize) {
    let Some(list) = value
        .get_mut("enviromentOptions")
        .and_then(Value::as_array_mut)
    else {
        return;
    };
    if list.len() > keep {
        list[keep..].sort_by(|a, b| a["key"].as_str().cmp(&b["key"].as_str()));
    }
}

/// An applied-env line with the items of each run of one source sorted by key (the order delta's canonical form).
fn sort_env_line(line: &str) -> String {
    let Some((prefix, items)) = line.split_once("known-fix env applied: ") else {
        return line.to_string();
    };
    let items: Vec<&str> = items.split("; ").collect();
    let source_of = |item: &str| item.rsplit_once(" (").map(|(_, s)| s.to_string());
    let mut out: Vec<&str> = Vec::new();
    let mut run: Vec<&str> = Vec::new();
    let mut run_source: Option<String> = None;
    for item in items {
        let source = source_of(item);
        if source != run_source {
            run.sort();
            out.append(&mut run);
            run_source = source;
        }
        run.push(item);
    }
    run.sort();
    out.append(&mut run);
    format!("{prefix}known-fix env applied: {}", out.join("; "))
}

/// The line the Rust writes for a recorded one (the path deltas of the module doc); a line without a delta is itself.
fn rust_line_of(recorded: &str, install_root: &str) -> String {
    if let Some(rest) = recorded.strip_prefix("readPeImportedDllNames: rust scan failed for \"") {
        if let Some((_, error)) = rest.split_once("\": ") {
            return format!("readPeImportedDllNames: rust scan failed: {error}");
        }
    }
    if let Some((head, tail)) = recorded.split_once(", exeOverride ") {
        if let Some(relative) = tail.strip_prefix(&format!("{install_root}/")) {
            return format!("{head}, exeOverride {relative}");
        }
    }
    // The DLL-override warning carried wine's stderr after its exit code; the Rust logs the exit code alone (WR-04).
    if recorded.contains("did not confirm success (code=") {
        if let Some((head, _)) = recorded.split_once(", stderr=") {
            return format!("{head})");
        }
    }
    if let Some((head, _)) = recorded.split_once("could not be verified (Error: ENOENT") {
        return format!(
            "{head}could not be verified (No such file or directory (os error 2)), using the default executable."
        );
    }
    recorded.to_string()
}

// ---------------------------------------------------------------------------------------------
// The replay
// ---------------------------------------------------------------------------------------------

/// Replays one step; every difference from the recording is a problem line.
fn replay_step(
    case: &Case,
    step: &Step,
    home: &FakeHome,
    fix: &KnownFixCtx,
    ports: &ReplayKnownFixPorts,
    log: &ReplayLog,
) -> Vec<String> {
    let input = step.input();
    let result = step.result();
    let app_id = input["appId"].as_str().unwrap_or_default().to_string();
    let install_root_text = input["installRoot"].as_str().map(str::to_string);
    let mut problems = Vec::new();
    let order_delta = ORDER_DELTA_CASES.contains(&case.id.as_str());
    let rt = runtime();

    let (mut answer, mut want): (Value, Value) = match step.op() {
        "apply" => {
            let settings = settings_of(home, &input["settings"]);
            let root = path_of(home, &input["installRoot"]);
            let exe = path_of(home, &input["exePath"]);
            let out = rt.block_on(apply(
                ports,
                fix,
                &app_id,
                settings,
                root.as_deref(),
                exe.as_deref(),
            ));
            let mut got = settings_value(&out);
            let mut want = result["answer"].clone();
            if order_delta {
                let user = input["settings"]["enviromentOptions"]
                    .as_array()
                    .map_or(0, Vec::len);
                sort_env_after(&mut got, user);
                sort_env_after(&mut want, user);
            }
            (got, want)
        }
        "dllOverrides" => {
            let settings = settings_of(home, &input["settings"]);
            let out = rt.block_on(apply_dll_overrides(ports, fix, &app_id, settings));
            (settings_value(&out), result["answer"].clone())
        }
        "cfgLines" => (
            json!(shim_feature_cfg_lines(fix, &app_id)),
            result["answer"].clone(),
        ),
        "commandParts" => {
            let exe = path_of(home, &input["exePath"]).expect("a recorded exe path");
            let root = path_of(home, &input["installRoot"]);
            let parts = launch_command_parts(fix, &app_id, &exe, root.as_deref(), &[]);
            (
                home.normalise(&json!(parts)),
                home.normalise(&home.expand(&result["answer"])),
            )
        }
        "userEnv" => {
            let base = settings_of(home, &input["base"]);
            let user = env_entries(&input["user"]);
            let out = with_user_game_env(base, &user);
            (settings_value(&out), result["answer"].clone())
        }
        other => {
            problems.push(format!(
                "the recording holds an op this replay does not know: {other}"
            ));
            return problems;
        }
    };

    // The answer, in the recording's spelling (`<HOME>` for the profile).
    answer = home.normalise(&answer);
    want = home.normalise(&home.expand(&want));
    if answer != want {
        problems.push(format!(
            "answer: recorded {want}, the Rust answered {answer}"
        ));
    }

    // The wine commands the applier ran itself.
    let got_commands = home.normalise(&Value::Array(ports.take_wine_commands()));
    let want_commands = result["wineCommands"].clone();
    if got_commands != want_commands {
        problems.push(format!(
            "wineCommands: recorded {want_commands}, the Rust ran {got_commands}"
        ));
    }

    // The logged lines, in order, with the named deltas applied to the recorded ones.
    let root_text = install_root_text.unwrap_or_default();
    let mut want_logs: Vec<(String, String)> = result["logs"]
        .as_array()
        .map(|lines| {
            lines
                .iter()
                .map(|l| {
                    (
                        l["level"].as_str().unwrap_or_default().to_string(),
                        rust_line_of(l["message"].as_str().unwrap_or_default(), &root_text),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    let mut got_logs: Vec<(String, String)> = log
        .take()
        .into_iter()
        .map(|(level, line)| {
            (
                level,
                home.normalise(&json!(line))
                    .as_str()
                    .unwrap_or_default()
                    .to_string(),
            )
        })
        .collect();
    if order_delta {
        for (_, line) in want_logs.iter_mut().chain(got_logs.iter_mut()) {
            *line = sort_env_line(line);
        }
        want_logs.sort();
        got_logs.sort();
    }
    if got_logs != want_logs {
        problems.push(format!(
            "logs: recorded {want_logs:?}, the Rust logged {got_logs:?}"
        ));
    }
    problems
}

/// Replays every step of one case in a fresh fake HOME; the problems found, each naming its step.
fn replay_case(case: &Case) -> Vec<String> {
    let home = FakeHome::for_case(case);
    let log = ReplayLog::new();
    let fix = build_ctx(&home, &log);
    let scripted = Scripted::new(case, &home);
    let ports = ReplayKnownFixPorts::new(Arc::clone(&scripted), wine_script(&case.id));
    let mut problems = Vec::new();
    for (index, step) in case.steps().iter().enumerate() {
        scripted.begin(step);
        let mut found = replay_step(case, step, &home, &fix, &ports, &log);
        if let Err(more) = scripted.finish() {
            found.extend(more);
        }
        problems.extend(
            found
                .into_iter()
                .map(|p| format!("{} step {index} ({}): {p}", case.id, step.op())),
        );
    }
    problems
}

fn family() -> (Vec<Case>, common::Manifest) {
    let (cases, manifest) = load_family(FAMILY).expect("the known_fixes family loads");
    assert!(
        manifest.count >= KNOWN_FIXES_FLOOR && manifest.floor >= KNOWN_FIXES_FLOOR,
        "the family holds {} cases (manifest floor {}), below this test's floor {KNOWN_FIXES_FLOOR}",
        manifest.count,
        manifest.floor
    );
    (cases, manifest)
}

fn case_named<'a>(cases: &'a [Case], id: &str) -> &'a Case {
    cases
        .iter()
        .find(|c| c.id == id)
        .unwrap_or_else(|| panic!("the family holds no case {id}"))
}

// ---------------------------------------------------------------------------------------------
// The tests
// ---------------------------------------------------------------------------------------------

/// SC2's bundled-fix proof, the tracer: the Rust applier reads the bundled `1603180-steam.json`, answers settings whose
/// env holds `CX_GRAPHICS_BACKEND=dxvk` once, logs the recorded known-fix env line, and makes no call the recording lacks
/// (a GameMaker tree is never scanned: the tier-1 pin is checked before any scan).
#[test]
fn the_bundled_mining_mechs_fix_reaches_the_launch_settings() {
    let (cases, _) = family();
    let case = case_named(&cases, TRACER);
    let problems = replay_case(case);
    assert!(problems.is_empty(), "{}", problems.join("\n"));

    // The recording is held, and so is the fact it states: one entry, once.
    let home = FakeHome::for_case(case);
    let log = ReplayLog::new();
    let fix = build_ctx(&home, &log);
    let scripted = Scripted::new(case, &home);
    let ports = ReplayKnownFixPorts::new(Arc::clone(&scripted), wine_script(&case.id));
    let step = &case.steps()[0];
    scripted.begin(step);
    let input = step.input();
    let out = runtime().block_on(apply(
        &ports,
        &fix,
        "1603180",
        settings_of(&home, &input["settings"]),
        path_of(&home, &input["installRoot"]).as_deref(),
        path_of(&home, &input["exePath"]).as_deref(),
    ));
    let backend: Vec<&str> = out
        .environment_options
        .iter()
        .filter(|e| e.key == "CX_GRAPHICS_BACKEND")
        .map(|e| e.value.as_str())
        .collect();
    assert_eq!(backend, ["dxvk"]);
    let lines = log.take();
    assert_eq!(
        lines,
        [(
            "info".to_string(),
            "Steam 1603180: known-fix env applied: CX_GRAPHICS_BACKEND=dxvk (tier-1)".to_string()
        )]
    );
    assert!(scripted.finish().is_ok());
}

/// Every recorded case replays at the floor: all fifty, every step, answer, wine command, Rust call, status frame and log
/// line. The count is held by the loader (no vacuous pass) and by this test's own floor.
#[test]
fn every_known_fixes_case_replays_through_the_rust_applier() {
    let (cases, manifest) = family();
    let mut problems = Vec::new();
    for case in &cases {
        problems.extend(replay_case(case));
    }
    assert!(
        problems.is_empty(),
        "{} problem(s):\n{}",
        problems.len(),
        problems.join("\n")
    );
    assert!(
        cases.len() >= KNOWN_FIXES_FLOOR,
        "replayed {} cases, below the floor {KNOWN_FIXES_FLOOR}",
        cases.len()
    );
    report(FAMILY, cases.len(), manifest.floor);
}

/// The bundled HOARD (63000) profile answers `fix.wgl.hideExtensions=WGL_ARB_create_context*` (SC2's second bundled
/// proof), and the Rust applier makes no call for it (a profile with neither registry nor dllOverrides).
#[test]
fn the_bundled_hoard_profile_answers_its_shim_feature_line() {
    let (cases, _) = family();
    let case = case_named(&cases, "known_fixes--bundled-hoard-shim-feature-line");
    let problems = replay_case(case);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    let home = FakeHome::for_case(case);
    let log = ReplayLog::new();
    let fix = build_ctx(&home, &log);
    assert_eq!(
        shim_feature_cfg_lines(&fix, "63000"),
        ["fix.wgl.hideExtensions=WGL_ARB_create_context*"]
    );
    assert!(log.take().is_empty());
}

/// T-97-14: a `runInPrefix` entry outside the install root is refused and logged, and no wine command runs for it.
#[test]
fn a_run_in_prefix_entry_outside_the_install_root_is_refused() {
    let (cases, _) = family();
    let case = case_named(
        &cases,
        "known_fixes--run-in-prefix-outside-the-install-root-refused",
    );
    let problems = replay_case(case);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    let step = &case.steps()[0];
    let refused = step.result()["logs"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|l| l["message"].as_str())
        .filter(|m| m.contains("outside the install root"))
        .count();
    assert_eq!(refused, 3, "the recording refuses three entries");
    let commands = step.result()["wineCommands"].as_array().unwrap().len();
    assert_eq!(commands, 1, "only the contained entry ran");
}

/// T-97-15: a fix env naming `CX_BOTTLE` is appended, not filtered, and the settings' bottle stays the launch's.
#[test]
fn a_fix_env_naming_cx_bottle_cannot_redirect_the_bottle() {
    let (cases, _) = family();
    let case = case_named(
        &cases,
        "known_fixes--tier1-env-naming-cx-bottle-is-appended-not-filtered",
    );
    let problems = replay_case(case);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    let home = FakeHome::for_case(case);
    let log = ReplayLog::new();
    let fix = build_ctx(&home, &log);
    let scripted = Scripted::new(case, &home);
    let ports = ReplayKnownFixPorts::new(Arc::clone(&scripted), wine_script(&case.id));
    let step = &case.steps()[0];
    let before = settings_of(&home, &step.input()["settings"]);
    let bottle = before.wine_crossover_bottle.clone();
    let out = runtime().block_on(apply(&ports, &fix, "206060", before, None, None));
    assert_eq!(
        out.wine_crossover_bottle, bottle,
        "the bottle is the settings' own"
    );
    let cx_bottle: Vec<&str> = out
        .environment_options
        .iter()
        .filter(|e| e.key == "CX_BOTTLE")
        .map(|e| e.value.as_str())
        .collect();
    assert_eq!(
        cx_bottle,
        [bottle.as_str(), "Evil"],
        "the launch's own entry first, the fix's appended after it (the wine env builder sets CX_BOTTLE last)"
    );
}

/// T-97-16: the remote layer's tier 1 applies and its tier 2 is ignored (no registry call, no shim feature line).
#[test]
fn the_remote_layers_tier_two_is_ignored() {
    let (cases, _) = family();
    let case = case_named(
        &cases,
        "known_fixes--remote-layer-tier1-applies-and-tier2-is-ignored",
    );
    let problems = replay_case(case);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    let steps = case.steps();
    assert_eq!(
        steps[0].rust().len(),
        0,
        "the registry step is never called"
    );
    assert_eq!(
        steps[1].result()["answer"],
        json!([]),
        "no shim feature line"
    );
}

/// Precedence: the user's env beats tier 1 (it comes first, a later same-named entry wins), and a user-pinned backend is
/// never overwritten by the GameMaker default (the scan is not even asked).
#[test]
fn the_user_env_beats_tier_one_and_the_gamemaker_default() {
    let (cases, _) = family();
    for id in [
        "known_fixes--tier1-env-is-appended-after-the-user-env",
        "known_fixes--gamemaker-default-user-env-pins-the-backend",
        "known_fixes--tier1-env-pins-the-backend-before-the-gamemaker-scan",
    ] {
        let problems = replay_case(case_named(&cases, id));
        assert!(problems.is_empty(), "{}", problems.join("\n"));
    }
}

/// A fix failure logs and the launch continues: a rejected registry call, winetricks call and overlay call each leave the
/// settings the launch had (and the tier-1 env after them), and the applier answers.
#[test]
fn a_failing_fix_step_logs_and_the_launch_continues() {
    let (cases, _) = family();
    for id in [
        "known_fixes--tier2-registry-call-rejects-warns-and-goes-on",
        "known_fixes--winetricks-install-rejects-warns-and-goes-on",
        "known_fixes--gstreamer-overlay-call-rejects-warns-and-goes-on",
        "known_fixes--run-in-prefix-nonzero-exit-warns-and-goes-on",
        "known_fixes--gamemaker-default-scan-rejects-reads-as-no-match",
    ] {
        let problems = replay_case(case_named(&cases, id));
        assert!(problems.is_empty(), "{}", problems.join("\n"));
    }
}

/// WR-04, T-97.1-49: a DLL-override write that fails logs its exit code and none of wine's stderr, whatever the stderr holds
/// (wine prints bottle and prefix paths there).
#[test]
fn a_failed_dll_override_write_logs_its_code_and_never_its_stderr() {
    let (cases, _) = family();
    let case = case_named(
        &cases,
        "known_fixes--dll-override-other-apps-and-a-failed-write",
    );
    let home = FakeHome::for_case(case);
    let log = ReplayLog::new();
    let fix = build_ctx(&home, &log);
    let scripted = Scripted::new(case, &home);
    let marker = "STDERRMARKER7f3a";
    let hostile = format!(
        "wine: created the configuration directory '{}/Library/Bottle' {marker}",
        home.text()
    );
    let ports = ReplayKnownFixPorts::new(
        Arc::clone(&scripted),
        Box::new(move |_| WineRun {
            code: Some(1),
            stderr: hostile.clone(),
        }),
    );
    let step = case
        .steps()
        .into_iter()
        .find(|s| s.input()["appId"] == "3410180")
        .expect("the recorded failing write");
    let settings = settings_of(&home, &step.input()["settings"]);
    runtime().block_on(apply_dll_overrides(&ports, &fix, "3410180", settings));
    let lines = log.take();
    assert_eq!(lines.len(), 1, "{lines:?}");
    let (level, line) = &lines[0];
    assert_eq!(level, "warn");
    assert_eq!(
        line,
        "Steam 3410180: DLL override nvapi64 did not confirm success (code=1)"
    );
    assert!(!line.contains(marker) && !line.contains(&home.text()));
}

/// The Godot default on the bridge: a Godot exe gets the one nvapi64 write through the bridge's own wine command, and an exe
/// of another engine gets none.
#[test]
fn a_godot_exe_gets_the_nvapi64_override_in_the_bridge_bottle() {
    let (cases, _) = family();
    let case = case_named(
        &cases,
        "known_fixes--dll-override-other-apps-and-a-failed-write",
    );
    let home = FakeHome::for_case(case);
    let log = ReplayLog::new();
    let fix = build_ctx(&home, &log);
    let ports = ReplayKnownFixPorts::new(Scripted::new(case, &home), Box::new(wine_ok));
    let settings = settings_of(&home, &case.steps()[0].input()["settings"]);
    let dir = PathBuf::from(home.text()).join("godot-default");
    std::fs::create_dir_all(&dir).unwrap();
    let other = dir.join("Other.exe");
    std::fs::write(&other, "MZ nvapi_QueryInterface").unwrap();
    let godot = dir.join("Some Godot Game.exe");
    std::fs::write(&godot, "MZ Godot Engine v4.4 nvapi_QueryInterface").unwrap();

    runtime().block_on(apply_godot_default(&ports, &fix, "999", &settings, &other));
    assert!(ports.take_wine_commands().is_empty());
    runtime().block_on(apply_godot_default(&ports, &fix, "999", &settings, &godot));
    let commands = ports.take_wine_commands();
    assert_eq!(commands.len(), 1, "{commands:?}");
    assert_eq!(
        commands[0]["commandParts"],
        json!([
            "reg",
            "add",
            "HKEY_CURRENT_USER\\Software\\Wine\\AppDefaults\\Some Godot Game.exe\\DllOverrides",
            "/v",
            "nvapi64",
            "/t",
            "REG_SZ",
            "/d",
            "",
            "/f"
        ])
    );
}
