//! The loader and the scripted ports prove themselves on a temp root before any family replays through
//! them: a missing family, a manifest that disagrees with the files, an unknown or missing member, a wrong
//! argument and a leftover call each fail (82 D-05, T-95-19), and a `<HOME>` path survives the round trip.

mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use common::{
    build_ctx, build_install_ctx, build_maintenance_ctx, load_family, load_family_in,
    validate_case, Case, FakeHome, Scripted, Step, BASE_MS, HOME_TOKEN,
};
use gamelib_steambridge::place::PlaceArgs;
use gamelib_steambridge::ports::BridgeStore;
use gamelib_steambridge::redist::RedistInstallArgs;
use gamelib_steaminstall::plan::CancelToken;
use gamelib_steaminstall::ports::InstallCm;
use serde_json::{json, Map, Value};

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
        text: value.to_string(),
        value,
    }
}

fn first_step(case: &Case) -> Step {
    case.steps().into_iter().next().expect("one step")
}

/// A one-case family on a temp root, loaded.
fn load_one(value: &Value) -> Result<(), String> {
    let root = tempfile::tempdir().expect("temp root");
    let dir = root.path().join("fam");
    fs::create_dir_all(&dir).expect("family dir");
    write_case(&dir, value);
    write_manifest(&dir, 1, 1);
    load_family_in(root.path(), "fam").map(|_| ())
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

    // A manifest with a member nothing reads fails too.
    fs::write(
        dir.join("MANIFEST.json"),
        json!({ "count": 1, "floor": 1, "note": "x" }).to_string(),
    )
    .expect("write the manifest");
    let err = load_family_in(root.path(), "fam").expect_err("an unknown manifest member");
    assert!(err.contains("unknown member"), "{err}");
}

#[test]
fn an_unknown_member_anywhere_in_a_case_fails_the_load() {
    // At the case, the seed, the step, a step's files, and each kind of recorded entry.
    let mut at_case = case_value("a", one_step(json!([])));
    at_case["surprise"] = json!(1);
    let err = load_one(&at_case).expect_err("an unknown case member");
    assert!(err.contains("the case has the unknown member(s)"), "{err}");
    assert!(err.contains("surprise"), "{err}");

    let mut at_seed = case_value("a", one_step(json!([])));
    at_seed["seed"]["treee"] = json!([]);
    let err = load_one(&at_seed).expect_err("an unknown seed member");
    assert!(err.contains("`seed` has the unknown member(s)"), "{err}");

    let mut at_step = case_value("a", one_step(json!([])));
    at_step["steps"][0]["trees"] = json!([]);
    let err = load_one(&at_step).expect_err("an unknown step member");
    assert!(err.contains("step 0 has the unknown member(s)"), "{err}");

    let mut at_files = case_value("a", one_step(json!([])));
    at_files["steps"][0]["files"]["renamed"] = json!([]);
    let err = load_one(&at_files).expect_err("an unknown files member");
    assert!(err.contains("`files` has the unknown member(s)"), "{err}");

    let at_rust = case_value(
        "a",
        one_step(json!([{ "channel": "c", "args": [], "reply": null, "replay": 1 }])),
    );
    let err = load_one(&at_rust).expect_err("an unknown rust entry member");
    assert!(
        err.contains("`rust` entry has the unknown member(s)"),
        "{err}"
    );
}

#[test]
fn a_missing_member_or_a_wrong_shape_fails_the_load() {
    let mut no_tag = case_value("a", one_step(json!([])));
    no_tag.as_object_mut().expect("object").remove("tag");
    let err = load_one(&no_tag).expect_err("a case without a tag");
    assert!(err.contains("the case has no `tag`"), "{err}");

    let mut no_result = case_value("a", one_step(json!([])));
    no_result["steps"][0]
        .as_object_mut()
        .expect("object")
        .remove("result");
    let err = load_one(&no_result).expect_err("a step without a result");
    assert!(err.contains("step 0 has no `result`"), "{err}");

    let mut bad_list = case_value("a", one_step(json!([])));
    bad_list["steps"][0]["rust"] = json!({});
    let err = load_one(&bad_list).expect_err("a rust that is not a list");
    assert!(err.contains("`rust` is not a list"), "{err}");

    // The step's optional `tree` is a known member.
    let mut with_tree = case_value("a", one_step(json!([])));
    with_tree["steps"][0]["tree"] = json!([{ "path": "a", "size": 1, "sha1": "x" }]);
    load_one(&with_tree).expect("a step may carry a tree manifest");
    validate_case("direct", &with_tree).expect("validates directly too");
    let case = case_of(with_tree);
    assert!(first_step(&case).tree().is_some());

    // A case file that names another family fails.
    let mut wrong_family = case_value("a", one_step(json!([])));
    wrong_family["family"] = json!("other");
    let err = load_one(&wrong_family).expect_err("a case in the wrong family directory");
    assert!(err.contains("its `family` member is not `fam`"), "{err}");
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
    scripted.begin(&first_step(&case));
    let reply = scripted.depot_key(7, 440, 999);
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
fn a_call_the_recording_does_not_hold_fails_finish_naming_the_channel() {
    let case = case_of(case_value("extra", one_step(json!([]))));
    let home = FakeHome::for_case(&case);
    let scripted = Scripted::new(&case, &home);
    scripted.begin(&first_step(&case));
    assert_eq!(
        scripted.licenses(3),
        Err("scripted:steamcm_licenses:unrecorded".to_string())
    );
    let problems = scripted.finish().expect_err("an extra call fails the case");
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].starts_with("steamcm_licenses:"), "{problems:?}");
    assert!(
        problems[0].contains("holds no further call"),
        "{problems:?}"
    );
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
    scripted.begin(&first_step(&case));
    assert_eq!(scripted.licenses(3), Ok(json!([])));
    let problems = scripted
        .finish()
        .expect_err("a leftover call fails the case");
    assert_eq!(
        problems,
        vec!["steamcm_session_release: recorded, but the Rust never made it".to_string()]
    );
}

#[test]
fn a_reject_is_an_err_and_a_reply_is_an_ok() {
    let case = case_of(case_value(
        "answers",
        one_step(json!([
            { "channel": "steamcm_licenses", "args": [{ "leaseId": 1 }], "reject": "timeout" },
            { "channel": "steamsvc_session_acquire_open", "args": [{ "reason": "user-install" }],
              "reply": { "ok": true, "leaseId": 9, "steamId": "7656", "licenses": [] } },
        ])),
    ));
    let home = FakeHome::for_case(&case);
    let scripted = Scripted::new(&case, &home);
    scripted.begin(&first_step(&case));
    assert_eq!(scripted.licenses(1), Err("timeout".to_string()));
    assert_eq!(scripted.acquire_open("user-install"), Some(9));
    scripted.finish().expect("exactly what was recorded");
}

#[test]
fn a_home_path_round_trips_through_the_seed_the_args_and_the_reply() {
    let mut value = case_value(
        "home",
        one_step(json!([{
            "channel": "steamcm_content_servers",
            "args": [{ "leaseId": 4, "appId": 440 }],
            "reply": { "dir": "<HOME>/Steam/steamapps/common/TF2" },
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
    assert!(!written.contains(HOME_TOKEN), "{written}");

    let scripted = Scripted::new(&case, &home);
    scripted.begin(&first_step(&case));
    let reply = scripted
        .content_servers(4, Some(440))
        .expect("the recorded call matches");
    let dir = reply["dir"].as_str().expect("a path");
    assert!(dir.starts_with(&home.text()), "{dir}");
    assert_eq!(
        home.normalise(&reply),
        json!({ "dir": "<HOME>/Steam/steamapps/common/TF2" })
    );
    scripted.finish().expect("the round trip is exact");
}

#[test]
fn the_scan_ports_and_the_cm_share_one_ordered_queue_of_recorded_calls() {
    let case = case_of(case_value(
        "scans",
        one_step(json!([
            { "channel": "scan_steam_drm",
              "args": [{ "exePath": "<HOME>/g/Game.exe" }],
              "reply": { "parsed": true, "cegMarkers": [], "hasBindSection": false, "readError": null } },
            { "channel": "scan_contained_real",
              "args": [{ "path": "<HOME>/g/Game.exe", "rootDir": "<HOME>/g" }],
              "reply": { "real": "<HOME>/g/Game.exe", "reason": null } },
            { "channel": "scan_steamstub_section",
              "args": [{ "exePath": "<HOME>/g/Game.exe" }], "reply": { "drmWrapper": "none", "readError": null } },
            { "channel": "scan_steam_api_imports",
              "args": [{ "exePath": "<HOME>/g/Game.exe", "appId": "1000000" }],
              "reply": { "status": "ok", "arch": "x64", "dll": "steam_api64.dll", "symbols": [] } },
            { "channel": "scan_pe_imported_dlls",
              "args": [{ "exePath": "<HOME>/g/Game.exe" }], "reply": { "names": [] } },
            { "channel": "steamcm_anon_product_info",
              "args": [{ "apps": [1000000], "packages": [], "inclTokens": true }],
              "reply": { "ok": true, "result": {} } },
        ])),
    ));
    let home = FakeHome::for_case(&case);
    let scripted = Scripted::new(&case, &home);
    let ctx = build_ctx(&scripted, &home);
    scripted.begin(&first_step(&case));
    // Spelled as the recording's `<HOME>/...` expands: a port call is compared as text.
    let root = PathBuf::from(format!("{}/g", home.text()));
    let exe = PathBuf::from(format!("{}/g/Game.exe", home.text()));
    assert_eq!(
        ctx.scans.steam_drm(&exe).expect("drm")["parsed"],
        json!(true)
    );
    let real = ctx.scans.contained_real(&exe, &root).expect("contained");
    assert_eq!(
        home.normalise(&real),
        json!({ "real": "<HOME>/g/Game.exe", "reason": null })
    );
    assert!(ctx.scans.steamstub_section(&exe).is_ok());
    assert!(ctx.scans.steam_api_imports(&exe, "1000000").is_ok());
    assert!(ctx.scans.pe_imported_dlls(&exe).is_ok());
    assert!(ctx
        .cm
        .anon_product_info(vec![1_000_000], vec![], true, None)
        .is_ok());
    scripted.finish().expect("in the recorded order");

    // The same calls out of order are a mismatch naming the channel the Rust made.
    scripted.begin(&first_step(&case));
    assert_eq!(
        ctx.scans.steamstub_section(&exe),
        Err("scripted:scan_steamstub_section:mismatch".to_string())
    );
    let problems = scripted.finish().expect_err("out of order fails");
    assert!(
        problems
            .iter()
            .any(|p| p.starts_with("scan_steamstub_section:")),
        "{problems:?}"
    );
}

#[test]
fn the_bridge_store_is_seeded_from_steam_metadata_and_writes_stay_in_memory() {
    let mut value = case_value("store", one_step(json!([])));
    value["seed"]["stores"] = json!({
        "steam_metadata": {
            "1000000": { "art_cover": "", "bridge": { "steamApi": "x86" } },
            "2000000": { "art_cover": "" },
        }
    });
    let case = case_of(value);
    let home = FakeHome::for_case(&case);
    let scripted = Scripted::new(&case, &home);
    assert_eq!(
        scripted.bridge_record("1000000"),
        Some(json!({ "steamApi": "x86" }))
    );
    assert_eq!(scripted.bridge_record("2000000"), None);
    assert_eq!(scripted.bridge_record("3000000"), None);
    // A write to an app with no entry writes nothing.
    assert_eq!(
        scripted.replace_bridge_record("3000000", Some(json!({}))),
        Ok(false)
    );
    assert_eq!(scripted.metadata_entry("3000000"), None);
    // A write replaces only the `bridge` member.
    assert_eq!(
        scripted.replace_bridge_record("2000000", Some(json!({ "launchTarget": null }))),
        Ok(true)
    );
    assert_eq!(
        scripted.metadata_entry("2000000"),
        Some(json!({ "art_cover": "", "bridge": { "launchTarget": null } }))
    );
    assert_eq!(scripted.replace_bridge_record("2000000", None), Ok(true));
    assert_eq!(
        scripted.metadata_entry("2000000"),
        Some(json!({ "art_cover": "" }))
    );
}

#[test]
fn the_clock_starts_at_base_and_a_step_moves_it() {
    // `atMs` is relative to BASE_MS; the scripted ports carry no clock, so the case's own recorded value
    // is what the families read.
    let mut value = case_value("clock", one_step(json!([])));
    value["steps"][0]["atMs"] = json!(250);
    let case = case_of(value);
    assert_eq!(first_step(&case).at_ms(), 250);
    assert_eq!(BASE_MS + first_step(&case).at_ms(), 1_795_953_600_250);
}

#[test]
fn the_seeded_tree_spec_is_read_from_the_config() {
    let mut value = case_value("tree", one_step(json!([])));
    value["seed"]["config"] = json!({
        "appId": "1000000", "installdir": "G", "tree": [{ "path": "a.txt", "text": "x" }]
    });
    let case = case_of(value);
    assert_eq!(
        case.seed_tree(),
        Some(&json!([{ "path": "a.txt", "text": "x" }]))
    );
    assert_eq!(
        case_of(case_value("none", one_step(json!([])))).seed_tree(),
        None
    );
}

#[test]
fn the_recorded_families_load_with_their_manifests() {
    for family in [
        "coverage",
        "verdict",
        "launch_exe",
        "originals",
        "place",
        "walk",
    ] {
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

/// 95.2-05: every install port answers through the one recorded queue (order and arguments asserted), the
/// known-fix report is compared without its `enabled` flag, and the toast is compared with the step's `notifies`.
#[test]
fn the_install_ports_answer_from_the_recording_and_the_toast_is_compared() {
    let mut step = one_step(json!([
        { "channel": "steambridge_resolve_launch_exe",
          "args": [{ "appId": "1000000", "offline": false }], "reply": { "exe": "<HOME>/g/Game.exe" } },
        { "channel": "steambridge_place_shim",
          "args": [{ "appId": "1000000", "gameExePath": "<HOME>/g/Game.exe", "bottleName": "B" }],
          "reply": { "status": "placed" } },
        { "channel": "steambridge_redist_install",
          "args": [{ "appId": "1000000", "bottleSettings": { "wineCrossoverBottle": "B" }, "allowLogon": true }],
          "reply": { "status": "settled", "installed": [], "failed": [] } },
        { "channel": "steaminstall_install",
          "args": [{ "appId": "1000000", "os": "windows" }], "reply": { "result": { "status": "done" } } },
        { "channel": "steamlib_bridge_installed",
          "args": [{ "appId": "1000000", "installPath": "<HOME>/g" }], "reply": { "rev": 1, "entry": null } },
        { "channel": "steamlib_bridge_failed",
          "args": [{ "appId": "1000000", "op": "clear" }], "reply": { "rev": 1 } },
        { "channel": "steampoll_bridge_finalized",
          "args": [{ "appId": "1000000", "finalized": true }], "reply": null },
        { "channel": "knownfix_report_detected",
          "args": [{ "appId": "1000000", "key": "drm", "op": "add", "detector": "ceg", "enabled": false }],
          "reply": null },
    ]));
    step[0]["notifies"] = json!([{ "title": "Synthetic Game", "body": "Installation Finished" }]);
    let case = case_of(case_value("install-ports", step));
    let home = FakeHome::for_case(&case);
    let scripted = Scripted::new(&case, &home);
    let ctx = build_install_ctx(&scripted, &home);
    assert_eq!(ctx.platform, "darwin");
    assert_eq!(ctx.user_home, home.path());
    let place: PlaceArgs = serde_json::from_value(json!({
        "appId": "1000000", "gameExePath": format!("{}/g/Game.exe", home.text()), "bottleName": "B"
    }))
    .expect("place args");
    let redist: RedistInstallArgs = serde_json::from_value(json!({
        "appId": "1000000", "bottleSettings": { "wineCrossoverBottle": "B" }, "allowLogon": true
    }))
    .expect("redist args");
    // Spelled as the recording's `<HOME>/g` expands: a port call is compared as text.
    let installed = PathBuf::from(format!("{}/g", home.text()));
    let depot_args = json!({ "appId": "1000000", "os": "windows" });
    let finalized = json!({ "appId": "1000000", "finalized": true });
    scripted.begin(&first_step(&case));

    let exe = ctx.steps.resolve_launch_exe("1000000").expect("the exe");
    assert_eq!(home.normalise(&json!(exe)), json!("<HOME>/g/Game.exe"));
    assert_eq!(ctx.steps.place_shim(&place)["status"], json!("placed"));
    assert_eq!(
        ctx.steps.redist(&redist).expect("answered")["status"],
        json!("settled")
    );
    assert_eq!(
        ctx.depot.install(depot_args.clone()).expect("answered"),
        json!({ "result": { "status": "done" } })
    );
    ctx.library
        .bridge_installed("1000000", &installed.to_string_lossy())
        .expect("recorded");
    ctx.library
        .bridge_failed("1000000", false)
        .expect("recorded");
    ctx.poll
        .op("steampoll_bridge_finalized", finalized.clone())
        .expect("recorded");
    // The report is compared on the four members; the recorded `enabled` is the TypeScript's own check.
    ctx.fixes.report_ceg("1000000");
    ctx.notifier.notify(
        Some("Synthetic Game"),
        "notify.install.finished",
        "Installation Finished",
    );
    assert_eq!(
        scripted.notifies(),
        vec![json!({ "title": "Synthetic Game", "body": "Installation Finished" })]
    );
    scripted.finish().expect("every recorded call, in order");

    // A toast the recording does not hold fails the step, naming `notifies`.
    scripted.begin(&first_step(&case));
    ctx.notifier.notify(
        Some("Other"),
        "notify.install.finished",
        "Installation Finished",
    );
    let problems = scripted.finish().expect_err("a different toast fails");
    assert!(
        problems.iter().any(|p| p.starts_with("notifies:")),
        "{problems:?}"
    );

    // A report for another app is a mismatch naming the channel.
    scripted.begin(&first_step(&case));
    let _ = ctx.steps.resolve_launch_exe("1000000");
    let _ = ctx.steps.place_shim(&place);
    let _ = ctx.steps.redist(&redist);
    let _ = ctx.depot.install(depot_args);
    let _ = ctx
        .library
        .bridge_installed("1000000", &installed.to_string_lossy());
    let _ = ctx.library.bridge_failed("1000000", false);
    let _ = ctx.poll.op("steampoll_bridge_finalized", finalized);
    ctx.fixes.report_ceg("2000000");
    let problems = scripted.finish().expect_err("another app fails");
    assert!(
        problems
            .iter()
            .any(|p| p.starts_with("knownfix_report_detected:")),
        "{problems:?}"
    );
}

/// 95.2-05: a `Scripted` over the fresh-install golden builds an `InstallCtx`, answers the title from the case's
/// own toast, and a channel the recording does not hold next fails by name.
#[test]
fn a_scripted_over_the_fresh_install_golden_builds_an_install_context() {
    let (cases, _) = load_family("install_flow").expect("the family loads");
    let case = cases
        .iter()
        .find(|c| c.id.contains("fresh-install"))
        .expect("the fresh-install case");
    let home = FakeHome::for_case(case);
    let scripted = Scripted::new(case, &home);
    let ctx = build_install_ctx(&scripted, &home);
    assert_eq!(
        ctx.library.title("1000000").as_deref(),
        Some("Synthetic Game")
    );
    let step = case.steps().into_iter().next().expect("a step");
    scripted.begin(&step);
    assert_eq!(
        ctx.poll.op("steampoll_not_recorded", json!({})),
        Err("scripted:steampoll_not_recorded:mismatch".to_string())
    );
    let problems = scripted.finish().expect_err("an unrecorded call fails");
    assert!(
        problems
            .iter()
            .any(|p| p.starts_with("steampoll_not_recorded:")),
        "{problems:?}"
    );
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

/// 95.3-05: a [`Scripted`] over the happy update golden builds a maintenance context, and every maintenance port
/// answers from the recording: the update context, the estimate, the `disk_free` pseudo entry and the delta job
/// in recorded order, the cached state from the seed, the default Steam path, the en catalogue and the clock at
/// `BASE_MS + atMs`. A call on a channel the recording does not hold fails the step naming that channel.
#[test]
fn a_scripted_over_the_happy_update_golden_builds_a_maintenance_context() {
    let (cases, _) = load_family("update_flow").expect("the family loads");
    let case = cases
        .iter()
        .find(|c| c.id.contains("happy-delta"))
        .expect("the happy delta case");
    let home = FakeHome::for_case(case);
    let scripted = Scripted::new(case, &home);
    let ctx = build_maintenance_ctx(&scripted, &home);
    let step = case.steps().into_iter().next().expect("a step");

    // The cached state is the seed's, and the default Steam path is the profile's macOS Steam folder.
    let state = ctx
        .library
        .update_state("1000000")
        .expect("the seeded state");
    assert_eq!(state["installedBuild"], json!("100"));
    assert_eq!(state["targetBuild"], json!("200"));
    assert_eq!(ctx.library.update_state("1000001"), None);
    assert_eq!(
        ctx.depot.default_steam_path(),
        format!("{}/Library/Application Support/Steam", home.text())
    );
    // The en catalogue renders the shipped copy, and falls back to the inline default for a missing key.
    assert_eq!(
        ctx.copies.t(
            "gamelib:steam.download.error.notSignedIn",
            "default",
            &Map::new()
        ),
        "You are not signed in to Steam, so this download could not start."
    );
    assert_eq!(
        ctx.copies.t_unescaped(
            "no.such.key",
            "Hello {{x}}",
            &Map::from_iter([("x".to_string(), json!("a & b"))])
        ),
        "Hello a & b"
    );

    // A call on a channel the recording does not hold fails the step naming that channel.
    scripted.begin(&step);
    assert_eq!(ctx.clock.now_ms(), BASE_MS + step.at_ms());
    assert_eq!(
        ctx.library
            .uninstall_observe("1000000", "bridge", &json!({ "steamRoot": "/x" }), false),
        Err("scripted:steamlib_uninstall_observe:mismatch".to_string())
    );
    let problems = scripted
        .finish()
        .expect_err("a call the recording does not hold fails");
    assert!(
        problems
            .iter()
            .any(|p| p.starts_with("steamlib_uninstall_observe:")),
        "{problems:?}"
    );

    // The first four recorded calls, replayed through the ports from the recording's own arguments, answer
    // exactly what the TypeScript saw; the rest of the step was never made, and the step says so.
    scripted.begin(&step);
    let rust = step.rust();
    let args_of = |i: usize| scripted_expand(&home, &rust[i]["args"][0]);
    let reply_of = |i: usize| scripted_expand(&home, &rust[i]["reply"]);
    assert_eq!(
        rust[0]["channel"],
        json!("steaminstall_bridge_update_context")
    );
    assert_eq!(ctx.depot.update_context("1000000"), reply_of(0));
    assert_eq!(rust[1]["channel"], json!("steaminstall_estimate_update"));
    assert_eq!(
        ctx.depot.estimate(args_of(1), &CancelToken::new()),
        reply_of(1)
    );
    assert_eq!(rust[2]["channel"], json!("disk_free"));
    let path = args_of(2)["path"].as_str().expect("a path").to_string();
    assert_eq!(ctx.depot.disk_free_bytes(&path), Some(10_737_418_240.0));
    assert_eq!(rust[3]["channel"], json!("steaminstall_download_depots"));
    assert_eq!(
        ctx.depot.download_depots(args_of(3), &CancelToken::new()),
        reply_of(3)
    );
    let problems = scripted
        .finish()
        .expect_err("the follow-ups were never made");
    // Nothing the Rust made differed from the recording: every problem is a recorded call, frame or toast it
    // never made (the ops that make them are 95.3-07 to 95.3-09).
    assert!(
        problems
            .iter()
            .all(|p| p.ends_with("recorded, but the Rust never made it")
                || p.starts_with("emits: recorded")
                || p.starts_with("bus: recorded")
                || p.starts_with("notifies: recorded")),
        "{problems:?}"
    );
    assert!(
        problems
            .iter()
            .any(|p| p.starts_with("steamlib_update_invalidate:")),
        "{problems:?}"
    );
}

/// A recorded value with `<HOME>` expanded to the profile, as [`Scripted::begin`] expands its own queue.
fn scripted_expand(home: &FakeHome, value: &Value) -> Value {
    home.expand(value)
}
