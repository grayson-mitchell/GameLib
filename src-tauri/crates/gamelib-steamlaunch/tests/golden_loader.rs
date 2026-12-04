//! The loader proves itself on the recorded `route` family, then refuses each vacuous shape on a temp
//! root: a missing family, an empty family directory, a manifest whose count disagrees with the files,
//! a floor below 1 and a case that drifted from the 90.2-01 shape (82 D-05).

mod common;

use std::fs;
use std::path::Path;

use common::{golden_root, load_family, load_family_in, report, try_load_family_in, GoldenCase};
use serde_json::{json, Value};

fn case_value(family: &str, id: &str) -> Value {
    json!({
        "family": family,
        "case": id,
        "tag": "none",
        "platform": "darwin",
        "seed": {
            "config": {}, "library": null, "stores": {}, "files": {}, "metadata": {}, "bridge": {}
        },
        "steps": [{
            "op": "probe", "input": null, "result": null, "rust": [],
            "emits": [], "bus": [], "opens": [], "spawns": [], "kills": [],
            "files": { "created": [], "removed": [] }, "atMs": 0,
        }],
    })
}

fn write_case(dir: &Path, case: &Value) {
    let id = case["case"].as_str().expect("a case id");
    fs::write(dir.join(format!("{id}.json")), case.to_string()).expect("write a case");
}

fn write_manifest(dir: &Path, count: usize, floor: usize) {
    fs::write(
        dir.join("MANIFEST.json"),
        json!({ "count": count, "floor": floor }).to_string(),
    )
    .expect("write the manifest");
}

fn panic_text(run: impl FnOnce() + std::panic::UnwindSafe) -> String {
    let err = std::panic::catch_unwind(run).expect_err("the loader panics");
    err.downcast_ref::<String>()
        .cloned()
        .or_else(|| err.downcast_ref::<&str>().map(|s| s.to_string()))
        .unwrap_or_default()
}

#[test]
fn the_route_family_loads_against_its_manifest_sorted_by_case_id() {
    let (cases, manifest) = load_family_in(&golden_root(), "route");
    assert_eq!(cases.len(), manifest.count);
    assert!(manifest.floor >= 1 && manifest.count >= manifest.floor);
    assert_eq!(load_family("route").len(), manifest.count);
    let ids: Vec<&str> = cases.iter().map(|c| c.case.as_str()).collect();
    let mut sorted = ids.clone();
    sorted.sort();
    assert_eq!(ids, sorted, "cases come back sorted by case id");
    for case in &cases {
        assert_eq!(case.family, "route");
        assert!(case.case.starts_with("route--"), "{}", case.case);
        assert!(!case.steps.is_empty(), "{}", case.case);
    }
    // The fail-closed read Task 1 of 90.2-01 recorded first.
    let first = cases
        .iter()
        .find(|c| c.case == "route--bridge-route-read-rejects-non-numeric")
        .expect("the first recorded route case");
    assert!(first.steps.iter().all(|s| s.rust.is_empty()));
    report("route", cases.len(), manifest.floor);
}

#[test]
fn every_recorded_family_is_the_90_2_01_shape() {
    let root = golden_root();
    let mut families: Vec<String> = fs::read_dir(&root)
        .expect("the golden root lists")
        .filter_map(|e| {
            let e = e.ok()?;
            e.path()
                .is_dir()
                .then(|| e.file_name().into_string().ok())?
        })
        .collect();
    families.sort();
    assert!(families.contains(&"route".to_string()), "{families:?}");
    for family in &families {
        let (cases, manifest) = load_family_in(&root, family);
        report(family, cases.len(), manifest.floor);
    }
}

#[test]
fn a_missing_family_panics_as_not_recorded() {
    let root = tempfile::tempdir().expect("temp root");
    let path = root.path().to_path_buf();
    let text = panic_text(move || {
        load_family_in(&path, "absent");
    });
    assert!(text.contains("is not recorded"), "{text}");
}

#[test]
fn an_empty_family_directory_panics_even_with_a_zero_manifest() {
    let root = tempfile::tempdir().expect("temp root");
    let dir = root.path().join("fam");
    fs::create_dir_all(&dir).expect("family dir");
    write_manifest(&dir, 0, 0);
    let path = root.path().to_path_buf();
    let text = panic_text(move || {
        load_family_in(&path, "fam");
    });
    assert!(text.contains("is empty"), "{text}");
}

#[test]
fn a_manifest_count_that_differs_from_the_files_panics() {
    let root = tempfile::tempdir().expect("temp root");
    let dir = root.path().join("fam");
    fs::create_dir_all(&dir).expect("family dir");
    write_case(&dir, &case_value("fam", "fam--a"));
    write_manifest(&dir, 2, 1);
    let path = root.path().to_path_buf();
    let text = panic_text(move || {
        load_family_in(&path, "fam");
    });
    assert!(text.contains("says 2 cases, 1 case files"), "{text}");

    // The same directory loads once the count matches: the guard is the count, not the directory.
    write_manifest(&dir, 1, 1);
    let (cases, _) = load_family_in(root.path(), "fam");
    assert_eq!(cases.len(), 1);
}

#[test]
fn a_floor_below_one_or_above_the_count_errors() {
    let root = tempfile::tempdir().expect("temp root");
    let dir = root.path().join("fam");
    fs::create_dir_all(&dir).expect("family dir");
    write_case(&dir, &case_value("fam", "fam--a"));

    write_manifest(&dir, 1, 0);
    let err = try_load_family_in(root.path(), "fam").expect_err("floor 0");
    assert!(err.contains("below 1"), "{err}");

    write_manifest(&dir, 1, 3);
    let err = try_load_family_in(root.path(), "fam").expect_err("count 1 under floor 3");
    assert!(err.contains("below the manifest floor 3"), "{err}");
}

#[test]
fn a_case_off_the_contract_shape_errors() {
    let root = tempfile::tempdir().expect("temp root");
    let dir = root.path().join("fam");
    fs::create_dir_all(&dir).expect("family dir");
    write_manifest(&dir, 1, 1);

    // A step without `kills` (the 90.1 shape) is not a 90.2 case.
    let mut value = case_value("fam", "fam--a");
    value["steps"][0]
        .as_object_mut()
        .expect("a step")
        .remove("kills");
    write_case(&dir, &value);
    let err = try_load_family_in(root.path(), "fam").expect_err("no kills");
    assert!(err.contains("not the 90.2-01 case shape"), "{err}");

    // An unknown member is drift, not a field to ignore.
    let mut value = case_value("fam", "fam--a");
    value["steps"][0]["spawns"] = json!([{
        "argv": ["/bin/ps"], "class": "helper", "timeoutMs": 2000, "reply": null, "pgid": 1,
    }]);
    write_case(&dir, &value);
    let err = try_load_family_in(root.path(), "fam").expect_err("an unknown spawn member");
    assert!(err.contains("pgid"), "{err}");

    // A file whose `case` is not its stem.
    let value = case_value("fam", "fam--b");
    fs::write(dir.join("fam--a.json"), value.to_string()).expect("write");
    let err = try_load_family_in(root.path(), "fam").expect_err("stem mismatch");
    assert!(err.contains("not `fam--a`"), "{err}");

    // The well-formed case loads, with its typed members.
    write_case(&dir, &case_value("fam", "fam--a"));
    let (cases, _): (Vec<GoldenCase>, _) = load_family_in(root.path(), "fam");
    assert_eq!(cases[0].steps[0].op, "probe");
    assert_eq!(cases[0].steps[0].at_ms, 0);
}
