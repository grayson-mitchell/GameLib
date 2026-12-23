//! Replays every `golden/files` case against `gamelib_app::files` (98-08).
//!
//! The goldens are recorded from the real TypeScript by `src/backend/testUtils/filesOracle` before that TypeScript is deleted. Every
//! case names a `kind` the replay dispatches on; its expected value is the TypeScript's own answer, byte for byte. A case named in
//! `deltas.json` (case id to the reason) is a deliberate Rust difference: it is not replayed, and the replay checks the delta file
//! names no case that is missing.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use gamelib_app::files::{
    classification_reply, classify_folder_target, contained_path, containment_reply,
    disk_space_reply, first_existing_ancestor, flatpak_accessible, has_root, is_launchable_bundle,
    is_writable, parse_df, parse_logical_disk, Flavour, FolderProbe,
};
use serde_json::Value;

/// The fewest cases the family may hold. The replay fails below it, and so does the manifest's floor, so deleting goldens (or
/// lowering the JSON alone) cannot turn the replay vacuous. Raise it with the case table.
const CASE_FLOOR: usize = 135;

fn family_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/golden/files")
}

fn read_json(path: &PathBuf) -> Value {
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

/// Every committed case sorted by id, the manifest, and the deltas (case id to reason; empty when there is no file).
fn load_family() -> (Vec<(String, Value)>, Value, HashMap<String, String>) {
    let dir = family_dir();
    let manifest = read_json(&dir.join("MANIFEST.json"));
    let mut cases = Vec::new();
    for entry in fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if name == "MANIFEST.json" || name == "deltas.json" || !name.ends_with(".json") {
            continue;
        }
        cases.push((name.trim_end_matches(".json").to_string(), read_json(&path)));
    }
    cases.sort_by(|a, b| a.0.cmp(&b.0));
    let deltas_path = dir.join("deltas.json");
    let deltas = if deltas_path.exists() {
        serde_json::from_value(read_json(&deltas_path)).unwrap()
    } else {
        HashMap::new()
    };
    (cases, manifest, deltas)
}

fn text<'a>(golden: &'a Value, key: &str) -> &'a str {
    golden[key]
        .as_str()
        .unwrap_or_else(|| panic!("{key} is text"))
}

/// A temporary directory removed on drop. Named by the process id and a counter, so two cases never share one.
struct TempRoot(PathBuf);

impl TempRoot {
    fn new(id: &str) -> TempRoot {
        let root = std::env::temp_dir().join(format!(
            "gamelib-app-golden-files-{}-{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        TempRoot(root)
    }
}

impl Drop for TempRoot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The real filesystem, as the shell's probe reads it: `canonicalize` then a directory test.
struct RealProbe;

impl FolderProbe for RealProbe {
    fn resolve_dir(&self, path: &str) -> Option<(String, bool)> {
        let real = fs::canonicalize(path).ok()?;
        let is_dir = fs::metadata(&real).ok()?.is_dir();
        Some((real.to_string_lossy().into_owned(), is_dir))
    }
}

/// A probe that finds nothing: the Windows cases name paths no posix host holds, so a shape-valid one reaches the probe and is missing.
struct NothingThere;

impl FolderProbe for NothingThere {
    fn resolve_dir(&self, _path: &str) -> Option<(String, bool)> {
        None
    }
}

/// Builds the case's tree under `root`. A symlink is created only where the host allows one.
fn build_tree(root: &std::path::Path, tree: &[Value]) {
    for entry in tree {
        let at = root.join(text(entry, "path"));
        match text(entry, "type") {
            "dir" => fs::create_dir_all(&at).unwrap(),
            "file" => {
                fs::create_dir_all(at.parent().unwrap()).unwrap();
                fs::write(&at, "x").unwrap();
            }
            "symlink" => {
                fs::create_dir_all(at.parent().unwrap()).unwrap();
                let target = root.join(text(entry, "target"));
                #[cfg(unix)]
                std::os::unix::fs::symlink(&target, &at).unwrap();
                #[cfg(windows)]
                std::os::windows::fs::symlink_dir(&target, &at).unwrap();
            }
            other => panic!("unknown tree entry type {other}"),
        }
    }
}

fn replay_case(id: &str, golden: &Value) {
    match text(golden, "kind") {
        "contained_path" => {
            let flavour = Flavour::from_name(text(golden, "flavour")).expect("a known flavour");
            let result = contained_path(text(golden, "root"), text(golden, "candidate"), flavour);
            assert_eq!(containment_reply(&result), golden["result"], "{id}");
        }
        "is_launchable_bundle" => {
            assert_eq!(
                is_launchable_bundle(text(golden, "name")),
                golden["bundle"].as_bool().unwrap(),
                "{id}"
            );
        }
        "classify_folder_target" => {
            if golden["unixOnly"].as_bool().unwrap() && !cfg!(unix) {
                return;
            }
            let recorded = Flavour::from_name(text(golden, "flavour")).expect("a known flavour");
            // A `{root}` case names a folder this test makes on the host's disk. A Windows folder is not a posix path,
            // and the shell only ever reads the host's disk with the host's flavour, so there the case is replayed
            // with the Win32 one (same expected outcome). The literal posix paths keep their own flavour.
            let flavour = if cfg!(windows) && text(golden, "path").starts_with("{root}") {
                Flavour::Win32
            } else {
                recorded
            };
            let root = TempRoot::new(id);
            build_tree(&root.0, golden["tree"].as_array().unwrap());
            let path = text(golden, "path").replace("{root}", root.0.to_str().unwrap());
            let result = match recorded {
                Flavour::Posix => classify_folder_target(&path, flavour, &RealProbe),
                Flavour::Win32 => classify_folder_target(&path, flavour, &NothingThere),
            };
            assert_eq!(classification_reply(&result), golden["outcome"], "{id}");
        }
        "parse_df" => {
            let result = match parse_df(text(golden, "stdout")) {
                Ok(figures) => serde_json::json!({
                    "total": figure_value(figures.total),
                    "free": figure_value(figures.free),
                }),
                Err(error) => serde_json::json!({ "error": error }),
            };
            assert_eq!(result, golden["result"], "{id}");
        }
        "parse_logical_disk" => {
            let figures = parse_logical_disk(text(golden, "stdout"), text(golden, "path"));
            let result = serde_json::json!({
                "free": figure_value(figures.free),
                "total": figure_value(figures.total),
            });
            assert_eq!(result, golden["result"], "{id}");
        }
        "disk_reply" => {
            // The reply is built from the figures `df` printed, for a path that exists outside a Flatpak sandbox. A listing with
            // no data line is the TypeScript's rejection (`rejects`), which the shell answers with zero figures instead.
            let parsed = parse_df(text(golden, "stdout"));
            if golden["rejects"].as_bool().unwrap() {
                assert!(
                    parsed.is_err(),
                    "{id}: the TypeScript rejected, so must the parse"
                );
                return;
            }
            let reply = disk_space_reply(parsed.unwrap(), true, true);
            assert_eq!(reply, golden["reply"], "{id}");
        }
        "path_has_root" => {
            let flavour = Flavour::from_name(text(golden, "flavour")).expect("a known flavour");
            assert_eq!(
                has_root(text(golden, "path"), flavour),
                golden["valid"].as_bool().unwrap(),
                "{id}"
            );
        }
        "df_target" => {
            if !cfg!(unix) {
                return;
            }
            let root = TempRoot::new(id);
            build_tree(&root.0, golden["tree"].as_array().unwrap());
            let root_text = root.0.to_str().unwrap();
            let path = text(golden, "path").replace("{root}", root_text);
            let target = first_existing_ancestor(&path, &|candidate| {
                std::path::Path::new(candidate).exists()
            });
            assert_eq!(
                target.replace(root_text, "{root}"),
                text(golden, "target"),
                "{id}"
            );
        }
        "valid_path" => {
            if !cfg!(unix) {
                return;
            }
            let root = TempRoot::new(id);
            build_tree(&root.0, golden["tree"].as_array().unwrap());
            let path = text(golden, "path").replace("{root}", root.0.to_str().unwrap());
            assert_eq!(
                is_writable(&path),
                golden["validPath"].as_bool().unwrap(),
                "{id}"
            );
        }
        other => panic!("{id}: unknown golden kind {other}"),
    }
}

/// A figure as the golden holds it: a whole number as an integer, `NaN` as `null`.
fn figure_value(value: f64) -> Value {
    if value.is_nan() {
        Value::Null
    } else if value.fract() == 0.0 {
        serde_json::json!(value as i64)
    } else {
        serde_json::json!(value)
    }
}

#[test]
fn the_flatpak_rule_reads_the_runtime_directory() {
    // Not recorded: the TypeScript read `process.env` and a module constant, so the rule is pinned here against its text.
    assert!(flatpak_accessible(
        false,
        Some("/run/user/1000"),
        "/run/user/1000/x"
    ));
    assert!(flatpak_accessible(
        true,
        Some("/run/user/1000"),
        "/home/u/Games"
    ));
    assert!(!flatpak_accessible(
        true,
        Some("/run/user/1000"),
        "/run/user/1000/x"
    ));
    assert!(!flatpak_accessible(true, None, "/run/user/1000/x"));
    assert!(!flatpak_accessible(true, Some(""), "/run/user/1000/x"));
    assert!(flatpak_accessible(true, None, "/home/u"));
}

#[test]
fn the_disk_goldens_hold_the_awkward_listings() {
    let (cases, _, deltas) = load_family();
    let kinds = |kind: &str| cases.iter().filter(|(_, g)| g["kind"] == kind).count();
    assert!(kinds("parse_df") >= 10, "too few df listings");
    assert!(
        kinds("parse_logical_disk") >= 15,
        "too few logical-disk listings"
    );
    assert!(kinds("df_target") >= 8, "too few df targets");
    assert!(kinds("path_has_root") >= 15, "too few path-root cases");
    assert!(kinds("disk_reply") >= 7, "too few reply cases");
    // The two deliberate differences are recorded, each with its reason.
    for id in ["valid-path-read-only-directory", "disk-reply-no-data-line"] {
        assert!(deltas.contains_key(id), "{id} is a delta and has no reason");
    }
}

#[test]
fn every_files_golden_replays() {
    let (cases, manifest, deltas) = load_family();
    assert!(
        cases.len() >= CASE_FLOOR,
        "{} cases, the floor is {CASE_FLOOR}",
        cases.len()
    );
    assert_eq!(manifest["count"].as_u64(), Some(cases.len() as u64));
    assert!(
        manifest["floor"].as_u64().unwrap() >= CASE_FLOOR as u64,
        "the manifest floor was lowered below the replay's"
    );
    for id in deltas.keys() {
        assert!(
            cases.iter().any(|(case, _)| case == id),
            "deltas.json names {id}, which is not a case"
        );
    }
    let mut replayed = 0;
    for (id, golden) in &cases {
        if deltas.contains_key(id) {
            continue;
        }
        replay_case(id, golden);
        replayed += 1;
    }
    assert!(replayed >= CASE_FLOOR - deltas.len(), "{replayed} replayed");
}

#[test]
fn the_containment_goldens_hold_both_outcomes_on_both_flavours() {
    // Guards the replay against going vacuous: an accepted and a refused case exist for each flavour.
    let (cases, _, _) = load_family();
    for flavour in ["posix", "win32"] {
        for outcome in ["ok", "refused"] {
            assert!(
                cases.iter().any(|(_, golden)| {
                    golden["kind"] == "contained_path"
                        && golden["flavour"] == flavour
                        && golden["result"].get(outcome).is_some()
                }),
                "no {outcome} containment case on {flavour}"
            );
        }
    }
}

#[test]
fn the_classification_goldens_hold_every_outcome() {
    let (cases, _, _) = load_family();
    for outcome in ["open", "reveal", "shape", "missing"] {
        assert!(
            cases.iter().any(|(_, golden)| {
                golden["kind"] == "classify_folder_target" && golden["outcome"] == outcome
            }),
            "no {outcome} classification case"
        );
    }
    assert!(
        cases
            .iter()
            .any(|(_, golden)| golden["kind"] == "is_launchable_bundle" && golden["bundle"] == true),
        "no bundle case"
    );
}
