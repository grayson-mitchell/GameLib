//! The `direct_bridge_verdict` golden family (97-02) replayed through
//! `gamelib_steamlaunch::direct::bridge_direct_launch_verdict` (97-06): the bridge arm of Launch without
//! Steam, its probes and its v4 cache record.
//!
//! The family lives in the steambridge golden root (97-02, `gate_tags.rs` names it there); this file loads it
//! from there. The recording is the TypeScript `getBridgeDirectLaunchVerdict` over the real probe modules,
//! with the scan channels the TypeScript cannot run answered by a shared scan stub and a byte-reading
//! stand-in for the import scan (97-02 D5). Its shape differs from the 90.2 families in two ways the loader
//! below adapts, without touching a recording: a step holds no `kills`, and the cache is seeded under the
//! TypeScript's store name (`steam_direct_launch_verdict`), which is renamed to the replay's.
//!
//! Every case runs in a fresh fake HOME (`tests/common`): the `seed.files` are written there, and so are the
//! recorded PE bytes (`seed.config.binaries`, from their `hex`), so a replay that runs real probes reads real
//! files. The family is replayed on unix only (a recorded path is `/`-separated). The verdict is held to the
//! recording in four ways, per step:
//!
//! - **the answer** (`result.answer`), and **the cache** (`result.cache`, the `steam_direct_launch_verdict`
//!   record after the step, `null` when none is stored);
//! - **the log lines** the verdict itself writes (`direct-launch verdict for appId ... recomputed` and the
//!   PICS read warning), compared by message and level. The probe modules' own lines are not the verdict's
//!   and are not compared;
//! - **the probe calls**, in order. The recording names the TypeScript probe modules the verdict reached
//!   (`detectLaunchDrmWrapper`, `scanSteamApiImports`, `findRuntimeLoadedSteamApiDlls`) and the channels it
//!   called (`steambridge_resolve_launch_exe`, the anonymous PICS read); the calls the Rust [`BridgeProbes`]
//!   port must see are derived from them, never typed per case;
//! - **the answers the probes gave**, which the scripted [`BridgeProbes`] (`RecordedProbes`) replays from the
//!   recording: the PICS entry through the real `direct::read_launch_entry` over a scripted
//!   [`LaunchPics`], the resolved exe, the DRM, the import scan and the runtime-loaded dll count.
//!
//! How the recorded probe answers map onto the port (the TypeScript `buildDirectLaunchBridgeProbes`):
//!
//! - `pe_drm`: `detectLaunchDrmWrapper` answers `drmWrapper` (`undefined` is "cannot tell") and `drmExe`;
//!   `detectExeSteamDrm` then answers `undefined` (cannot tell), `null` (clean) or `{kind: 'ceg'}`. CEG wins,
//!   else a `steamstub` wrapper, else none.
//! - `pe_imports`: `status: 'error'` is an error; an `arch` other than `none` imports the Steam API.
//! - `pe_steam_api_dlls`: the length of what `findRuntimeLoadedSteamApiDlls` answered.
#![cfg(unix)]

mod common;

use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, Once};
use std::time::Duration;

use common::{build_ctx, report, FakeHome, GoldenCase, GoldenStep, Manifest, Scripted, BASE_MS};
use gamelib_core::shutdown::Shutdown;
use gamelib_steambridge::ports::{BridgeCtx, BridgePaths, BridgeStore};
use gamelib_steambridge::prod::InProcessScans;
use gamelib_steaminstall::ports::{Acquired, InstallCm};
use gamelib_steamlaunch::direct::{
    self, BridgeInstall, BridgeProbes, KnownFixDrm, LaunchEntry, LaunchPics, PeDrm, PeImports,
};
use gamelib_steamlaunch::ports::{LaunchStoreName, NetworkState};
use gamelib_steamlaunch::prod::ProdBridgeProbes;
use serde_json::{json, Value};

/// The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded
/// count is the floor.
const DIRECT_BRIDGE_VERDICT_FLOOR: usize = 31;

/// The family this file replays.
const FAMILY: &str = "direct_bridge_verdict";

/// The appId every recorded case is about.
const APP: &str = "206060";

/// The tracer: a clean title applies with no warning, over a real PE, and its record is cached.
const TRACER: &str = "direct_bridge_verdict--clean-applies-with-no-warning";

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

// ---------------------------------------------------------------------------------------------
// The loader
// ---------------------------------------------------------------------------------------------

/// The steambridge crate's golden root, where 97-02 recorded the family.
fn bridge_golden_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("gamelib-steambridge")
        .join("tests")
        .join("fixtures")
        .join("golden")
}

/// The family, strictly: a missing or empty folder, a manifest whose count differs from the case files and a
/// count below the floor each fail (a replay that found nothing would pass vacuously). A case is read as the
/// 90.2-01 shape after the two adaptations in the module doc.
fn load_family() -> (Vec<GoldenCase>, Manifest) {
    let dir = bridge_golden_root().join(FAMILY);
    assert!(
        dir.is_dir(),
        "golden family `{FAMILY}` is not recorded: no directory at {}",
        dir.display()
    );
    let mut names: Vec<String> = fs::read_dir(&dir)
        .expect("list the family")
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| name.ends_with(".json") && name != "MANIFEST.json" && name != "deltas.json")
        .collect();
    assert!(!names.is_empty(), "golden family `{FAMILY}` is empty");
    names.sort();
    let manifest: Manifest = serde_json::from_str(
        &fs::read_to_string(dir.join("MANIFEST.json")).expect("the family's MANIFEST.json"),
    )
    .expect("MANIFEST.json is {count, floor}");
    let cases: Vec<GoldenCase> = names
        .iter()
        .map(|name| {
            let text = fs::read_to_string(dir.join(name)).expect("read a case");
            let mut raw: Value = serde_json::from_str(&text).expect("a case is JSON");
            for step in raw["steps"].as_array_mut().expect("a case holds steps") {
                step.as_object_mut()
                    .expect("a step is an object")
                    .entry("kills")
                    .or_insert_with(|| json!([]));
            }
            if let Some(cached) = raw["seed"]["stores"]
                .as_object_mut()
                .and_then(|stores| stores.remove("steam_direct_launch_verdict"))
            {
                raw["seed"]["stores"]["steamDirectLaunchVerdictStore"] = cached;
            }
            let case: GoldenCase = serde_json::from_value(raw)
                .unwrap_or_else(|e| panic!("`{name}` is not the case shape: {e}"));
            assert_eq!(format!("{}.json", case.case), *name, "{name}: its case id");
            assert_eq!(case.family, FAMILY, "{name}: its family");
            case
        })
        .collect();
    assert_eq!(
        cases.len(),
        manifest.count,
        "MANIFEST.json says {} cases, {} case files on disk",
        manifest.count,
        cases.len()
    );
    assert!(
        manifest.count >= DIRECT_BRIDGE_VERDICT_FLOOR && manifest.floor >= DIRECT_BRIDGE_VERDICT_FLOOR,
        "the family holds {} cases (manifest floor {}), below this test's floor {DIRECT_BRIDGE_VERDICT_FLOOR}",
        manifest.count,
        manifest.floor
    );
    (cases, manifest)
}

// ---------------------------------------------------------------------------------------------
// The log capture
// ---------------------------------------------------------------------------------------------

thread_local! {
    static LINES: RefCell<Vec<(log::Level, String)>> = const { RefCell::new(Vec::new()) };
}

/// A `log` sink that keeps what the calling thread logged, so tests running in parallel never see each
/// other's lines.
struct Capture;

impl log::Log for Capture {
    fn enabled(&self, _: &log::Metadata) -> bool {
        true
    }
    fn log(&self, record: &log::Record) {
        LINES.with(|lines| {
            lines
                .borrow_mut()
                .push((record.level(), record.args().to_string()));
        });
    }
    fn flush(&self) {}
}

static CAPTURE: Capture = Capture;
static INSTALL: Once = Once::new();

fn install_capture() {
    INSTALL.call_once(|| {
        let _ = log::set_logger(&CAPTURE);
        log::set_max_level(log::LevelFilter::Info);
    });
}

/// The `{level, message}` of the verdict's own lines since the last take, in the recording's spelling.
fn take_verdict_lines() -> Vec<Value> {
    LINES
        .with(|lines| std::mem::take(&mut *lines.borrow_mut()))
        .into_iter()
        .filter(|(_, message)| is_verdict_line(message))
        .map(|(level, message)| {
            json!({ "level": if level == log::Level::Warn { "warn" } else { "info" }, "message": message })
        })
        .collect()
}

/// The lines the verdict writes itself: the recompute, and the PICS read warning.
fn is_verdict_line(message: &str) -> bool {
    message.starts_with("direct-launch verdict for appId ")
        || message.starts_with("direct-launch: PICS launch read failed")
}

// ---------------------------------------------------------------------------------------------
// The oracle's world and the scripted probes
// ---------------------------------------------------------------------------------------------

/// Writes the recorded PE bytes (`seed.config.binaries`, each from its `hex`) into the fake HOME.
fn materialise(case: &GoldenCase, home: &FakeHome) {
    let Some(binaries) = case.seed.config.get("binaries").and_then(Value::as_object) else {
        return;
    };
    for (rel, bin) in binaries {
        let hex = bin["hex"].as_str().expect("a binary's hex");
        let bytes: Vec<u8> = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).expect("hex"))
            .collect();
        let path = rel
            .split('/')
            .fold(home.path().to_path_buf(), |path, part| path.join(part));
        fs::create_dir_all(path.parent().expect("a parent")).expect("binary folder");
        fs::write(&path, bytes).expect("write a binary");
    }
}

/// The recorded call of `channel` in `step`, if the TypeScript made one.
fn recorded_call<'a>(step: &'a GoldenStep, channel: &str) -> Option<&'a common::RustCall> {
    step.rust.iter().find(|call| call.channel == channel)
}

/// The anonymous PICS read, answered as the recording did (`{ok: true, result}`, or `{ok: false, kind}`).
struct RecordedPics {
    /// `None`: the recording holds no read, so the Rust must not make one.
    reply: Option<Result<Value, String>>,
    asked: Mutex<Vec<u32>>,
}

impl LaunchPics for RecordedPics {
    fn launch_product_info(&self, app_id: u32) -> Result<Option<Value>, String> {
        locked(&self.asked).push(app_id);
        match &self.reply {
            Some(Ok(reply)) => Ok(Some(reply.clone())),
            Some(Err(e)) => Err(e.clone()),
            None => Err("scripted:pics:unrecorded".to_string()),
        }
    }
}

/// The scripted [`BridgeProbes`] of one step: every answer is the recording's, every call is noted.
struct RecordedProbes {
    known_fix: bool,
    pics: RecordedPics,
    offline: bool,
    exe: Option<PathBuf>,
    drm: Option<PeDrm>,
    imports: PeImports,
    dlls: usize,
    calls: Mutex<Vec<&'static str>>,
}

impl RecordedProbes {
    fn note(&self, call: &'static str) {
        locked(&self.calls).push(call);
    }
}

impl BridgeProbes for RecordedProbes {
    fn known_fix_ceg(&self) -> bool {
        self.note("known_fix_ceg");
        self.known_fix
    }

    fn read_launch_entry(&self, os: &str) -> Option<LaunchEntry> {
        self.note("read_launch_entry");
        direct::read_launch_entry(&self.pics, self.offline, APP, os)
    }

    fn resolve_bridge_exe(&self) -> Option<PathBuf> {
        self.note("resolve_bridge_exe");
        self.exe.clone()
    }

    fn pe_drm(&self, _exe: &Path) -> Option<PeDrm> {
        self.note("pe_drm");
        self.drm
    }

    fn pe_imports(&self, _exe: &Path) -> PeImports {
        self.note("pe_imports");
        self.imports
    }

    fn pe_steam_api_dlls(&self, _exe: &Path) -> usize {
        self.note("pe_steam_api_dlls");
        self.dlls
    }
}

/// What a recorded probe module answered, by name.
fn recorded_probe<'a>(step: &'a GoldenStep, name: &str) -> Option<&'a Value> {
    step.result["probes"]
        .as_array()?
        .iter()
        .find(|p| p["probe"] == json!(name))
        .map(|p| &p["answer"])
}

/// The TypeScript `peDrm` over the two recorded answers: `None` is "cannot tell".
fn recorded_pe_drm(step: &GoldenStep) -> Option<PeDrm> {
    let wrapper = recorded_probe(step, "detectLaunchDrmWrapper")?;
    let wrapper = wrapper["drmWrapper"].as_str()?;
    if wrapper == "<undefined>" {
        return None;
    }
    let markers = recorded_probe(step, "detectExeSteamDrm")?;
    if markers == &json!("<undefined>") {
        return None;
    }
    if markers["kind"] == json!("ceg") {
        return Some(PeDrm::Ceg);
    }
    Some(if wrapper == "steamstub" {
        PeDrm::Steamstub
    } else {
        PeDrm::None
    })
}

/// The TypeScript `peImports` over the recorded import scan.
fn recorded_pe_imports(step: &GoldenStep) -> PeImports {
    match recorded_probe(step, "scanSteamApiImports") {
        Some(scan) if scan["status"] == json!("error") => PeImports::Error,
        Some(scan) if scan["arch"].as_str().is_some_and(|arch| arch != "none") => {
            PeImports::SteamApi
        }
        _ => PeImports::None,
    }
}

/// The local known fix the case seeded (`<appId>-steam.json`) says `drm: "ceg"`.
fn seeded_known_fix_says_ceg(case: &GoldenCase) -> bool {
    case.seed
        .files
        .iter()
        .filter(|(path, _)| path.ends_with(&format!("/{APP}-steam.json")))
        .any(|(_, text)| {
            serde_json::from_str::<Value>(text)
                .map(|fix| fix["drm"] == json!("ceg"))
                .unwrap_or(false)
        })
}

/// The probes `step` has the Rust make, in order, derived from what the recording reached. A step that
/// answers from the cache or at a gate made none; the known-fix flag is the first probe of a recompute, and
/// the rest follow from the probe modules and channels the TypeScript called.
fn expected_calls(step: &GoldenStep) -> Vec<&'static str> {
    let recomputed = step.result["logs"].as_array().is_some_and(|logs| {
        logs.iter().any(|l| {
            l["message"]
                .as_str()
                .is_some_and(|m| m.contains("recomputed"))
        })
    });
    if !recomputed {
        return Vec::new();
    }
    let mut calls = vec!["known_fix_ceg"];
    if step.rust.is_empty() {
        return calls;
    }
    calls.push("read_launch_entry");
    if recorded_call(step, "steambridge_resolve_launch_exe").is_some() {
        calls.push("resolve_bridge_exe");
    }
    if recorded_probe(step, "detectLaunchDrmWrapper").is_some() {
        calls.push("pe_drm");
    }
    if recorded_probe(step, "scanSteamApiImports").is_some() {
        calls.push("pe_imports");
    }
    if recorded_probe(step, "findRuntimeLoadedSteamApiDlls").is_some() {
        calls.push("pe_steam_api_dlls");
    }
    calls
}

/// The scripted probes of `step`, every answer the recording's.
fn recorded_probes(case: &GoldenCase, step: &GoldenStep, home: &FakeHome) -> RecordedProbes {
    let pics = recorded_call(step, "steamcm_anon_product_info").map(|call| {
        let reply = home.expand(&call.reply);
        if reply["ok"] == json!(true) {
            Ok(reply["result"].clone())
        } else {
            // The recorded read warning names what the TypeScript's reject said.
            Err(format!(
                "Error: steamcm steamcm_anon_product_info failed: {}",
                reply["kind"].as_str().unwrap_or("unknown")
            ))
        }
    });
    let resolve = recorded_call(step, "steambridge_resolve_launch_exe");
    let exe = resolve
        .and_then(|call| call.answer().ok())
        .and_then(|reply| home.expand(&reply)["exe"].as_str().map(PathBuf::from));
    RecordedProbes {
        known_fix: seeded_known_fix_says_ceg(case),
        pics: RecordedPics {
            reply: pics,
            asked: Mutex::new(Vec::new()),
        },
        offline: resolve.is_some_and(|call| call.args[0]["offline"] == json!(true)),
        exe,
        drm: recorded_pe_drm(step),
        imports: recorded_pe_imports(step),
        dlls: recorded_probe(step, "findRuntimeLoadedSteamApiDlls")
            .and_then(Value::as_array)
            .map_or(0, Vec::len),
        calls: Mutex::new(Vec::new()),
    }
}

/// The hand-off the recording's step input is (`BridgeInstall::to_json`; an absent `installPath` is `""`).
fn handoff_of(step: &GoldenStep, home: &FakeHome) -> BridgeInstall {
    let input = home.expand(&step.input);
    let text = |key: &str| input[key].as_str().unwrap_or_default().to_string();
    BridgeInstall {
        app_id: text("appId"),
        host: text("host"),
        install_path: text("installPath"),
        buildid: text("buildid"),
    }
}

// ---------------------------------------------------------------------------------------------
// The replay
// ---------------------------------------------------------------------------------------------

/// What the recording and the Rust disagree about, one line each; empty when they agree.
fn replay(case: &GoldenCase) -> Vec<String> {
    install_capture();
    let home = FakeHome::for_case(case);
    materialise(case, &home);
    let scripted = Scripted::new(case, &home);
    let ctx = build_ctx(case, &scripted, &home);
    let mut problems = Vec::new();
    for (i, step) in case.steps.iter().enumerate() {
        let at = format!("{} step {i} ({})", case.case, step.op);
        if step.op != "verdict" {
            problems.push(format!("{at}: unknown op"));
            continue;
        }
        let handoff = handoff_of(step, &home);
        let probes = recorded_probes(case, step, &home);
        take_verdict_lines();
        let now = i64::try_from(BASE_MS + step.at_ms).expect("a clock reading");
        let verdict = direct::bridge_direct_launch_verdict(&ctx, &probes, &handoff, now);

        let answer = verdict.to_json();
        if answer != step.result["answer"] {
            problems.push(format!(
                "{at}: answer recorded {}, the Rust answered {answer}",
                step.result["answer"]
            ));
        }
        let cached = scripted
            .store(LaunchStoreName::DirectLaunchVerdict)
            .get(APP)
            .cloned()
            .unwrap_or(Value::Null);
        let cached = home.normalise(&cached);
        if cached != step.result["cache"] {
            problems.push(format!(
                "{at}: cache recorded {}, the Rust holds {cached}",
                step.result["cache"]
            ));
        }
        let logs = Value::Array(take_verdict_lines());
        let want_logs = Value::Array(
            step.result["logs"]
                .as_array()
                .map(|logs| {
                    logs.iter()
                        .filter(|l| l["message"].as_str().is_some_and(is_verdict_line))
                        .cloned()
                        .collect()
                })
                .unwrap_or_default(),
        );
        if home.normalise(&logs) != want_logs {
            problems.push(format!(
                "{at}: log lines recorded {want_logs}, the Rust wrote {logs}"
            ));
        }
        let calls = locked(&probes.calls).clone();
        let want_calls = expected_calls(step);
        if calls != want_calls {
            problems.push(format!(
                "{at}: probe calls expected {want_calls:?}, the Rust made {calls:?}"
            ));
        }
        let asked = locked(&probes.pics.asked).clone();
        let wants_pics = recorded_call(step, "steamcm_anon_product_info").is_some();
        if asked
            != if wants_pics {
                vec![APP.parse::<u32>().unwrap_or(0)]
            } else {
                Vec::new()
            }
        {
            problems.push(format!(
                "{at}: PICS reads recorded {wants_pics}, the Rust asked for {asked:?}"
            ));
        }
    }
    problems
}

fn one(case_id: &str) {
    let (cases, _) = load_family();
    let case = cases
        .iter()
        .find(|c| c.case == case_id)
        .unwrap_or_else(|| panic!("no {FAMILY} case {case_id}"));
    let problems = replay(case);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// The tracer: a clean bridge title applies with no warning over its recorded PE, its v4 record is written
/// as the recording shows, and the same hand-off asked again is answered from that record.
#[test]
fn a_clean_bridge_install_applies_is_cached_and_is_answered_from_the_cache() {
    one(TRACER);
    one("direct_bridge_verdict--cache-write-then-hit");
}

/// A probe set whose PE probes fail (panic) after a clean known fix and entry.
struct FailingProbes;

impl BridgeProbes for FailingProbes {
    fn known_fix_ceg(&self) -> bool {
        false
    }
    fn read_launch_entry(&self, _: &str) -> Option<LaunchEntry> {
        Some(LaunchEntry {
            executable: "Game.exe".into(),
            arguments: "-ignored".into(),
            workingdir: None,
        })
    }
    fn resolve_bridge_exe(&self) -> Option<PathBuf> {
        Some(PathBuf::from("/never/read.exe"))
    }
    fn pe_drm(&self, _: &Path) -> Option<PeDrm> {
        panic!("scripted: the PE probe failed")
    }
    fn pe_imports(&self, _: &Path) -> PeImports {
        PeImports::None
    }
    fn pe_steam_api_dlls(&self, _: &Path) -> usize {
        0
    }
}

/// The TypeScript caught a probe that threw: the verdict applies with the `unknown` warning and no
/// arguments, is never stored, and the caller gets an answer instead of a panic.
#[test]
fn a_probe_that_fails_applies_with_the_unknown_warning_and_is_not_cached() {
    install_capture();
    let (cases, _) = load_family();
    let case = cases.iter().find(|c| c.case == TRACER).expect("the tracer");
    let home = FakeHome::for_case(case);
    let scripted = Scripted::new(case, &home);
    let ctx = build_ctx(case, &scripted, &home);
    let handoff = handoff_of(&case.steps[0], &home);
    take_verdict_lines();
    let verdict = direct::bridge_direct_launch_verdict(&ctx, &FailingProbes, &handoff, 1);
    assert_eq!(
        verdict.to_json(),
        json!({ "applies": true, "kind": "bridge", "warning": "unknown", "launch": { "args": [] } })
    );
    assert!(
        scripted
            .store(LaunchStoreName::DirectLaunchVerdict)
            .is_empty(),
        "an unknown verdict is never stored"
    );
    // 97 WR-05: the warning names the probe and what it said.
    let lines = take_verdict_lines();
    assert!(
        lines.iter().any(|l| l["level"] == "warn"
            && l["message"].as_str().is_some_and(
                |m| m.ends_with("the probe pe_drm panicked: \"scripted: the PE probe failed\"")
            )),
        "{lines:?}"
    );
}

/// The scripted probes replay every recorded case: the gates, every reason, the PICS entry and each cache
/// rule.
#[test]
fn every_direct_bridge_verdict_case_does_what_the_typescript_did() {
    let (cases, manifest) = load_family();
    let only = std::env::var("GOLDEN_CASE").ok();
    let mut problems = Vec::new();
    let mut compared = 0;
    for case in &cases {
        if only.as_deref().is_some_and(|c| c != case.case) {
            continue;
        }
        problems.extend(replay(case));
        compared += 1;
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    if only.is_none() {
        assert_eq!(compared, manifest.count, "every manifest case ran");
    }
    report(FAMILY, compared, manifest.floor);
}

// ---------------------------------------------------------------------------------------------
// The production probes over the recorded bytes (97-02 D5)
// ---------------------------------------------------------------------------------------------
//
// The scan replies the recording holds came from the shared scan stub and a byte-reading stand-in, not from
// the Rust PE scanner. So besides replaying the recorded answers through the port (above), the production
// probes (`ProdBridgeProbes`) run their real scans over the PE bytes the recording carries
// (`seed.config.binaries`, written into the fake HOME) and each answer is held to the one the recording's
// probe modules gave. A disagreement is a finding, reported by name; the replay never patches a recorded
// answer to hide one.

/// A bridge context over the fake HOME: the real in-process PE scans, a store and a CM that hold nothing.
fn prod_bridge_ctx(home: &FakeHome) -> Arc<BridgeCtx> {
    Arc::new(BridgeCtx {
        store: Arc::new(NoBridgeStore),
        paths: BridgePaths {
            user_home: home.path().to_path_buf(),
            built_shim86: home.path().join("steam_api.dll"),
            built_shim64: home.path().join("steam_api64.dll"),
        },
        scans: Arc::new(InProcessScans),
        cm: Arc::new(DownCm),
        shutdown: Shutdown::new(),
    })
}

struct NoBridgeStore;

impl BridgeStore for NoBridgeStore {
    fn bridge_record(&self, _: &str) -> Option<Value> {
        None
    }
    fn replace_bridge_record(&self, _: &str, _: Option<Value>) -> Result<bool, String> {
        Ok(false)
    }
}

/// A CM that answers every read as down and holds no session (the exe resolve is not under test here).
struct DownCm;

impl InstallCm for DownCm {
    fn acquire(&self, _: &str, _: Option<&str>) -> Acquired {
        Acquired::Refused {
            refusal: "not-signed-in".to_string(),
        }
    }
    fn acquire_open(&self, _: &str) -> Option<u32> {
        None
    }
    fn release(&self, _: u32) {}
    fn licenses(&self, _: u32) -> Result<Value, String> {
        Err("down".to_string())
    }
    fn product_info(
        &self,
        _: u32,
        _: Vec<u32>,
        _: Vec<u32>,
        _: bool,
        _: Option<Duration>,
    ) -> Result<Value, String> {
        Err("down".to_string())
    }
    fn depot_key(&self, _: u32, _: u32, _: u32) -> Result<Value, String> {
        Err("down".to_string())
    }
    fn manifest_request_code(
        &self,
        _: u32,
        _: u32,
        _: u32,
        _: String,
        _: String,
    ) -> Result<Value, String> {
        Err("down".to_string())
    }
    fn content_servers(&self, _: u32, _: Option<u32>) -> Result<Value, String> {
        Err("down".to_string())
    }
    fn anon_product_info(
        &self,
        _: Vec<u32>,
        _: Vec<u32>,
        _: bool,
        _: Option<Duration>,
    ) -> Result<Value, String> {
        Err("down".to_string())
    }
    fn ensure_client_ready(&self, _: &str) -> Value {
        json!({ "status": "needs-install", "ready": false })
    }
    fn persisted_steam_id64(&self) -> Option<String> {
        None
    }
}

/// The seeded known fix's `drm`, as the production read would answer it.
struct SeededKnownFix(bool);

impl KnownFixDrm for SeededKnownFix {
    fn drm(&self, _: &str) -> Result<Option<Value>, String> {
        Ok(self.0.then(|| json!("ceg")))
    }
}

struct Network(bool);

impl NetworkState for Network {
    fn offline(&self) -> bool {
        self.0
    }
}

/// The production probes over `step`'s recorded world. The exe resolve is the one probe the recording
/// scripts as an opaque channel (`steambridge_resolve_launch_exe`, answering the exe the recorder chose), so
/// it answers that exe here; its own Rust port is held to its own recording in `gamelib-steambridge`'s
/// `golden_launch_exe`. Every PE and walk probe is the real one.
struct ProdOverRecordedExe {
    prod: ProdBridgeProbes,
    exe: Option<PathBuf>,
}

impl BridgeProbes for ProdOverRecordedExe {
    fn known_fix_ceg(&self) -> bool {
        self.prod.known_fix_ceg()
    }
    fn read_launch_entry(&self, os: &str) -> Option<LaunchEntry> {
        self.prod.read_launch_entry(os)
    }
    fn resolve_bridge_exe(&self) -> Option<PathBuf> {
        self.exe.clone()
    }
    fn pe_drm(&self, exe: &Path) -> Option<PeDrm> {
        self.prod.pe_drm(exe)
    }
    fn pe_imports(&self, exe: &Path) -> PeImports {
        self.prod.pe_imports(exe)
    }
    fn pe_steam_api_dlls(&self, exe: &Path) -> usize {
        self.prod.pe_steam_api_dlls(exe)
    }
}

/// The exe the recording's resolver answered, `<HOME>` expanded; `None` when it answered none or rejected.
fn recorded_exe(step: &GoldenStep, home: &FakeHome) -> Option<PathBuf> {
    recorded_call(step, "steambridge_resolve_launch_exe")
        .and_then(|call| call.answer().ok())
        .and_then(|reply| home.expand(&reply)["exe"].as_str().map(PathBuf::from))
}

/// The production probes of `step`, the PICS read answered as recorded.
fn prod_probes(
    case: &GoldenCase,
    step: &GoldenStep,
    home: &FakeHome,
    bridge: &Arc<BridgeCtx>,
) -> ProdOverRecordedExe {
    let scripted = recorded_probes(case, step, home);
    let offline = scripted.offline;
    ProdOverRecordedExe {
        prod: ProdBridgeProbes::new(
            APP,
            Arc::new(SeededKnownFix(scripted.known_fix)),
            Arc::new(scripted.pics),
            Arc::new(Network(offline)),
            bridge.clone(),
        ),
        exe: recorded_exe(step, home),
    }
}

/// 97-02 D5, finding 1. The recorded `ceg` PE is the import PE with `STEAM_SPLIT_GUID` appended after its
/// content as plain ASCII, and the shared scan stub answered "CEG markers" by finding those bytes. Real CEG
/// is a resource: an `RT_RCDATA` entry whose NAME is the marker, which `gamelib-scan`'s `scan_steam_drm`
/// reads (it ports `peSteamDrm.ts`), and appended text is no resource, so the Rust scan answers a clean PE.
/// The Rust scanner is right and the recorded fixture is not a CEG PE; the recording is not re-recorded here
/// (97-02's recorder is the TypeScript's, and its answer is what the TypeScript gave). The scanner is held to
/// a real CEG resource in `the_real_pe_drm_probe_reads_a_real_ceg_resource`.
const CEG_FIXTURE: &str = "direct_bridge_verdict--ceg-markers-steam-drm";

/// One probe kind's `(real, recorded)` answers for a step, `None` for a step the recording did not reach it in.
type Probe = dyn Fn(&ProdOverRecordedExe, &GoldenStep, &Path) -> Option<(String, String)>;

/// Every step of every case with a PE the recording read: the production probe's answer against the
/// recording's, one `(case, line)` per disagreement. `probe` names the kind and answers `(real, recorded)` for a
/// step whose recording reached it, `None` for one that did not.
fn disagreements(
    cases: &[GoldenCase],
    kind: &str,
    probe: &Probe,
) -> (Vec<(String, String)>, usize) {
    let mut found = Vec::new();
    let mut checked = 0;
    for case in cases {
        let home = FakeHome::for_case(case);
        materialise(case, &home);
        let bridge = prod_bridge_ctx(&home);
        for (i, step) in case.steps.iter().enumerate() {
            let Some(exe) = recorded_exe(step, &home) else {
                continue;
            };
            let probes = prod_probes(case, step, &home, &bridge);
            let Some((real, recorded)) = probe(&probes, step, &exe) else {
                continue;
            };
            checked += 1;
            if real != recorded {
                found.push((
                    case.case.clone(),
                    format!(
                        "{} step {i}: the recording's {kind} is {recorded}, the Rust scan says {real}",
                        case.case
                    ),
                ));
            }
        }
    }
    (found, checked)
}

/// The disagreements are exactly `known` (each a named finding above): one nobody has named fails, and so
/// does a named one that no longer disagrees, so a finding cannot go stale in silence.
fn assert_findings(found: &[(String, String)], known: &[&str]) {
    let unnamed: Vec<&str> = found
        .iter()
        .filter(|(case, _)| !known.contains(&case.as_str()))
        .map(|(_, line)| line.as_str())
        .collect();
    assert!(unnamed.is_empty(), "{}", unnamed.join("\n"));
    for case in known {
        assert!(
            found.iter().any(|(found, _)| found == case),
            "{case} is a named finding, but the recording and the Rust scan now agree: drop the finding"
        );
    }
}

/// `pe_drm` over the recorded bytes: SteamStub (`.bind`) and CEG markers by the real section and resource
/// scans, an exe that cannot be read or parsed as "cannot tell", and the Unreal Shipping exe's `.bind`.
#[test]
fn the_real_pe_drm_probe_agrees_with_the_recorded_answers() {
    let (cases, _) = load_family();
    let (found, checked) = disagreements(&cases, "pe_drm", &|probes, step, exe| {
        recorded_probe(step, "detectLaunchDrmWrapper")?;
        Some((
            format!("{:?}", probes.pe_drm(exe)),
            format!("{:?}", recorded_pe_drm(step)),
        ))
    });
    assert!(checked >= 10, "only {checked} steps reached the DRM probe");
    assert_findings(&found, &[CEG_FIXTURE]);
}

/// The counterpart of finding 1: a PE that does carry a CEG resource. The recorded clean PE gets a resource
/// directory (an `RT_RCDATA` entry named `STEAM_SPLIT_GUID`, UTF-16 as the PE format stores it) written into
/// its one section, and the real probe reads it as CEG, so the verdict does not apply. Nothing in the
/// recording is edited: the bytes are patched in a fresh fake HOME.
#[test]
fn the_real_pe_drm_probe_reads_a_real_ceg_resource() {
    let (cases, _) = load_family();
    let case = cases.iter().find(|c| c.case == TRACER).expect("the tracer");
    let home = FakeHome::for_case(case);
    let (rel, bin) = case.seed.config["binaries"]
        .as_object()
        .and_then(|bins| bins.iter().next())
        .expect("the tracer's exe");
    let mut bytes = hex_bytes(bin["hex"].as_str().expect("hex"));
    // The import PE: 32-bit, PE header at 0x80, 16 data directories from 0xF8, one section at VA 0x1000
    // holding raw bytes from 0x400. The resource tree sits 0x4000 into it (RVA 0x5000, file 0x4400).
    let dirs = 0x80 + 24 + 96;
    let (rva, root) = (0x5000_u32, 0x4400_usize);
    bytes[dirs + 16..dirs + 20].copy_from_slice(&rva.to_le_bytes());
    bytes[dirs + 20..dirs + 24].copy_from_slice(&0x800_u32.to_le_bytes());
    let put32 = |bytes: &mut Vec<u8>, at: usize, v: u32| {
        bytes[at..at + 4].copy_from_slice(&v.to_le_bytes())
    };
    let put16 = |bytes: &mut Vec<u8>, at: usize, v: u16| {
        bytes[at..at + 2].copy_from_slice(&v.to_le_bytes())
    };
    put16(&mut bytes, root + 14, 1); // one id entry: RT_RCDATA (10) -> the subdirectory at +0x20
    put32(&mut bytes, root + 16, 10);
    put32(&mut bytes, root + 20, 0x8000_0000 | 0x20);
    put16(&mut bytes, root + 0x20 + 12, 1); // one named entry: its name at +0x100
    put32(&mut bytes, root + 0x20 + 16, 0x8000_0000 | 0x100);
    let name: Vec<u16> = "STEAM_SPLIT_GUID".encode_utf16().collect();
    put16(
        &mut bytes,
        root + 0x100,
        u16::try_from(name.len()).expect("a short name"),
    );
    for (i, unit) in name.iter().enumerate() {
        put16(&mut bytes, root + 0x102 + i * 2, *unit);
    }
    let path = rel
        .split('/')
        .fold(home.path().to_path_buf(), |path, part| path.join(part));
    fs::create_dir_all(path.parent().expect("a parent")).expect("exe folder");
    fs::write(&path, bytes).expect("write the exe");

    let bridge = prod_bridge_ctx(&home);
    let step = &case.steps[0];
    let probes = prod_probes(case, step, &home, &bridge);
    assert_eq!(probes.pe_drm(&path), Some(PeDrm::Ceg));
}

/// The bytes of a hex string.
fn hex_bytes(hex: &str) -> Vec<u8> {
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).expect("hex"))
        .collect()
}

/// `pe_imports` over the recorded bytes: `steam_api.dll` and `steam_api64.dll` imports by the real import
/// scan, and a clean PE as none.
#[test]
fn the_real_import_probe_agrees_with_the_recorded_answers() {
    let (cases, _) = load_family();
    let (found, checked) = disagreements(&cases, "pe_imports", &|probes, step, exe| {
        recorded_probe(step, "scanSteamApiImports")?;
        // A recorded scan the recorder scripted to fail is the scan channel failing, which the real one
        // cannot be made to do over real bytes: it is held in the scripted replay above.
        if recorded_call(step, "scan_steam_api_imports").is_some_and(|c| c.reject.is_some()) {
            return None;
        }
        Some((
            format!("{:?}", probes.pe_imports(exe)),
            format!("{:?}", recorded_pe_imports(step)),
        ))
    });
    assert!(
        checked >= 8,
        "only {checked} steps reached the import probe"
    );
    assert_findings(&found, &[]);
}

/// `pe_steam_api_dlls` over the recorded folder: a dll beside the exe, and the Unreal layout's dll past the
/// walk's depth, by the real walks over real files.
#[test]
fn the_real_runtime_dll_probe_agrees_with_the_recorded_answers() {
    let (cases, _) = load_family();
    let (found, checked) = disagreements(&cases, "pe_steam_api_dlls", &|probes, step, exe| {
        let recorded = recorded_probe(step, "findRuntimeLoadedSteamApiDlls")?;
        Some((
            probes.pe_steam_api_dlls(exe).to_string(),
            recorded.as_array().map_or(0, Vec::len).to_string(),
        ))
    });
    assert!(checked >= 8, "only {checked} steps reached the dll probe");
    assert_findings(&found, &[]);
}

/// A recorded case that scripts a scan channel to fail (`scan_*` rejecting) holds the verdict's answer to a
/// failing scan, which no real scan over real bytes can be made to give: only the scripted replay holds it.
fn scripts_a_failing_scan(case: &GoldenCase) -> bool {
    case.steps.iter().any(|step| {
        step.rust
            .iter()
            .any(|call| call.channel.starts_with("scan_") && call.reject.is_some())
    })
}

/// The whole verdict over the production PE probes and the recorded bytes: each case's answer and stored
/// record are the recording's, with the real scans in place of the stand-ins, save the named finding.
#[test]
fn the_whole_verdict_over_the_real_probes_is_the_recorded_verdict() {
    install_capture();
    let (cases, _) = load_family();
    let mut problems = Vec::new();
    let mut compared = 0;
    for case in cases.iter().filter(|case| !scripts_a_failing_scan(case)) {
        compared += 1;
        let home = FakeHome::for_case(case);
        materialise(case, &home);
        let scripted = Scripted::new(case, &home);
        let ctx = build_ctx(case, &scripted, &home);
        let bridge = prod_bridge_ctx(&home);
        for (i, step) in case.steps.iter().enumerate() {
            let at = format!("{} step {i}", case.case);
            let handoff = handoff_of(step, &home);
            let probes = prod_probes(case, step, &home, &bridge);
            let now = i64::try_from(BASE_MS + step.at_ms).expect("a clock reading");
            let verdict = direct::bridge_direct_launch_verdict(&ctx, &probes, &handoff, now);
            if verdict.to_json() != step.result["answer"] {
                problems.push((
                    case.case.clone(),
                    format!(
                        "{at}: answer recorded {}, the real probes answered {}",
                        step.result["answer"],
                        verdict.to_json()
                    ),
                ));
            }
            let cached = scripted
                .store(LaunchStoreName::DirectLaunchVerdict)
                .get(APP)
                .cloned()
                .unwrap_or(Value::Null);
            if home.normalise(&cached) != step.result["cache"] {
                problems.push((
                    case.case.clone(),
                    format!(
                        "{at}: cache recorded {}, the real probes left {cached}",
                        step.result["cache"]
                    ),
                ));
            }
        }
    }
    assert!(
        compared >= 30,
        "only {compared} cases ran over the real probes"
    );
    assert_findings(&problems, &[CEG_FIXTURE]);
}

/// Every file under `dir` and its bytes, by path (a snapshot of what a verdict may or may not touch).
fn snapshot(dir: &Path, out: &mut std::collections::BTreeMap<PathBuf, Vec<u8>>) {
    for entry in fs::read_dir(dir).expect("list a folder") {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            snapshot(&path, out);
        } else {
            let bytes = fs::read(&path).expect("read a file");
            out.insert(path, bytes);
        }
    }
}

/// T-97-13, the DRM boundary: the production probes only read. Over every recorded world that holds a PE,
/// the whole fake HOME (the exe, the Steam API files, the manifest) is the same bytes in the same places
/// after the verdict as before it, so nothing was written, patched, copied or removed.
#[test]
fn the_real_probes_only_read_the_game_folder() {
    let (cases, _) = load_family();
    let mut checked = 0;
    for case in cases
        .iter()
        .filter(|case| case.seed.config.get("binaries").is_some())
    {
        let home = FakeHome::for_case(case);
        materialise(case, &home);
        let scripted = Scripted::new(case, &home);
        let ctx = build_ctx(case, &scripted, &home);
        let bridge = prod_bridge_ctx(&home);
        let step = &case.steps[0];
        let handoff = handoff_of(step, &home);
        let probes = prod_probes(case, step, &home, &bridge);
        let mut before = std::collections::BTreeMap::new();
        snapshot(home.path(), &mut before);
        let _ = direct::bridge_direct_launch_verdict(&ctx, &probes, &handoff, 1);
        let mut after = std::collections::BTreeMap::new();
        snapshot(home.path(), &mut after);
        assert!(
            before == after,
            "{}: the verdict changed the profile",
            case.case
        );
        checked += 1;
    }
    assert!(
        checked >= 20,
        "only {checked} worlds were held to reads only"
    );
}
