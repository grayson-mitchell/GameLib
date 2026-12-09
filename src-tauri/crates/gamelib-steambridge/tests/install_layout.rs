//! SC1's "same installed layout" through the install op itself (95.2-09): the place family's trees, run through
//! `ops::dispatch("steambridge_install", ...)` with the production `place::place_shim` behind the op's steps
//! port, must leave the game folder exactly as the TypeScript recorded it.
//!
//! `golden_place.rs` pins the placement leg and `golden_install_flow.rs` the order of the install; this test
//! pins the glue between them: the root the op derives from the resolved exe, and the arguments it hands
//! placement. For each selected case:
//! - the case's tree and fake built shims are seeded as `golden_place.rs` seeds them (`common::tree`,
//!   `common::write_built_shims`);
//! - the op runs over fakes for everything but placement (a depot that finishes, recording library, poll,
//!   notifier, frontend and fix reporter), and a steps port ([`LayoutSteps`]) that answers the recorded exe,
//!   holds the `PlaceArgs` the op built to the recorded place input, and calls the real `place_shim`;
//! - the placement's scans are the recording's ([`LayoutScans`]); once every recorded scan is used up, the
//!   scans the flow makes after placement (the launch DRM-wrapper read for the mode) answer a fixed
//!   no-SteamStub, no-CEG reply, because the layout is the placement's and the mode is held by
//!   `golden_install_flow`;
//! - the game folder's manifest after the run equals the recorded `tree`, and every file outside the case's
//!   own bottle (a sibling per-game bottle seeded beside it included) is byte-identical to before.
//!
//! The case selection is checked, not assumed: every listed case must be a one-step `placed` or `placed-miss`
//! recording with no persisted placement state, whose exe sits in the app's own per-game bottle, and both
//! `verified-reinstall` cases must be in the list.
//!
//! One slot, one turn: the install context lives in a process-wide slot, so every test here takes [`TURN`].
//! Unix only: a case seeds symlinks, and a recorded path is `/`-separated.
#![cfg(unix)]

mod common;

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use common::tree::{list_files, seed_bridge_bottle, tree_manifest, SeededTree};
use common::{
    load_family, place_args_of, place_ctx, report, write_built_shims, Case, FakeHome, Scripted,
    Step,
};
use gamelib_steambridge::install::ports::{
    DepotInstall, FixReporter, InstallLibrary, InstallPollOps, InstallSteps, Notifier,
};
use gamelib_steambridge::install::{self, InstallCtx};
use gamelib_steambridge::ops;
use gamelib_steambridge::place::{place_shim, PlaceArgs};
use gamelib_steambridge::ports::{BridgeCtx, BridgeEngine, PeScans};
use gamelib_steambridge::redist::RedistInstallArgs;
use gamelib_steaminstall::bridge_facts::bridge_bottle_name_for;
use gamelib_steaminstall::ports::Frontend;
use serde_json::{json, Value};

/// The cases run through the install op. Both `verified-reinstall` recordings (Avernum 6 and Planet Crafter)
/// and fresh placements (`none`) into the case app's own per-game bottle, covering an x86 and an x64 shim, a
/// shim that is placed clean and one placed with a coverage miss, and an Unreal title.
const INSTALL_LAYOUT_CASES: &[&str] = &[
    "place--avernum6-206060-x86-init-only-imports",
    "place--planet-crafter-1284190-unity-x64-mono-managed",
    "place--x86-placed-fresh-original-backed-up",
    "place--x86-no-original-on-disk-fresh-copy",
    "place--x64-placed-from-the-x64-shim",
    "place--importer-pe-covered-stays-clean",
    "place--runtime-loaded-x86-dll",
    "place--unreal-engine-steamworks-dll-covered-by-the-shipping-exe",
];

/// The floor this test carries itself: the count measured when the list was written.
const INSTALL_LAYOUT_FLOOR: usize = 8;

/// The app id of the sibling per-game bottle every run seeds beside the case's own.
const SIBLING_APP: &str = "9999999";

/// Serialises the tests that take the process's one install slot.
static TURN: Mutex<()> = Mutex::new(());

fn turn() -> MutexGuard<'static, ()> {
    TURN.lock().unwrap_or_else(|e| e.into_inner())
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

// ---------------------------------------------------------------------------------------------
// The scans
// ---------------------------------------------------------------------------------------------

/// The scan port of a layout run: each call is answered from the step's recorded `rust` entry with the same
/// channel and arguments; when every recorded entry is used, a later scan of the three DRM-wrapper channels
/// gets a fixed no-SteamStub, no-CEG reply and is counted. Any other call is a problem and fails closed.
struct LayoutScans {
    entries: Mutex<Vec<(Value, bool)>>,
    problems: Mutex<Vec<String>>,
    after_placement: AtomicUsize,
    home_text: String,
}

impl LayoutScans {
    fn new(step: &Step, home: &FakeHome) -> Arc<LayoutScans> {
        Arc::new(LayoutScans {
            entries: Mutex::new(
                step.rust()
                    .iter()
                    .map(|e| (home.expand(e), false))
                    .collect(),
            ),
            problems: Mutex::new(Vec::new()),
            after_placement: AtomicUsize::new(0),
            home_text: home.text(),
        })
    }

    fn take(&self, channel: &str, args: Vec<Value>) -> Result<Value, String> {
        let args = Value::Array(args);
        let mut entries = lock(&self.entries);
        for (entry, used) in entries.iter_mut() {
            if !*used && entry["channel"] == channel && entry["args"] == args {
                *used = true;
                return match entry.get("reject") {
                    Some(Value::String(reject)) => Err(reject.clone()),
                    Some(other) if !other.is_null() => Err(other.to_string()),
                    _ => Ok(entry.get("reply").cloned().unwrap_or(Value::Null)),
                };
            }
        }
        if entries.iter().all(|(_, used)| *used) {
            let fixed = match channel {
                "scan_contained_real" => Some(json!({ "real": args[0]["path"] })),
                "scan_steamstub_section" => Some(json!({ "drmWrapper": "none" })),
                "scan_steam_drm" => {
                    Some(json!({ "parsed": true, "readError": null, "cegMarkers": [] }))
                }
                _ => None,
            };
            if let Some(reply) = fixed {
                self.after_placement.fetch_add(1, Ordering::SeqCst);
                return Ok(reply);
            }
        }
        lock(&self.problems).push(format!(
            "{channel}: no unused recorded call with the arguments {}",
            args.to_string().replace(&self.home_text, "<HOME>")
        ));
        Err(format!("scripted:{channel}:unrecorded"))
    }

    /// Every recorded call the run never made, and every call it made that the recording does not hold.
    fn finish(&self) -> Vec<String> {
        let mut out = std::mem::take(&mut *lock(&self.problems));
        for (entry, used) in lock(&self.entries).iter() {
            if !*used {
                out.push(format!(
                    "{}: recorded, but the run never made it",
                    entry["channel"].as_str().unwrap_or("<no channel>")
                ));
            }
        }
        out
    }
}

impl PeScans for LayoutScans {
    fn steam_api_imports(&self, exe: &Path, app_id: &str) -> Result<Value, String> {
        self.take(
            "scan_steam_api_imports",
            vec![json!({ "exePath": exe.to_string_lossy(), "appId": app_id })],
        )
    }
    fn pe_imported_dlls(&self, exe: &Path) -> Result<Value, String> {
        self.take(
            "scan_pe_imported_dlls",
            vec![json!({ "exePath": exe.to_string_lossy() })],
        )
    }
    fn contained_real(&self, path: &Path, root: &Path) -> Result<Value, String> {
        self.take(
            "scan_contained_real",
            vec![json!({ "path": path.to_string_lossy(), "rootDir": root.to_string_lossy() })],
        )
    }
    fn steam_drm(&self, exe: &Path) -> Result<Value, String> {
        self.take(
            "scan_steam_drm",
            vec![json!({ "exePath": exe.to_string_lossy() })],
        )
    }
    fn steamstub_section(&self, exe: &Path) -> Result<Value, String> {
        self.take(
            "scan_steamstub_section",
            vec![json!({ "exePath": exe.to_string_lossy() })],
        )
    }
}

// ---------------------------------------------------------------------------------------------
// The steps port and the other fakes
// ---------------------------------------------------------------------------------------------

/// The steps port of a layout run: the resolve answers the recorded exe, placement is the real
/// `place::place_shim` after the arguments the op built are held to the recorded place input, and the redist
/// pass is never reached (the op's arguments carry `redistSkipped`).
struct LayoutSteps {
    bridge: BridgeCtx,
    exe: String,
    want: PlaceArgs,
    app_id: String,
    problems: Mutex<Vec<String>>,
    placed: AtomicUsize,
}

impl LayoutSteps {
    fn problem(&self, text: String) {
        lock(&self.problems).push(text);
    }
}

impl InstallSteps for LayoutSteps {
    fn resolve_launch_exe(&self, app_id: &str) -> Option<String> {
        if app_id != self.app_id {
            self.problem(format!("the exe was resolved for {app_id}"));
            return None;
        }
        Some(self.exe.clone())
    }

    fn place_shim(&self, args: &PlaceArgs) -> Value {
        self.placed.fetch_add(1, Ordering::SeqCst);
        if args.app_id != self.want.app_id {
            self.problem(format!("placement app id {}", args.app_id));
        }
        if args.game_exe_path != self.want.game_exe_path {
            self.problem(format!(
                "placement exe {}, recorded {}",
                args.game_exe_path, self.want.game_exe_path
            ));
        }
        if args.bottle_name != self.want.bottle_name {
            self.problem(format!(
                "placement bottle {:?}, the app's per-game bottle is {:?}",
                args.bottle_name, self.want.bottle_name
            ));
        }
        if args.game_install_root != self.want.game_install_root {
            self.problem(format!(
                "placement root {:?}, recorded {:?}",
                args.game_install_root, self.want.game_install_root
            ));
        }
        if args.persisted_interface_versions.is_some()
            || args.persisted_original_fingerprints.is_some()
        {
            self.problem("the op handed placement persisted state".to_string());
        }
        place_shim(&self.bridge, args).to_json()
    }

    fn redist(&self, _: &RedistInstallArgs) -> Result<Value, String> {
        self.problem("the redist pass was reached".to_string());
        Err("unused".to_string())
    }
}

/// Every other port of the install context: a depot that finishes, and recorders for the rest. A call the layout
/// run must never make (the engine's removal, a fix report) is recorded as a problem.
#[derive(Default)]
struct Fakes {
    problems: Mutex<Vec<String>>,
    notified: AtomicUsize,
    installed: Mutex<Vec<(String, String)>>,
}

impl DepotInstall for Fakes {
    fn install(&self, _: Value) -> Result<Value, String> {
        Ok(json!({ "result": { "status": "done" } }))
    }
}

impl InstallPollOps for Fakes {
    /// The finalized marker is part of every install; the install stop belongs to a dead end only.
    fn op(&self, op: &str, _: Value) -> Result<Value, String> {
        if op != "steampoll_bridge_finalized" {
            lock(&self.problems).push(format!("the poll op {op} was called"));
        }
        Ok(Value::Null)
    }
}

impl InstallLibrary for Fakes {
    fn bridge_installed(&self, app_id: &str, install_path: &str) -> Result<(), String> {
        lock(&self.installed).push((app_id.to_string(), install_path.to_string()));
        Ok(())
    }
    fn bridge_failed(&self, _: &str, _: bool) -> Result<(), String> {
        Ok(())
    }
    fn title(&self, _: &str) -> Option<String> {
        Some("Layout Title".to_string())
    }
}

impl BridgeEngine for Fakes {
    fn op(&self, op: &str, _: Value) -> Result<Value, String> {
        lock(&self.problems).push(format!("the engine op {op} was called"));
        Err("unused".to_string())
    }
}

impl FixReporter for Fakes {
    fn report_ceg(&self, _: &str) {
        lock(&self.problems).push("a CEG fix was reported".to_string());
    }
}

impl Notifier for Fakes {
    fn notify(&self, _: &str, _: &'static str, _: &'static str) {
        self.notified.fetch_add(1, Ordering::SeqCst);
    }
}

impl Frontend for Fakes {
    fn emit(&self, _: &str, _: Value) {}
    fn bus(&self, _: &str, _: Value) {}
}

// ---------------------------------------------------------------------------------------------
// One layout run
// ---------------------------------------------------------------------------------------------

/// The step's recorded place input, as the `PlaceArgs` the op must build: the recorded exe, the app's own
/// per-game bottle (the recording names it by the exe's place, never an option) and the recorded root.
fn wanted_place_args(step: &Step, home: &FakeHome) -> PlaceArgs {
    let recorded = place_args_of(step, home);
    let app = recorded["appId"].as_str().expect("an app id").to_string();
    let bottle = bridge_bottle_name_for(&app).expect("a numeric app id names a bottle");
    if let Some(named) = recorded.get("bottleName") {
        assert_eq!(named, &json!(bottle), "the recording names another bottle");
    }
    PlaceArgs {
        app_id: app,
        game_exe_path: recorded["gameExePath"]
            .as_str()
            .expect("a recorded exe")
            .to_string(),
        bottle_name: Some(bottle),
        persisted_interface_versions: None,
        persisted_original_fingerprints: None,
        game_install_root: recorded["gameInstallRoot"].as_str().map(str::to_string),
    }
}

/// Whether a recording can be a layout case, and why not: one `placed` or `placed-miss` step with no
/// persisted placement state, whose exe sits in the app's own per-game bottle and whose answer carries no CEG
/// signal (a CEG title's bottle is removed, so it has no layout).
fn layout_ineligible(case: &Case) -> Option<String> {
    let steps = case.steps();
    if steps.len() != 1 {
        return Some(format!("{} steps", steps.len()));
    }
    let step = &steps[0];
    let status = step.result()["status"].as_str().unwrap_or_default();
    if !matches!(status, "placed" | "placed-miss") {
        return Some(format!("status {status}"));
    }
    let opts = &step.input()["opts"];
    for key in [
        "persistedInterfaceVersions",
        "persistedOriginalFingerprints",
    ] {
        if !opts[key].is_null() {
            return Some(format!("persisted state ({key})"));
        }
    }
    if step.tree().is_none() {
        return Some("no recorded tree".to_string());
    }
    if step.result()["drm"]["kind"] == "ceg" {
        return Some("a CEG signal".to_string());
    }
    let app = step.input()["appId"].as_str().unwrap_or_default();
    let Some(bottle) = bridge_bottle_name_for(app) else {
        return Some("no per-game bottle".to_string());
    };
    let exe = step.input()["gameExePath"].as_str().unwrap_or_default();
    let inside = format!("/Bottles/{bottle}/");
    if !exe.contains(&inside) {
        return Some(format!("an exe outside {bottle}"));
    }
    if let Some(named) = opts.get("bottleName").filter(|v| !v.is_null()) {
        if named != &json!(bottle) {
            return Some("another bottle named".to_string());
        }
    }
    None
}

/// Every file under `home` outside the case's own bottle, with its bytes: what a layout run must not change.
fn outside_snapshot(home: &FakeHome, bottle: &str) -> BTreeMap<String, Vec<u8>> {
    let own = format!("<HOME>/Library/Application Support/CrossOver/Bottles/{bottle}/");
    list_files(home.path())
        .into_iter()
        .filter(|rel| !rel.starts_with(&own))
        .map(|rel| {
            let path = home.path().join(rel.trim_start_matches("<HOME>/"));
            let bytes = std::fs::read(path).unwrap_or_default();
            (rel, bytes)
        })
        .collect()
}

/// Runs `case` through the install op and returns what differs from the recording. The caller holds [`TURN`].
fn run_layout(case: &Case) -> Vec<String> {
    let mut problems = Vec::new();
    let steps = case.steps();
    let step = &steps[0];
    let home = FakeHome::for_case(case);
    write_built_shims(case, &home);
    let seeded = SeededTree::seed(case, &home);
    let app = seeded.app_id.clone();
    let bottle = bridge_bottle_name_for(&app).expect("a numeric app id names a bottle");

    // A sibling per-game bottle, seeded beside the case's own with a file in its game folder.
    let (_, sibling_game) = seed_bridge_bottle(home.path(), SIBLING_APP, "SiblingGame");
    std::fs::write(sibling_game.join("steam_api.dll"), b"MZ sibling original")
        .expect("seed a sibling file");
    let before = outside_snapshot(&home, &bottle);

    let scripted = Scripted::new(case, &home);
    let scans = LayoutScans::new(step, &home);
    let bridge = place_ctx(scans.clone(), &scripted, &home);
    let want = wanted_place_args(step, &home);
    let steps_port = Arc::new(LayoutSteps {
        bridge: place_ctx(scans.clone(), &scripted, &home),
        exe: want.game_exe_path.clone(),
        want,
        app_id: app.clone(),
        problems: Mutex::new(Vec::new()),
        placed: AtomicUsize::new(0),
    });
    let fakes = Arc::new(Fakes::default());
    let ctx = InstallCtx {
        depot: fakes.clone(),
        poll: fakes.clone(),
        library: fakes.clone(),
        steps: steps_port.clone(),
        engine: fakes.clone(),
        fixes: fakes.clone(),
        notifier: fakes.clone(),
        frontend: fakes.clone(),
        user_home: home.path().to_path_buf(),
        platform: "darwin",
        shutdown: gamelib_core::shutdown::global().clone(),
    };
    install::install_for_test(Arc::new(ctx));
    let owed_before = install::finish::owed_count_for(&app);
    let answer = ops::dispatch(
        "steambridge_install",
        Some(&bridge),
        &[json!({
            "appId": app,
            "installArgs": {},
            "redistSkipped": "the layout run does not reach the redist pass",
            "removal": {
                "selfKey": format!("steam:{app}"),
                "protectedRoots": [home.text()],
                "protectedNames": [],
            },
        })],
    );
    let owed = install::finish::owed_count_for(&app) > owed_before;
    let finished = owed.then(|| {
        ops::dispatch(
            "steambridge_install_finish",
            Some(&bridge),
            &[json!({ "appId": app })],
        )
    });
    install::reset_for_test();

    match answer {
        Ok(answer) if answer["result"]["status"] == "done" => {}
        other => problems.push(format!(
            "{}: the op did not finish the install: {other:?}",
            case.id
        )),
    }
    if finished != Some(Ok(json!({ "sent": true }))) {
        problems.push(format!(
            "{}: a finished install owes the finish, which settled as {finished:?}",
            case.id
        ));
    }
    if steps_port.placed.load(Ordering::SeqCst) != 1 {
        problems.push(format!("{}: placement did not run exactly once", case.id));
    }
    if scans.after_placement.load(Ordering::SeqCst) == 0 {
        problems.push(format!(
            "{}: the flow made no scan after placement, so its DRM-mode leg did not run",
            case.id
        ));
    }
    problems.extend(lock(&steps_port.problems).drain(..));
    problems.extend(lock(&fakes.problems).drain(..));
    problems.extend(scans.finish());
    if lock(&fakes.installed).len() != 1 {
        problems.push(format!(
            "{}: the installed record was written {} times",
            case.id,
            lock(&fakes.installed).len()
        ));
    }

    let got = tree_manifest(&seeded.game_dir);
    if Some(&got) != step.tree() {
        problems.push(format!(
            "{}: tree recorded {}, the install op left {got}",
            case.id,
            step.tree().cloned().unwrap_or(Value::Null)
        ));
    }
    if outside_snapshot(&home, &bottle) != before {
        problems.push(format!(
            "{}: a file outside the per-game bottle changed",
            case.id
        ));
    }
    problems
}

fn place_cases() -> Vec<Case> {
    load_family("place").expect("the place family loads").0
}

fn selected(cases: &[Case]) -> Vec<&Case> {
    INSTALL_LAYOUT_CASES
        .iter()
        .map(|id| {
            cases
                .iter()
                .find(|c| c.id == *id)
                .unwrap_or_else(|| panic!("the layout case {id} is not recorded"))
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------
// The tests
// ---------------------------------------------------------------------------------------------

#[test]
fn every_layout_case_leaves_the_recorded_tree_through_the_install_op() {
    let _turn = turn();
    let cases = place_cases();
    let chosen = selected(&cases);
    let mut problems = Vec::new();
    for case in &chosen {
        problems.extend(run_layout(case));
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    report("install_layout", chosen.len(), INSTALL_LAYOUT_FLOOR);
}

#[test]
fn the_case_selection_is_checked_and_holds_both_verified_reinstalls_and_three_fresh_placements() {
    let cases = place_cases();
    assert!(
        INSTALL_LAYOUT_CASES.len() >= INSTALL_LAYOUT_FLOOR && INSTALL_LAYOUT_FLOOR >= 5,
        "{} layout cases, floor {INSTALL_LAYOUT_FLOOR}",
        INSTALL_LAYOUT_CASES.len()
    );
    let mut seen = std::collections::BTreeSet::new();
    for id in INSTALL_LAYOUT_CASES {
        assert!(seen.insert(*id), "{id} is listed twice");
    }
    for case in selected(&cases) {
        assert_eq!(layout_ineligible(case), None, "{}", case.id);
    }
    let tagged = |tag: &str| {
        INSTALL_LAYOUT_CASES
            .iter()
            .filter(|id| cases.iter().any(|c| c.id == **id && c.tag() == tag))
            .count()
    };
    let verified: Vec<&Case> = cases
        .iter()
        .filter(|c| c.tag() == "verified-reinstall")
        .collect();
    assert_eq!(verified.len(), 2, "the two verified-reinstall place cases");
    for case in verified {
        assert!(
            INSTALL_LAYOUT_CASES.contains(&case.id.as_str()),
            "{} is a verified reinstall and not a layout case",
            case.id
        );
    }
    assert_eq!(tagged("verified-reinstall"), 2);
    assert!(
        tagged("none") >= 3,
        "at least three fresh placements, got {}",
        tagged("none")
    );
    assert_eq!(tagged("none") + tagged("verified-reinstall"), seen.len());
}

#[test]
fn the_ceg_dead_end_is_not_a_layout_case_because_its_bottle_is_removed() {
    let cases = place_cases();
    let ceg: Vec<&Case> = cases.iter().filter(|c| c.tag() == "ceg-dead-end").collect();
    assert_eq!(ceg.len(), 1);
    assert!(layout_ineligible(ceg[0]).is_some());
    assert!(!INSTALL_LAYOUT_CASES.contains(&ceg[0].id.as_str()));
}

/// The guard that proves the comparison can fail: a recorded tree that differs by one size is a problem.
#[test]
fn a_layout_run_that_disagrees_with_the_recorded_tree_fails() {
    let _turn = turn();
    let cases = place_cases();
    let recorded = cases
        .iter()
        .find(|c| c.id == INSTALL_LAYOUT_CASES[0])
        .expect("the tracer case is recorded");
    let mut case = Case {
        id: recorded.id.clone(),
        text: recorded.text.clone(),
        value: recorded.value.clone(),
    };
    let size = case.value["steps"][0]["tree"][0]["size"]
        .as_u64()
        .expect("a recorded size");
    case.value["steps"][0]["tree"][0]["size"] = json!(size + 1);
    let problems = run_layout(&case);
    assert!(
        problems.iter().any(|p| p.contains("tree recorded")),
        "{problems:?}"
    );
}

/// The guard for the sibling-bottle check: a placement that wrote outside the case's bottle is caught.
#[test]
fn a_file_written_outside_the_cases_bottle_is_seen_by_the_snapshot() {
    let home = FakeHome::new();
    let (_, game) = seed_bridge_bottle(home.path(), SIBLING_APP, "SiblingGame");
    let bottle = bridge_bottle_name_for("206060").expect("a bottle");
    let before = outside_snapshot(&home, &bottle);
    std::fs::write(game.join("steam_api.dll"), b"changed").expect("write");
    assert_ne!(outside_snapshot(&home, &bottle), before);
}
