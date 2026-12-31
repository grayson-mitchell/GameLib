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
//! 95.3-12 holds the update and verify ops to the same layout: the `x64-placed-from-the-x64-shim` tree, a title
//! already placed, is run through `update::update_op_with` and `verify::verify_op_with` with the real
//! `place_shim` behind the same steps port, over a scripted depot ([`MaintFakes`]) whose job rewrites the DLL
//! with genuine bytes. The follow-ups' shim re-handover must leave the tree the place golden records.
//!
//! One slot, one turn: the install context lives in a process-wide slot, so every test here takes [`TURN`].
//! Unix only: a case seeds symlinks, and a recorded path is `/`-separated.
#![cfg(unix)]

mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use common::tree::{build_import_pe, list_files, seed_bridge_bottle, tree_manifest, SeededTree};
use common::{
    built_shim_bytes, load_family, place_args_of, place_ctx, report, write_built_shims, Case,
    FakeHome, Scripted, Step,
};
use gamelib_core::clock::Clock;
use gamelib_steambridge::install::ports::{
    DepotInstall, FixReporter, InstallLibrary, InstallPollOps, InstallSteps, Notifier,
};
use gamelib_steambridge::install::{self, InstallCtx};
use gamelib_steambridge::maintenance::ports::{Copies, MaintenanceDepot, MaintenanceLibrary};
use gamelib_steambridge::maintenance::update::{update_op_with, UpdateArgs};
use gamelib_steambridge::maintenance::verify::{verify_op_with, VerifyArgs};
use gamelib_steambridge::maintenance::MaintenanceCtx;
use gamelib_steambridge::ops;
use gamelib_steambridge::place::{place_shim, PlaceArgs};
use gamelib_steambridge::ports::{BridgeCtx, BridgeEngine, PeScans};
use gamelib_steambridge::redist::RedistInstallArgs;
use gamelib_steaminstall::bridge_facts::bridge_bottle_name_for;
use gamelib_steaminstall::plan::CancelToken;
use gamelib_steaminstall::ports::Frontend;
use serde_json::{json, Map, Value};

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
    fn notify(&self, _: Option<&str>, _: &'static str, _: &'static str) {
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

/// The steps port of a run over `step`'s tree: the recorded exe and place input, the real placement.
fn layout_steps(
    step: &Step,
    home: &FakeHome,
    scans: &Arc<LayoutScans>,
    scripted: &Arc<Scripted>,
    app: &str,
) -> Arc<LayoutSteps> {
    let want = wanted_place_args(step, home);
    Arc::new(LayoutSteps {
        bridge: place_ctx(scans.clone(), scripted, home),
        exe: want.game_exe_path.clone(),
        want,
        app_id: app.to_string(),
        problems: Mutex::new(Vec::new()),
        placed: AtomicUsize::new(0),
    })
}

/// The install context a layout run (install, update or verify) runs over.
fn layout_install_ctx(fakes: &Arc<Fakes>, steps: &Arc<LayoutSteps>, home: &FakeHome) -> InstallCtx {
    InstallCtx {
        depot: fakes.clone(),
        poll: fakes.clone(),
        library: fakes.clone(),
        steps: steps.clone(),
        engine: fakes.clone(),
        fixes: fakes.clone(),
        notifier: fakes.clone(),
        frontend: fakes.clone(),
        user_home: home.path().to_path_buf(),
        platform: "darwin",
        shutdown: gamelib_core::shutdown::global().clone(),
    }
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
    let steps_port = layout_steps(step, &home, &scans, &scripted, &app);
    let fakes = Arc::new(Fakes::default());
    let ctx = layout_install_ctx(&fakes, &steps_port, &home);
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

// ---------------------------------------------------------------------------------------------
// The update and verify ops over the same tree (95.3-12)
// ---------------------------------------------------------------------------------------------

/// The place case the maintenance runs lay: an x64 title whose `steam_api64.dll` sits in the game folder.
const MAINT_CASE: &str = "place--x64-placed-from-the-x64-shim";

/// The DLL the update replaces and the follow-ups hand over.
const MAINT_DLL: &str = "steam_api64.dll";

/// The original an earlier placement parked, from a build the job has since replaced.
const STALE_ORIGINAL: &[u8] = b"MZ stale original from the old build";

/// The depot, library, catalogue and clock of a maintenance run in one scripted fake. The jobs write into the
/// game folder as a real job would: `rewrite` is the genuine bytes it lays over the DLL, `None` for a job whose
/// changed files skip it. A job answers `job_status` (`done` or `error`).
struct MaintFakes {
    bottle: String,
    game_dir: PathBuf,
    rewrite: Option<Vec<u8>>,
    changed: Vec<String>,
    job_status: &'static str,
    jobs: AtomicUsize,
}

impl MaintFakes {
    /// One job: the rewritten DLL lands in the game folder before the job answers.
    fn job(&self) {
        if let Some(bytes) = &self.rewrite {
            std::fs::write(self.game_dir.join(MAINT_DLL), bytes).expect("the job writes the DLL");
        }
        self.jobs.fetch_add(1, Ordering::SeqCst);
    }

    fn job_answer(&self) -> Value {
        let mut answer = json!({ "status": self.job_status });
        if self.job_status == "error" {
            answer["error"] = json!("A depot chunk could not be read");
        }
        answer
    }
}

impl MaintenanceDepot for MaintFakes {
    fn update_context(&self, _: &str) -> Value {
        let steamapps = self
            .game_dir
            .parent()
            .and_then(Path::parent)
            .expect("the game folder sits in steamapps/common");
        json!({
            "bridgeBottleName": self.bottle,
            "steamappsDir": steamapps.to_string_lossy(),
            "installdir": "SyntheticGame",
            "branch": "public",
            "oldGidByDepot": [["1000001", "111"]],
        })
    }
    fn estimate(&self, _: Value, _: &CancelToken) -> Value {
        json!({
            "targetBuild": "2", "downloadBytes": 1.0, "peakBytes": 1.0,
            "oldManifestAvailable": true, "computedAt": 0.0,
        })
    }
    fn download_depots(&self, _: Value, _: &CancelToken) -> Value {
        self.job();
        let mut answer = self.job_answer();
        answer["delta"] = json!({
            "mode": "chunk", "changedFiles": self.changed, "removedFiles": [],
            "reusedBytes": 0, "cdnBytes": 1, "peakBytes": 1, "committed": true,
        });
        answer
    }
    fn verify(&self, _: Value, _: &CancelToken) -> Value {
        self.job();
        self.job_answer()
    }
    fn installed_depots(&self, _: &str, _: &str) -> Option<Value> {
        Some(json!({
            "buildid": "1",
            "installedDepots": [{ "depotId": "1000001", "manifest": "111", "size": "1" }],
        }))
    }
    fn disk_free_bytes(&self, _: &str) -> Option<f64> {
        Some(1.0e12)
    }
    fn default_steam_path(&self) -> String {
        String::new()
    }
}

/// The update and verify layout runs never reach the destructive-path guard (only the sweep does, 96.3-12): a call
/// fails closed.
impl gamelib_steaminstall::ports::SafetyOps for MaintFakes {
    fn op(&self, _: &str, _: Value) -> Result<Value, String> {
        Err("scripted:no-safety".to_string())
    }
}

impl MaintenanceLibrary for MaintFakes {
    fn update_state(&self, _: &str) -> Option<Value> {
        None
    }
    fn update_invalidate(&self, _: &str) -> Result<(), String> {
        Ok(())
    }
    fn uninstall_observe(&self, _: &str, _: &str, _: &Value, _: bool) -> Result<(), String> {
        Ok(())
    }
}

impl Copies for MaintFakes {
    fn t(&self, _: &str, default: &str, _: &Map<String, Value>) -> String {
        default.to_string()
    }
    fn t_unescaped(&self, _: &str, default: &str, _: &Map<String, Value>) -> String {
        default.to_string()
    }
}

impl Clock for MaintFakes {
    fn now_ms(&self) -> u64 {
        0
    }
}

/// The op a maintenance run executes.
#[derive(Clone, Copy)]
enum MaintOp {
    /// An update whose delta changed these files.
    Update(&'static [&'static str]),
    /// A verify whose job ends `done` or `error`.
    Verify(&'static str),
}

/// What the placed title holds as its original before the run.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Held {
    /// The genuine DLL the place golden's placement parked.
    Genuine,
    /// An older build's genuine DLL: only a re-handover can bring the new one in.
    Stale,
}

/// What a maintenance run left behind.
struct MaintRun {
    problems: Vec<String>,
    answer: Result<Value, String>,
    golden: Value,
    before: Value,
    after: Value,
    dll: Vec<u8>,
    original: Vec<u8>,
    genuine: Vec<u8>,
}

/// Lays the place case's tree as an earlier install left it (the shim over the DLL, `held` parked beside it),
/// runs `op` with the real `place_shim` behind the follow-ups over a depot whose job rewrites the DLL with the
/// case's genuine bytes when `rewrite`, and reports what differs from the recording. The caller holds [`TURN`].
fn run_maintenance(op: MaintOp, held: Held, rewrite: bool) -> MaintRun {
    let cases = place_cases();
    let case = cases
        .iter()
        .find(|c| c.id == MAINT_CASE)
        .unwrap_or_else(|| panic!("the maintenance case {MAINT_CASE} is not recorded"));
    assert_eq!(layout_ineligible(case), None, "{MAINT_CASE}");
    let steps = case.steps();
    let step = &steps[0];
    let home = FakeHome::for_case(case);
    write_built_shims(case, &home);
    let seeded = SeededTree::seed(case, &home);
    let app = seeded.app_id.clone();
    let bottle = bridge_bottle_name_for(&app).expect("a numeric app id names a bottle");
    let dll = seeded.game_path(MAINT_DLL);
    let original_path = seeded.game_path(&format!("{MAINT_DLL}.gamelib-orig"));

    // The title as an earlier install left it: the shim over the DLL, the held original beside it.
    let fixture_genuine = std::fs::read(&dll).expect("the seeded genuine DLL");
    // A job's new genuine build is a complete PE: placement keeps an existing backup over a target that is not
    // one (a truncated copy reads as a game original), so a text stand-in could never be handed over.
    let genuine = if rewrite {
        build_import_pe(true, &[], None)
    } else {
        fixture_genuine.clone()
    };
    std::fs::write(&dll, built_shim_bytes("x64")).expect("place the shim");
    let parked = match held {
        Held::Genuine => fixture_genuine,
        Held::Stale => STALE_ORIGINAL.to_vec(),
    };
    std::fs::write(&original_path, parked).expect("park the original");

    let (_, sibling_game) = seed_bridge_bottle(home.path(), SIBLING_APP, "SiblingGame");
    std::fs::write(sibling_game.join("steam_api.dll"), b"MZ sibling original")
        .expect("seed a sibling file");
    let outside_before = outside_snapshot(&home, &bottle);
    let before = tree_manifest(&seeded.game_dir);

    let scripted = Scripted::new(case, &home);
    let scans = LayoutScans::new(step, &home);
    let steps_port = layout_steps(step, &home, &scans, &scripted, &app);
    let fakes = Arc::new(Fakes::default());
    let ictx = layout_install_ctx(&fakes, &steps_port, &home);
    let maint = Arc::new(MaintFakes {
        bottle: bottle.clone(),
        game_dir: seeded.game_dir.clone(),
        rewrite: rewrite.then(|| genuine.clone()),
        changed: match op {
            MaintOp::Update(changed) => changed.iter().map(|c| c.to_string()).collect(),
            MaintOp::Verify(_) => Vec::new(),
        },
        job_status: match op {
            MaintOp::Verify("error") => "error",
            _ => "done",
        },
        jobs: AtomicUsize::new(0),
    });
    let mctx = MaintenanceCtx {
        depot: maint.clone(),
        library: maint.clone(),
        copies: maint.clone(),
        clock: maint.clone(),
        safety: maint.clone(),
    };
    let bridge = place_ctx(scans.clone(), &scripted, &home);
    let owed_before = install::finish::owed_count_for(&app);
    let answer = match op {
        MaintOp::Update(_) => {
            let args: UpdateArgs = serde_json::from_value(json!({
                "appId": app, "running": false,
                "redistSkipped": "the layout run does not reach the redist pass",
            }))
            .expect("update arguments");
            update_op_with(&bridge, &ictx, &mctx, &args)
        }
        MaintOp::Verify(_) => {
            let args: VerifyArgs = serde_json::from_value(json!({
                "appId": app, "running": false, "busy": false,
                "redistSkipped": "the layout run does not reach the redist pass",
            }))
            .expect("verify arguments");
            verify_op_with(&bridge, &ictx, &mctx, &args)
        }
    };
    let owed = install::finish::owed_count_for(&app) > owed_before;
    // An update owes its finish and settles it here; a verify owes none.
    let settled = owed && install::finish::finish(&ictx, &app);

    let mut problems = Vec::new();
    let is_update = matches!(op, MaintOp::Update(_));
    if is_update != owed || owed != settled {
        problems.push(format!(
            "the finish was owed {owed} and settled {settled} for {} run",
            if is_update { "an update" } else { "a verify" }
        ));
    }
    if maint.jobs.load(Ordering::SeqCst) != 1 {
        problems.push("the depot job did not run exactly once".to_string());
    }
    if steps_port.placed.load(Ordering::SeqCst) != 1 {
        problems.push("the follow-ups did not place the shim exactly once".to_string());
    }
    if scans.after_placement.load(Ordering::SeqCst) == 0 {
        problems.push("the follow-ups made no scan after placement".to_string());
    }
    problems.extend(lock(&steps_port.problems).drain(..));
    problems.extend(lock(&fakes.problems).drain(..));
    problems.extend(scans.finish());
    if !lock(&fakes.installed).is_empty() {
        problems.push("the follow-ups wrote the installed record".to_string());
    }
    if outside_snapshot(&home, &bottle) != outside_before {
        problems.push("a file outside the per-game bottle changed".to_string());
    }
    MaintRun {
        problems,
        answer,
        golden: step.tree().cloned().expect("the place case records a tree"),
        before,
        after: tree_manifest(&seeded.game_dir),
        dll: std::fs::read(&dll).expect("the DLL"),
        original: std::fs::read(&original_path).expect("the parked original"),
        genuine,
    }
}

/// A tree manifest without the size and digest of the parked originals: those hold whichever genuine build was
/// placed, so what the layout shares with the place golden is every path and the shim's own entry.
fn without_original_digests(tree: &Value) -> Value {
    Value::Array(
        tree.as_array()
            .expect("a manifest is an array")
            .iter()
            .map(|entry| match entry["path"].as_str() {
                Some(path) if path.ends_with(".gamelib-orig") => json!({ "path": path }),
                _ => entry.clone(),
            })
            .collect(),
    )
}

/// What the layout tests hold a maintenance run to: no stray call, the layout the place golden records (every
/// path, the shim's entry; the parked original's digest is the genuine build placed), the built shim over the
/// DLL and the genuine bytes parked beside it.
fn assert_placed_layout(run: &MaintRun) {
    assert!(run.problems.is_empty(), "{}", run.problems.join("\n"));
    assert_eq!(
        without_original_digests(&run.after),
        without_original_digests(&run.golden),
        "the tree after the run is not the place golden's"
    );
    assert_eq!(run.dll, built_shim_bytes("x64"), "the shim is over the DLL");
    assert_eq!(run.original, run.genuine, "the genuine DLL is parked");
}

#[test]
fn an_update_that_rewrote_the_dll_hands_the_new_genuine_one_over_and_re_places_the_shim() {
    let _turn = turn();
    let run = run_maintenance(MaintOp::Update(&["steam_api64.dll"]), Held::Stale, true);
    // The run starts from a tree that is not the golden's, so the match below is the follow-ups' doing.
    assert_ne!(
        run.before, run.golden,
        "the stale start must differ from the golden"
    );
    assert_eq!(
        run.answer.as_ref().map(|a| a["result"]["status"].clone()),
        Ok(json!("done")),
        "{:?}",
        run.answer
    );
    assert_placed_layout(&run);
}

#[test]
fn an_update_whose_changed_files_skip_the_dll_leaves_the_tree_byte_identical() {
    let _turn = turn();
    let run = run_maintenance(MaintOp::Update(&["Game.exe"]), Held::Genuine, false);
    assert_eq!(
        run.answer.as_ref().map(|a| a["result"]["status"].clone()),
        Ok(json!("done")),
        "{:?}",
        run.answer
    );
    assert_eq!(
        run.before, run.golden,
        "the placed start is the golden's tree"
    );
    assert_eq!(run.after, run.before, "the tree changed");
    assert_placed_layout(&run);
}

#[test]
fn a_verify_leaves_the_same_tree_after_a_failed_job_as_after_a_done_one() {
    let _turn = turn();
    let done = run_maintenance(MaintOp::Verify("done"), Held::Stale, true);
    let failed = run_maintenance(MaintOp::Verify("error"), Held::Stale, true);
    assert_ne!(done.before, done.golden, "the stale start differs");
    assert_eq!(
        done.answer.as_ref().map(|a| a["outcome"].clone()),
        Ok(json!("verified")),
        "{:?}",
        done.answer
    );
    assert_eq!(
        failed.answer.as_ref().map(|a| a["outcome"].clone()),
        Ok(json!("error")),
        "{:?}",
        failed.answer
    );
    assert_placed_layout(&done);
    assert_placed_layout(&failed);
    assert_eq!(done.after, failed.after);
}

/// The guard that proves the maintenance comparison can fail: a recorded tree one size off is not the tree a
/// run leaves.
#[test]
fn a_maintenance_run_is_held_to_the_golden_tree_it_would_miss_by_one_byte() {
    let _turn = turn();
    let run = run_maintenance(MaintOp::Update(&["steam_api64.dll"]), Held::Stale, true);
    let mut skewed = run.golden.clone();
    let size = skewed[1]["size"].as_u64().expect("a recorded size");
    skewed[1]["size"] = json!(size + 1);
    assert_ne!(run.after, skewed);
}
