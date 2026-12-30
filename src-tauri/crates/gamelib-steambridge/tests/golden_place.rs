//! The place family (95-06) replayed through `gamelib_steambridge::place::place_shim` (95-10): every status
//! shim placement can answer (`placed`, `already-placed`, `placed-miss`, `no-steam-api`, `withheld`,
//! `shim-not-built`, `error`), the exe-imports branch and the runtime-loaded one (a plain x86 or x64 dll, both,
//! a Unity Mono or IL2CPP title, an AnyCPU launch exe, an Unreal stub plus Shipping layout, the x86 runner-gap
//! withhold), the withhold rules and their refresh fallbacks, the persisted interface versions and original
//! fingerprints, the identity guard, and the DRM stamp (SteamStub `.bind` on the launch exe or an Unreal
//! Shipping exe, CEG markers, scans that fail closed, a launch exe the containment check refuses).
//!
//! Each case seeds its tree into a fresh fake profile (`common::tree`) with the two fake built shims
//! (`built-shims/`, the bytes `writeBuiltShims` writes), runs every recorded step through the Rust, and holds
//! four things to the recording: the step's answer (`scannedAt` masked, the oracle's `shimPaths` and
//! `restored` sorted), the tree manifest of the game folder after it (a size, and a sha1 for every
//! `steam_api*.dll` and `*.gamelib-orig`, so a copy of the wrong bytes or to the wrong file fails), the files
//! created and removed under the profile, and the scan calls the placement made.
//!
//! The scan calls are held to the recording as a multiset in the oracle's order: the oracle sorts a run of
//! consecutive same-channel calls by their arguments (a walk's order is the filesystem's, `canonRust`), and
//! the Rust, which scans the launch exe before the importer PEs, is sorted the same way before the compare.
//! A call the TypeScript did not make, one the Rust did not make and one that differs each fail the step.
//!
//! **Named deltas** (`place/deltas.json`, [`DELTAS`]; 95 IN-03, quick 261223-ib9): the TypeScript's refusals quoted
//! what they were given (a raw appId, a bottle name, an exe path), and the Rust answers the fixed text alone. For the
//! named cases the recorded `error` is cut at its colon and quoted tail before the compare.
//!
//! Every step of every case must be an op this file knows: an unknown op fails the replay, so a recorded
//! step can never be skipped. Unix only: a case seeds symlinks, and a recorded path is `/`-separated.
#![cfg(unix)]

mod common;

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::{Arc, Mutex};

use common::tree::SeededTree;
use common::{
    load_family, place_args_of, place_ctx, report, write_built_shims, Case, FakeHome, Scripted,
    Step,
};
use gamelib_steambridge::place::{place_shim, PlaceArgs};
use gamelib_steambridge::ports::PeScans;
use serde_json::{json, Value};

/// The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it.
const PLACE_FLOOR: usize = 83;

/// The cases that carry the guard edges the plan names: the three error statuses before any read, and the
/// backup that carries shim bytes. The STM-03 edge-coverage row is unclassified, so these are this plan's own
/// edges, not a claimed one.
const EDGE_CASES: [&str; 6] = [
    "place--error-non-numeric-app-id",
    "place--error-unsafe-bottle-name",
    "place--error-exe-outside-the-bottle",
    "place--error-exe-dot-dot-escape-lexically-outside-the-bottle",
    "place--error-backup-path-is-a-symlink",
    "place--backup-carrying-shim-bytes-overwritten-by-a-fresh-original",
];

/// The DRM-stamp cases: every one is replayed, and the family must hold at least this many.
const DRM_CASE_PREFIX: &str = "place--drm-";
const DRM_FLOOR: usize = 11;

/// The cases whose DRM scan could not read or parse the exe: the answer carries no `drm` key by design.
const FAIL_CLOSED_DRM_CASES: [&str; 3] = [
    "place--drm-non-pe-exe-carries-no-drm-key",
    "place--drm-unreadable-exe-carries-no-drm-key",
    "place--drm-every-scan-rejects-fails-closed-no-stamp",
];

/// The scan port of one step: it answers each call from the recorded entry with the same channel and
/// arguments, wherever that entry sits in the recording, and keeps the order the Rust made them in.
struct Recorded {
    /// The step's recorded `rust` entries, `<HOME>` expanded, with whether each was used.
    entries: Mutex<Vec<(Value, bool)>>,
    made: Mutex<Vec<Value>>,
    problems: Mutex<Vec<String>>,
    home_text: String,
}

impl Recorded {
    fn new(step: &Step, home: &FakeHome) -> Arc<Recorded> {
        Arc::new(Recorded {
            entries: Mutex::new(
                step.rust()
                    .iter()
                    .map(|e| (home.expand(e), false))
                    .collect(),
            ),
            made: Mutex::new(Vec::new()),
            problems: Mutex::new(Vec::new()),
            home_text: home.text(),
        })
    }

    fn take(&self, channel: &str, args: Vec<Value>) -> Result<Value, String> {
        let call = json!({ "channel": channel, "args": args });
        self.made.lock().unwrap().push(call.clone());
        let mut entries = self.entries.lock().unwrap();
        for (entry, used) in entries.iter_mut() {
            if !*used && entry["channel"] == call["channel"] && entry["args"] == call["args"] {
                *used = true;
                return match entry.get("reject") {
                    Some(Value::String(reject)) => Err(reject.clone()),
                    Some(other) if !other.is_null() => Err(other.to_string()),
                    _ => Ok(entry.get("reply").cloned().unwrap_or(Value::Null)),
                };
            }
        }
        self.problems.lock().unwrap().push(format!(
            "{channel}: the recording holds no unused call with the arguments {}, but the Rust made one",
            call["args"].to_string().replace(&self.home_text, "<HOME>")
        ));
        Err(format!("scripted:{channel}:unrecorded"))
    }

    /// The problems of the step: every call the recording holds that the Rust never made, and every call
    /// the Rust made that the recording does not (already pushed), then the two orders canonicalised.
    fn finish(&self) -> Vec<String> {
        let mut out = std::mem::take(&mut *self.problems.lock().unwrap());
        for (entry, used) in self.entries.lock().unwrap().iter() {
            if !*used {
                out.push(format!(
                    "{}: recorded, but the Rust never made it",
                    entry["channel"].as_str().unwrap_or("<no channel>")
                ));
            }
        }
        let made = canonical_run(&self.made.lock().unwrap());
        let recorded: Vec<Value> = self
            .entries
            .lock()
            .unwrap()
            .iter()
            .map(|(e, _)| json!({ "channel": e["channel"], "args": e["args"] }))
            .collect();
        let recorded = canonical_run(&recorded);
        if out.is_empty() && made != recorded {
            out.push(format!(
                "the scan calls differ in order after the oracle's sort of a same-channel run: recorded {}, the Rust made {}",
                channels_of(&recorded),
                channels_of(&made)
            ));
        }
        out
    }
}

fn channels_of(calls: &[Value]) -> String {
    calls
        .iter()
        .map(|c| c["channel"].as_str().unwrap_or("?"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The oracle's sort key (`JSON.stringify(args)` of a call): the first path the arguments name, quoted as
/// JSON writes it, then the rest of the arguments.
fn sort_key(call: &Value) -> String {
    let first = &call["args"][0];
    let path = first["exePath"]
        .as_str()
        .or_else(|| first["path"].as_str())
        .unwrap_or_default();
    format!("{}{}", json!(path), first["appId"])
}

/// `canonRust`: a run of consecutive same-channel calls is sorted by its arguments.
fn canonical_run(calls: &[Value]) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    let mut i = 0;
    while i < calls.len() {
        let mut j = i;
        while j < calls.len() && calls[j]["channel"] == calls[i]["channel"] {
            j += 1;
        }
        let mut run = calls[i..j].to_vec();
        run.sort_by_key(sort_key);
        out.extend(run);
        i = j;
    }
    out
}

impl PeScans for Recorded {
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

/// `value` with `verdict.scannedAt` masked and the lists the oracle sorted by path (`shimPaths`,
/// `restored`) sorted, so a recording and an answer compare alike.
fn canonical(value: &Value) -> Value {
    let mut out = value.clone();
    if out["verdict"]["scannedAt"].is_string() {
        out["verdict"]["scannedAt"] = json!("<scannedAt>");
    }
    for key in ["shimPaths", "restored"] {
        if let Some(list) = out[key].as_array().cloned() {
            let mut list: Vec<String> = list
                .iter()
                .map(|v| v.as_str().unwrap_or_default().to_string())
                .collect();
            list.sort();
            out[key] = json!(list);
        }
    }
    out
}

fn limited(v: &Value) -> String {
    let text = v.to_string();
    if text.len() > 900 {
        format!("{}...", &text[..900])
    } else {
        text
    }
}

/// The cases whose recorded refusal quoted its input; `place/deltas.json` names exactly these (module doc).
const DELTAS: [&str; 5] = [
    "place--drm-error-results-never-read-the-exe",
    "place--error-exe-dot-dot-escape-lexically-outside-the-bottle",
    "place--error-exe-outside-the-bottle",
    "place--error-non-numeric-app-id",
    "place--error-unsafe-bottle-name",
];

/// The fixed texts the TypeScript followed with `: "<what it was given>"`.
const ECHOED: [&str; 4] = [
    "Invalid appId",
    "Invalid bottle name",
    "Game exe path is outside the bridge bottle",
    "Runtime-loaded dll path is outside the bridge bottle",
];

/// The fixed text of a recorded `error` that quoted its input, or `None`.
fn echoed_text(result: &Value) -> Option<&'static str> {
    let error = result["error"].as_str()?;
    ECHOED.into_iter().find(|fixed| {
        error
            .strip_prefix(fixed)
            .is_some_and(|tail| tail.starts_with(": \"") && tail.ends_with('"'))
    })
}

/// `verdict.missingImports` (quick 261230-r7h) is the Rust's own member, which no recording holds. It is taken out before
/// the compare and held to its rule instead: a non-empty part of a miss verdict's `missingSymbols`.
fn take_missing_imports(got: &mut Value) -> Option<String> {
    let verdict = got.get_mut("verdict")?.as_object_mut()?;
    let imports = verdict.remove("missingImports")?;
    let missing = verdict["missingSymbols"].as_array()?;
    let holds = verdict["status"] == json!("miss")
        && imports
            .as_array()
            .is_some_and(|names| !names.is_empty() && names.iter().all(|n| missing.contains(n)));
    (!holds).then(|| format!("missingImports {imports} is not a part of the misses"))
}

fn replay(case: &Case) -> Vec<String> {
    let mut problems = Vec::new();
    let steps = case.steps();
    if steps.is_empty() {
        problems.push(format!("{}: no steps", case.id));
    }
    let home = FakeHome::for_case(case);
    write_built_shims(case, &home);
    let mut seeded = SeededTree::seed(case, &home);
    let scripted = Scripted::new(case, &home);
    let mut ran = Vec::new();
    for (i, step) in steps.iter().enumerate() {
        let at = format!("{} step {i} ({})", case.id, step.op());
        assert_eq!(
            step.op(),
            "placeShimForGame",
            "a place op this replay does not know: {}",
            step.op()
        );
        let recorded = Recorded::new(step, &home);
        let ctx = place_ctx(recorded.clone(), &scripted, &home);
        let args: PlaceArgs = serde_json::from_value(place_args_of(step, &home))
            .unwrap_or_else(|e| panic!("{at}: the recorded input does not decode: {e}"));
        assert!(
            args.within_bounds(),
            "{at}: the recorded input is out of bounds"
        );
        let mut got = canonical(&home.normalise(&place_shim(&ctx, &args).to_json()));
        problems.extend(take_missing_imports(&mut got).map(|p| format!("{at}: {p}")));
        let mut want = canonical(step.result());
        if DELTAS.contains(&case.id.as_str()) {
            if let Some(fixed) = echoed_text(&want) {
                want["error"] = json!(fixed);
            }
        }
        if got != want {
            problems.push(format!(
                "{at}: recorded {}, the Rust answered {}",
                limited(&want),
                limited(&got)
            ));
        }
        problems.extend(recorded.finish().into_iter().map(|p| format!("{at}: {p}")));
        ran.push(at);
    }
    for (step, at) in steps.iter().zip(ran) {
        seeded.check_step(&home, step, &at, &mut problems);
    }
    problems
}

#[test]
fn every_place_case_replays_through_the_rust_placement() {
    let (cases, manifest) = load_family("place").expect("the place family loads");
    assert!(
        manifest.floor >= PLACE_FLOOR && cases.len() >= PLACE_FLOOR,
        "the place family is {} cases, floor {}; this test carries its own floor {PLACE_FLOOR}",
        cases.len(),
        manifest.floor
    );
    // Every recorded case is replayed: the count the manifest carries is the count compared, and there is no
    // skip list (the DRM-stamp cases, the last to land, are replayed with the rest).
    assert_eq!(
        cases.len(),
        manifest.count,
        "the place family is {} cases, the manifest counts {}",
        cases.len(),
        manifest.count
    );
    let mut problems = Vec::new();
    let mut compared = 0;
    for case in &cases {
        problems.extend(replay(case));
        compared += 1;
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    assert_eq!(compared, manifest.count);
    report("place", compared, PLACE_FLOOR);
}

/// `place/deltas.json` names exactly [`DELTAS`], each with a reason, and they are the cases whose recordings quote
/// an input in a refusal.
#[test]
fn deltas_json_names_exactly_the_deltas_table() {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/golden/place/deltas.json");
    let text = std::fs::read_to_string(&path).expect("place/deltas.json exists");
    let deltas: Value = serde_json::from_str(&text).expect("deltas.json is JSON");
    let deltas = deltas.as_object().expect("deltas.json is an object");
    let named: BTreeSet<&str> = deltas.keys().map(String::as_str).collect();
    let table: BTreeSet<&str> = DELTAS.iter().copied().collect();
    assert_eq!(named, table, "deltas.json names exactly DELTAS");
    let (cases, _) = load_family("place").expect("the place family loads");
    let computed: BTreeSet<&str> = cases
        .iter()
        .filter(|case| {
            case.steps()
                .iter()
                .any(|step| echoed_text(step.result()).is_some())
        })
        .map(|case| case.id.as_str())
        .collect();
    assert_eq!(computed, table, "DELTAS is the set the recordings compute");
    for (name, reason) in deltas {
        assert!(
            reason.as_str().is_some_and(|r| r.len() > 40),
            "{name} carries a reason"
        );
    }
}

#[test]
fn the_guard_edges_are_in_the_family_and_replayed() {
    let (cases, _) = load_family("place").expect("the place family loads");
    for id in EDGE_CASES {
        let case = cases
            .iter()
            .find(|c| c.id == id)
            .unwrap_or_else(|| panic!("the edge case {id} is not recorded"));
        assert!(!case.steps().is_empty(), "{id} has no steps");
        assert_eq!(replay(case), Vec::<String>::new(), "{id}");
    }
}

#[test]
fn every_status_placement_can_answer_is_replayed() {
    let (cases, _) = load_family("place").expect("the place family loads");
    let seen: std::collections::BTreeSet<String> = cases
        .iter()
        .flat_map(|c| c.steps())
        .map(|s| {
            s.result()["status"]
                .as_str()
                .unwrap_or_default()
                .to_string()
        })
        .collect();
    for status in [
        "placed",
        "already-placed",
        "placed-miss",
        "no-steam-api",
        "withheld",
        "shim-not-built",
        "error",
    ] {
        assert!(seen.contains(status), "no case records the status {status}");
    }
}

/// Task 3's replays: the DRM-stamp cases are all replayed, and the stamp is present on every recorded
/// non-error answer, so no case can pass by having its stamp dropped from the recording.
#[test]
fn the_drm_stamp_cases_are_replayed_and_the_stamp_is_on_every_non_error_answer() {
    let (cases, _) = load_family("place").expect("the place family loads");
    let drm: Vec<&Case> = cases
        .iter()
        .filter(|c| c.id.starts_with(DRM_CASE_PREFIX))
        .collect();
    assert!(
        drm.len() >= DRM_FLOOR,
        "{} DRM cases, floor {DRM_FLOOR}",
        drm.len()
    );
    for case in drm {
        assert_eq!(replay(case), Vec::<String>::new(), "{}", case.id);
    }
    for case in &cases {
        for step in case.steps() {
            let result = step.result();
            if result["status"] == "error" {
                // An error result never reads the exe: the DRM scans run only after validation.
                assert!(result.get("exeArch").is_none() && result.get("drm").is_none());
            } else if result["status"] == "shim-not-built" {
                // `withDrmWrapper` leaves it alone: only `drm` is attached.
                assert!(result.get("exeArch").is_none(), "{}", case.id);
            } else {
                assert!(
                    result.get("exeArch").is_some(),
                    "{}: a shim outcome without an `exeArch` stamp",
                    case.id
                );
            }
            // `drm` is absent only where the scan could not read or parse the exe (fail closed).
            let may_lack_drm = FAIL_CLOSED_DRM_CASES.contains(&case.id.as_str());
            if result["status"] != "error" && !may_lack_drm {
                assert!(
                    result.get("drm").is_some(),
                    "{}: a non-error answer without a `drm` key",
                    case.id
                );
            }
        }
    }
}

/// A one-step case over the plain x86 tree, written the way the oracle writes one.
fn planted(result: Value) -> Case {
    let value = json!({
        "family": "place", "case": "planted", "tag": "none", "platform": "darwin",
        "seed": {
            "config": {
                "appId": "1000000", "installdir": "SyntheticGame",
                "tree": [
                    { "path": "Game.exe", "importPe": { "plus": false, "dlls": ["steam_api.dll"] } },
                    { "path": "steam_api.dll", "text": "MZ game original steam_api.dll SteamUser023" }
                ],
                "builtShims": { "x86": true, "x64": true },
                "shimFilenames": { "x86": "steam_api.dll", "x64": "steam_api64.dll" },
                "scan": {}
            },
            "library": null, "stores": {}, "files": {}
        },
        "steps": [{
            "op": "placeShimForGame",
            "input": {
                "appId": "1000000",
                "gameExePath": "<HOME>/Library/Application Support/CrossOver/Bottles/GameLibSteamBridge-1000000/drive_c/Program Files (x86)/Steam/steamapps/common/SyntheticGame/Game.exe",
                "opts": {
                    "shimSourcePath": "<HOME>/built-shims/steam_api.dll",
                    "shim64SourcePath": "<HOME>/built-shims/steam_api64.dll"
                }
            },
            "result": result,
            "rust": [],
            "emits": [], "bus": [], "opens": [], "spawns": [],
            "files": { "created": [], "removed": [] }, "atMs": 0
        }]
    });
    Case {
        id: "planted".to_string(),
        text: value.to_string(),
        value,
    }
}

#[test]
fn a_replay_that_disagrees_with_the_recording_fails() {
    // The guard that proves the comparison can fail: the exe's import scan is unrecorded here, so the Rust's
    // scan call is a problem and the answer (a scan failure) is not the recorded `placed`.
    let problems = replay(&planted(json!({ "status": "placed" })));
    assert!(
        problems.iter().any(|p| p.contains("recorded")),
        "{problems:?}"
    );
    assert!(
        problems
            .iter()
            .any(|p| p.contains("scan_steam_api_imports")),
        "{problems:?}"
    );
}

#[test]
#[should_panic(expected = "a place op this replay does not know")]
fn an_op_the_replay_does_not_know_fails_rather_than_skips() {
    let mut case = planted(json!({ "status": "placed" }));
    case.value["steps"][0]["op"] = json!("someNewOracleOp");
    let _ = replay(&case);
}

#[test]
fn the_oracles_sort_of_a_same_channel_run_is_the_replays() {
    let call = |channel: &str, path: &str| json!({ "channel": channel, "args": [{ "exePath": path, "appId": "1" }] });
    let made = vec![
        call("scan_steam_api_imports", "/g/Game.exe"),
        call("scan_steam_api_imports", "/g/Engine.dll"),
        call("scan_steam_drm", "/g/Game.exe"),
    ];
    let canon = canonical_run(&made);
    assert_eq!(canon[0]["args"][0]["exePath"], "/g/Engine.dll");
    assert_eq!(canon[1]["args"][0]["exePath"], "/g/Game.exe");
    assert_eq!(canon[2]["channel"], "scan_steam_drm");
}
