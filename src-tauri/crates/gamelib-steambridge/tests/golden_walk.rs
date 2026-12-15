//! The walk family (95-05) replayed through `gamelib_steambridge::walk` (95-08): bottle containment by
//! resolve-and-relative (a sibling bottle sharing a name prefix and `..` are outside, never a text prefix),
//! the walk root, the runtime-loaded `steam_api` walk, the Unreal layout, the importer-PE walk through the
//! `PeScans` port, the managed (Mono) scan with its per-arch family partition (Pitfall 9) and the
//! AnyCPU-aware arch read.
//!
//! Each case seeds its tree into a fresh fake profile (`common::tree`), runs every recorded step through
//! the Rust, and holds three things to the recording: the step's answer, the game folder's manifest after
//! it, and the files created and removed under the profile. The importer walk's `scan_steam_api_imports`
//! calls are asserted against the recording by `Scripted` (channel, arguments and order), so a scan the
//! TypeScript made and the Rust did not, or the reverse, fails the step.
//!
//! Ordering. The Rust walks a folder in name order, so it never mimics the filesystem's own order the
//! TypeScript's results had. A list the oracle sorted by path (`byPath`) is compared as sorted; the one the
//! oracle left in walk order (the importer walk with priority paths: Shipping exes first) is compared as
//! recorded. The two cap cases record counts only.
//!
//! Every step of every case must be an op this file knows: an unknown op fails the replay, so a recorded
//! step can never be skipped. Unix only: a case seeds symlinks, and a recorded path is `/`-separated.
#![cfg(unix)]

mod common;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use common::tree::SeededTree;
use common::{build_ctx, load_family, report, Case, FakeHome, Scripted, Step};
use gamelib_steambridge::ports::{BridgeCtx, PeScans};
use gamelib_steambridge::verdict::ScanArch;
use gamelib_steambridge::walk::{
    find_runtime_loaded_steam_api_dlls, find_steam_api_importer_pes, find_unreal_layout,
    is_contained_within, partition_managed_imports, read_file_effective_arch, resolve_walk_root,
    scan_managed_steam_api, served_families_for, ManagedScanResult, WalkWarning, IL2CPP_REASON,
};
use serde_json::{json, Value};

/// The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it.
const WALK_FLOOR: usize = 36;

/// The cases that carry the hostile-path edge (the sibling prefix, `..`, a symlink out, the 512 cap). The
/// STM-03 edge-coverage row is unclassified, so these are this plan's own edge, not a claimed one.
const HOSTILE_CASES: [&str; 4] = [
    "walk--contain-sibling-prefix",
    "walk--contain-dotdot",
    "walk--contain-symlink-out",
    "walk--importer-512-file-cap",
];

/// The importer walk's cap case answers every scan `x64` and counts them: the recording holds no `rust`
/// entries for it, since which 512 of the 520 files were scanned followed the TypeScript's directory order.
struct CountingScans {
    calls: AtomicUsize,
}

impl PeScans for CountingScans {
    fn steam_api_imports(&self, _exe: &Path, _app_id: &str) -> Result<Value, String> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(
            json!({ "status": "ok", "arch": "x64", "dll": "steam_api64.dll", "symbols": ["SteamAPI_Init"] }),
        )
    }
    fn pe_imported_dlls(&self, _exe: &Path) -> Result<Value, String> {
        Err("unscripted".to_string())
    }
    fn contained_real(&self, _path: &Path, _root: &Path) -> Result<Value, String> {
        Err("unscripted".to_string())
    }
    fn steam_drm(&self, _exe: &Path) -> Result<Value, String> {
        Err("unscripted".to_string())
    }
    fn steamstub_section(&self, _exe: &Path) -> Result<Value, String> {
        Err("unscripted".to_string())
    }
}

fn arch_word(arch: ScanArch) -> &'static str {
    match arch {
        ScanArch::X86 => "x86",
        ScanArch::X64 => "x64",
    }
}

fn arch_of(v: &Value) -> ScanArch {
    match v.as_str() {
        Some("x86") => ScanArch::X86,
        Some("x64") => ScanArch::X64,
        other => panic!("not an arch: {other:?}"),
    }
}

fn strs(v: &Value) -> Vec<String> {
    v.as_array()
        .unwrap_or_else(|| panic!("not a list: {v}"))
        .iter()
        .map(|s| {
            s.as_str()
                .unwrap_or_else(|| panic!("not a string: {s}"))
                .to_string()
        })
        .collect()
}

fn path_text(path: &Path) -> Value {
    json!(path.to_string_lossy())
}

/// What a step ran, to compare with the recording: the answer in the recording's own shape (paths still
/// the profile's own spelling).
struct Ran {
    got: Value,
}

struct Replay<'a> {
    home: &'a FakeHome,
    seeded: &'a SeededTree,
    ctx: &'a BridgeCtx,
    /// The arch of the last managed scan, which the partition step after it reads its served families for.
    last_scan_arch: Option<ScanArch>,
}

impl Replay<'_> {
    fn path_in(&self, input: &Value, key: &str) -> PathBuf {
        PathBuf::from(
            self.home
                .expand_text(input[key].as_str().unwrap_or_else(|| panic!("no {key}"))),
        )
    }

    fn paths_in(&self, input: &Value, key: &str) -> Vec<PathBuf> {
        strs(&input[key])
            .iter()
            .map(|s| PathBuf::from(self.home.expand_text(s)))
            .collect()
    }

    fn run(&mut self, step: &Step) -> Ran {
        let input = step.input();
        let want = step.result();
        let got = match step.op() {
            "isContainedWithin" => {
                json!(is_contained_within(
                    &self.path_in(input, "root"),
                    &self.path_in(input, "candidate")
                ))
            }
            "resolveWalkRoot" => {
                let root = input["gameInstallRoot"]
                    .as_str()
                    .map(|s| PathBuf::from(self.home.expand_text(s)));
                path_text(&resolve_walk_root(
                    &self.path_in(input, "bottleDir"),
                    &self.path_in(input, "exePath"),
                    root.as_deref(),
                ))
            }
            "findRuntimeLoadedSteamApiDlls" => {
                let found = find_runtime_loaded_steam_api_dlls(
                    &self.path_in(input, "root"),
                    &self.paths_in(input, "extraRoots"),
                );
                Value::Array(
                    found
                        .iter()
                        .map(|d| {
                            json!({ "name": d.name, "path": path_text(&d.path), "isGameLibShim": d.is_gamelib_shim })
                        })
                        .collect(),
                )
            }
            "findUnrealLayout" => {
                match find_unreal_layout(
                    &self.path_in(input, "bottleDir"),
                    &self.path_in(input, "ueRoot"),
                ) {
                    None => Value::Null,
                    Some(layout) => json!({
                        "steamworksDir": layout.steamworks_dir.as_deref().map(path_text),
                        "shippingExes": layout.shipping_exes.iter().map(|p| path_text(p)).collect::<Vec<_>>(),
                    }),
                }
            }
            "findSteamApiImporterPes" => self.importer(input, want),
            "scanManagedSteamApi" => self.managed(input, want),
            "partitionManagedImports" => {
                let names = strs(&input["names"]);
                let served = strs(&input["servedFamilies"]);
                if input.get("name").is_none() {
                    // The partition after a scan: the recorded served families are the scanned arch's, which
                    // the Rust tables must reproduce.
                    let arch = self
                        .last_scan_arch
                        .expect("a partition step follows a managed scan");
                    let mut own: Vec<String> = served_families_for(arch)
                        .into_iter()
                        .map(str::to_string)
                        .collect();
                    own.sort();
                    assert_eq!(own, served, "the served families of {}", arch_word(arch));
                }
                let part = partition_managed_imports(&names, &served);
                json!({ "required": part.required, "unservedFamilyCount": part.unserved_family_count })
            }
            "servedFamiliesFor" => {
                let family: Vec<&str> = served_families_for(arch_of(&input["arch"]))
                    .into_iter()
                    .collect();
                json!(family)
            }
            "readFileEffectiveArch" => {
                let path = self
                    .seeded
                    .game_path(input["path"].as_str().expect("a path"));
                match read_file_effective_arch(&path) {
                    Some(arch) => json!(arch_word(arch)),
                    None => Value::Null,
                }
            }
            other => panic!("a walk op this replay does not know: {other}"),
        };
        Ran { got }
    }

    fn importer(&self, input: &Value, want: &Value) -> Value {
        let counting = want.get("scans").is_some().then(|| {
            Arc::new(CountingScans {
                calls: AtomicUsize::new(0),
            })
        });
        let ctx = match &counting {
            Some(scans) => BridgeCtx {
                scans: scans.clone(),
                ..self.ctx.clone()
            },
            None => self.ctx.clone(),
        };
        let mut warnings: Vec<String> = Vec::new();
        let found = find_steam_api_importer_pes(
            ctx.scans.as_ref(),
            input["label"].as_str().expect("a label"),
            &self.path_in(input, "root"),
            &self.path_in(input, "excludePath"),
            &self.paths_in(input, "priorityPaths"),
            &mut |w: WalkWarning| warnings.push(w.message()),
        );
        match counting {
            Some(scans) => json!({
                "scans": scans.calls.load(Ordering::SeqCst),
                "found": found.len(),
                "warnings": warnings,
            }),
            None => json!({
                "found": found
                    .iter()
                    .map(|f| json!({
                        "path": path_text(&f.path),
                        "arch": arch_word(f.arch),
                        "symbols": f.symbols,
                        "delaySymbols": f.delay_symbols,
                    }))
                    .collect::<Vec<_>>(),
                "warnings": warnings,
            }),
        }
    }

    fn managed(&mut self, input: &Value, want: &Value) -> Value {
        let arch = arch_of(&input["arch"]);
        self.last_scan_arch = Some(arch);
        let mut warnings: Vec<String> = Vec::new();
        let scan = scan_managed_steam_api(
            &self.path_in(input, "exePath"),
            &self.path_in(input, "bottleDir"),
            arch,
            &mut |w: WalkWarning| warnings.push(w.message()),
        );
        let scan = match scan {
            ManagedScanResult::Mono {
                assemblies,
                unparsed,
                symbols,
                version_strings,
            } => json!({
                "kind": "mono",
                "assemblies": assemblies,
                "unparsed": unparsed,
                "symbols": symbols,
                "versionStrings": version_strings,
            }),
            ManagedScanResult::Il2cpp => json!({ "kind": "il2cpp", "reason": IL2CPP_REASON }),
            ManagedScanResult::None => json!({ "kind": "none" }),
        };
        if want.get("warnings").is_some() || !warnings.is_empty() {
            json!({ "scan": scan, "warnings": warnings })
        } else {
            scan
        }
    }
}

/// `value` with the lists the oracle sorted by path (`byPath`) sorted the same way, so a recording and an
/// answer compare as sets there and in order everywhere else.
fn canonical(step: &Step, value: &Value) -> Value {
    let by_path = |list: &Value| -> Value {
        let mut rows = list.as_array().cloned().unwrap_or_default();
        rows.sort_by(|a, b| a["path"].as_str().cmp(&b["path"].as_str()));
        Value::Array(rows)
    };
    match step.op() {
        "findRuntimeLoadedSteamApiDlls" => by_path(value),
        "findSteamApiImporterPes"
            if step.input()["priorityPaths"]
                .as_array()
                .is_some_and(Vec::is_empty) =>
        {
            let mut out = value.clone();
            if out["found"].is_array() {
                out["found"] = by_path(&out["found"]);
            }
            out
        }
        "servedFamiliesFor" => {
            let mut list = strs(value);
            list.sort();
            json!(list)
        }
        _ => value.clone(),
    }
}

fn limited(v: &Value) -> String {
    let text = v.to_string();
    if text.len() > 700 {
        format!("{}...", &text[..700])
    } else {
        text
    }
}

fn replay(case: &Case) -> Vec<String> {
    let mut problems = Vec::new();
    let steps = case.steps();
    if steps.is_empty() {
        problems.push(format!("{}: no steps", case.id));
    }
    let home = FakeHome::for_case(case);
    let mut seeded = SeededTree::seed(case, &home);
    let scripted = Scripted::new(case, &home);
    let ctx = build_ctx(&scripted, &home);
    let mut replay = Replay {
        home: &home,
        seeded: &seeded,
        ctx: &ctx,
        last_scan_arch: None,
    };
    let mut ran = Vec::new();
    for (i, step) in steps.iter().enumerate() {
        let at = format!("{} step {i} ({})", case.id, step.op());
        scripted.begin(step);
        let out = replay.run(step);
        let got = canonical(step, &home.normalise(&out.got));
        let want = canonical(step, step.result());
        if got != want {
            problems.push(format!(
                "{at}: recorded {}, the Rust answered {}",
                limited(&want),
                limited(&got)
            ));
        }
        if let Err(more) = scripted.finish() {
            problems.extend(more.into_iter().map(|p| format!("{at}: {p}")));
        }
        ran.push(at);
    }
    // The tree and the file diff are checked after the answers: the walks only read, so each step's
    // manifest is the seed's.
    for (step, at) in steps.iter().zip(ran) {
        seeded.check_step(&home, step, &at, &mut problems);
    }
    problems
}

#[test]
fn every_walk_case_replays_through_the_rust_walks() {
    let (cases, manifest) = load_family("walk").expect("the walk family loads");
    assert!(
        manifest.floor >= WALK_FLOOR && cases.len() >= WALK_FLOOR,
        "the walk family is {} cases, floor {}; this test carries its own floor {WALK_FLOOR}",
        cases.len(),
        manifest.floor
    );
    let mut problems = Vec::new();
    for case in &cases {
        problems.extend(replay(case));
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    report("walk", cases.len(), WALK_FLOOR);
}

#[test]
fn the_hostile_path_cases_are_in_the_family_and_replayed() {
    let (cases, _) = load_family("walk").expect("the walk family loads");
    for id in HOSTILE_CASES {
        let case = cases
            .iter()
            .find(|c| c.id == id)
            .unwrap_or_else(|| panic!("the hostile case {id} is not recorded"));
        assert!(!case.steps().is_empty(), "{id} has no steps");
        assert_eq!(replay(case), Vec::<String>::new(), "{id}");
    }
}

/// A one-step case over an empty tree, written the way the oracle writes one, for the guards.
fn planted(op: &str, input: Value, result: Value) -> Case {
    let value = json!({
        "family": "walk", "case": "planted", "tag": "none", "platform": "darwin",
        "seed": {
            "config": { "appId": "1000000", "installdir": "SyntheticGame", "tree": [], "scanImports": {} },
            "library": null, "stores": {}, "files": {}
        },
        "steps": [{
            "op": op, "input": input, "result": result,
            "rust": [], "emits": [], "bus": [], "opens": [], "spawns": [],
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
    // The guard that proves the comparison can fail: a sibling bottle recorded as inside is reported.
    let case = planted(
        "isContainedWithin",
        json!({ "root": "<HOME>/b/x-1", "candidate": "<HOME>/b/x-10" }),
        json!(true),
    );
    let problems = replay(&case);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(
        problems[0].contains("recorded true, the Rust answered false"),
        "{problems:?}"
    );
}

#[test]
fn a_recorded_tree_the_rust_does_not_leave_fails() {
    let mut case = planted(
        "isContainedWithin",
        json!({ "root": "<HOME>/a", "candidate": "<HOME>/a/b" }),
        json!(true),
    );
    case.value["steps"][0]["tree"] = json!([{ "path": "ghost.dll", "size": 1 }]);
    let problems = replay(&case);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].contains("tree recorded"), "{problems:?}");
}

#[test]
#[should_panic(expected = "a walk op this replay does not know")]
fn an_op_the_replay_does_not_know_fails_rather_than_skips() {
    let _ = replay(&planted("someNewOracleOp", json!({}), json!(null)));
}
