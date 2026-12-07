//! The loader and the scripted ports prove themselves on a temp root before any family replays through
//! them: a missing family, a manifest that disagrees with the files, a wrong argument and a leftover call
//! each fail (82 D-05, T-90.1-07), and a `<HOME>` path survives the round trip.

mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::time::Duration;

use common::{build_ctx, load_family, load_family_in, Case, FakeHome, Scripted, Step, BASE_MS};
use serde_json::{json, Value};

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

fn case_value(id: &str, steps: Value) -> Value {
    json!({
        "family": "fam",
        "case": id,
        "tag": "none",
        "platform": "darwin",
        "seed": { "config": null, "library": null, "stores": {}, "files": {} },
        "steps": steps,
    })
}

fn one_step(rust: Value) -> Value {
    json!([{
        "op": "probe", "input": null, "result": null, "rust": rust,
        "emits": [], "bus": [], "opens": [], "spawns": [],
        "files": { "created": [], "removed": [] }, "atMs": 0,
    }])
}

fn case_of(value: Value) -> Case {
    Case {
        id: value["case"].as_str().unwrap_or_default().to_string(),
        value,
    }
}

fn first_step(case: &Case) -> Step {
    case.steps().into_iter().next().expect("one step")
}

#[test]
fn a_missing_family_is_not_recorded_never_empty() {
    let root = tempfile::tempdir().expect("temp root");
    let err = load_family_in(root.path(), "absent").expect_err("a missing family errors");
    assert!(err.contains("not recorded"), "{err}");
}

#[test]
fn a_manifest_that_disagrees_with_the_files_or_sits_under_its_floor_errors() {
    let root = tempfile::tempdir().expect("temp root");
    let dir = root.path().join("fam");
    fs::create_dir_all(&dir).expect("family dir");
    write_case(&dir, &case_value("a", one_step(json!([]))));

    write_manifest(&dir, 2, 1);
    let err = load_family_in(root.path(), "fam").expect_err("count 2 against 1 file");
    assert!(err.contains("says 2 cases, 1 case files"), "{err}");

    write_manifest(&dir, 1, 3);
    let err = load_family_in(root.path(), "fam").expect_err("count 1 under floor 3");
    assert!(err.contains("below the manifest floor 3"), "{err}");

    write_manifest(&dir, 1, 1);
    let (cases, manifest) = load_family_in(root.path(), "fam").expect("count == files >= floor");
    assert_eq!(cases.len(), 1);
    assert_eq!(manifest.count, 1);
    assert_eq!(cases[0].steps()[0].op(), "probe");
}

#[test]
fn a_recorded_call_with_different_args_fails_finish_naming_the_channel() {
    let case = case_of(case_value(
        "wrong-args",
        one_step(json!([{
            "channel": "steamcm_depot_key",
            "args": [{ "leaseId": 7, "appId": 440, "depotId": 441 }],
            "reply": { "ok": true },
        }])),
    ));
    let home = FakeHome::for_case(&case);
    let scripted = Scripted::new(&case, &home);
    let ctx = build_ctx(&case, &scripted, &home);
    scripted.begin(&first_step(&case));
    let reply = ctx.cm.depot_key(7, 440, 999);
    assert_eq!(
        reply,
        Err("scripted:steamcm_depot_key:mismatch".to_string())
    );
    let problems = scripted
        .finish()
        .expect_err("a wrong argument fails the case");
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(
        problems[0].starts_with("steamcm_depot_key:"),
        "{problems:?}"
    );
    assert!(problems[0].contains("999"), "{problems:?}");
}

#[test]
fn a_leftover_call_fails_finish_naming_its_channel() {
    let case = case_of(case_value(
        "leftover",
        one_step(json!([
            { "channel": "steamcm_licenses", "args": [{ "leaseId": 3 }], "reply": [] },
            { "channel": "steamcm_session_release", "args": [{ "leaseId": 3 }], "reply": {} },
        ])),
    ));
    let home = FakeHome::for_case(&case);
    let scripted = Scripted::new(&case, &home);
    let ctx = build_ctx(&case, &scripted, &home);
    scripted.begin(&first_step(&case));
    assert_eq!(ctx.cm.licenses(3), Ok(json!([])));
    let problems = scripted
        .finish()
        .expect_err("a leftover call fails the case");
    assert_eq!(
        problems,
        vec!["steamcm_session_release: recorded, but the Rust never made it".to_string()]
    );
}

#[test]
fn a_home_path_round_trips_through_the_seed_the_args_and_the_reply() {
    let mut value = case_value(
        "home",
        one_step(json!([{
            "channel": "steampoll_acf_read_state",
            "args": [{ "acfPath": "<HOME>/Steam/steamapps/appmanifest_440.acf" }],
            "reply": { "installDir": "<HOME>/Steam/steamapps/common/TF2" },
        }])),
    );
    value["seed"]["files"] = json!({
        "Steam/steamapps/libraryfolders.vdf": "\"libraryfolders\" { \"0\" { \"path\" \"<HOME>/Steam\" } }",
    });
    let case = case_of(value);
    let home = FakeHome::for_case(&case);

    let written = fs::read_to_string(home.path().join("Steam/steamapps/libraryfolders.vdf"))
        .expect("the seed file is written");
    assert!(written.contains(&home.text()), "{written}");
    assert!(!written.contains("<HOME>"), "{written}");

    let scripted = Scripted::new(&case, &home);
    let ctx = build_ctx(&case, &scripted, &home);
    scripted.begin(&first_step(&case));
    // Spelled as the code under test would build it from the profile root, on every OS.
    let acf = format!("{}/Steam/steamapps/appmanifest_440.acf", home.text());
    let reply = ctx
        .poll
        .op("steampoll_acf_read_state", json!({ "acfPath": acf }))
        .expect("the real path matches the recorded <HOME> path");
    let install_dir = reply["installDir"].as_str().expect("a path");
    assert!(install_dir.starts_with(&home.text()), "{install_dir}");
    assert_eq!(
        home.normalise(&reply),
        json!({ "installDir": "<HOME>/Steam/steamapps/common/TF2" })
    );
    scripted.finish().expect("the round trip is exact");
}

#[test]
fn emits_bus_opens_and_helper_runs_are_compared_with_the_recording() {
    let case = case_of(case_value(
        "observed",
        json!([{
            "op": "probe", "input": null, "result": null, "rust": [],
            "emits": [{ "channel": "progressUpdate", "args": [{ "appName": "440" }] }],
            "bus": [{ "event": "steam:installed", "payload": { "appId": "440" } }],
            "opens": ["steam://install/440"],
            "spawns": [{ "argv": ["<HOME>/helper", "--probe"], "timeoutMs": 5000,
                         "reply": { "stdout": "ok", "stderr": "", "code": 0 } }],
            "files": { "created": [], "removed": [] }, "atMs": 250,
        }]),
    ));
    let home = FakeHome::for_case(&case);
    let scripted = Scripted::new(&case, &home);
    let ctx = build_ctx(&case, &scripted, &home);
    scripted.begin(&first_step(&case));
    assert_eq!(ctx.clock.now_ms(), BASE_MS + 250);

    let helper = format!("{}/helper", home.text());
    let out = ctx
        .helper
        .run(vec![helper, "--probe".into()], Duration::from_millis(5000));
    assert_eq!((out.stdout.as_str(), out.code), ("ok", Some(0)));
    ctx.frontend
        .emit("progressUpdate", json!([{ "appName": "440" }]));
    ctx.frontend
        .bus("steam:installed", json!({ "appId": "440" }));
    // One open short: the comparison names the list that differs.
    let problems = scripted
        .finish()
        .expect_err("a missing open fails the case");
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].starts_with("opens:"), "{problems:?}");
}

#[test]
fn prompt_acks_are_seeded_and_the_sleeper_advances_the_clock_without_waiting() {
    let mut value = case_value("acks", one_step(json!([])));
    value["seed"]["stores"] = json!({ "steam_update_prompt_ack": { "440": "123" } });
    let case = case_of(value);
    let home = FakeHome::for_case(&case);
    let scripted = Scripted::new(&case, &home);
    let ctx = build_ctx(&case, &scripted, &home);
    scripted.begin(&first_step(&case));
    assert_eq!(ctx.acks.get("440"), Some("123".to_string()));
    ctx.acks.set("570", "9").expect("set");
    assert_eq!(ctx.acks.get("570"), Some("9".to_string()));

    let started = std::time::Instant::now();
    ctx.sleeper.sleep(Duration::from_secs(30));
    assert!(started.elapsed() < Duration::from_secs(1));
    assert_eq!(ctx.clock.now_ms(), BASE_MS + 30_000);
    assert_eq!(scripted.sleeps(), vec![Duration::from_secs(30)]);
    // The case's own token: cancelling it never reaches the process-wide one.
    ctx.shutdown.token().cancel();
    assert!(ctx.shutdown.token().is_cancelled());
    assert!(!gamelib_core::shutdown::global().token().is_cancelled());
    scripted.finish().expect("nothing recorded, nothing made");
}

#[test]
fn the_recorded_families_load_with_their_manifests() {
    for family in ["plan_select", "install_location"] {
        let (cases, manifest) = load_family(family).expect("the family loads");
        assert_eq!(cases.len(), manifest.count, "{family}");
        assert!(manifest.count >= manifest.floor, "{family}");
        // `rust` never holds `steamfiles_*`: the replay reads the seeded files.
        for case in &cases {
            for step in case.steps() {
                for entry in step.rust() {
                    let channel = entry["channel"].as_str().unwrap_or_default();
                    assert!(
                        !channel.starts_with("steamfiles_"),
                        "{}: {channel}",
                        case.id
                    );
                }
            }
        }
        common::report(family, cases.len(), manifest.floor);
    }
}

#[test]
fn the_fake_home_refuses_a_seed_path_outside_the_profile() {
    let home = FakeHome::new();
    let files = BTreeMap::from([("../escape".to_string(), "x".to_string())]);
    let escaped = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        home.write_files(&files);
    }));
    assert!(escaped.is_err());
}
