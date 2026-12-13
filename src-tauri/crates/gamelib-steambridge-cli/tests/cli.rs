use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{json, Value};

/// The built binary, with an empty environment: it reads none.
fn cli() -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_gamelib-steambridge-cli"));
    c.env_clear();
    c
}

/// Runs `op` over `args`, expecting exit 0, and parses what it printed.
fn ok(op: &str, args: Value) -> Value {
    let out = cli().args([op, &args.to_string()]).output().unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "{op}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.stderr.is_empty(), "{op} wrote to stderr");
    serde_json::from_slice(&out.stdout).unwrap()
}

/// Runs `op` over `args`, expecting the bad-args refusal: exit 2, one fixed word, no stdout.
fn refused(op: &str, args: Value) {
    let out = cli().args([op, &args.to_string()]).output().unwrap();
    assert_eq!(out.status.code(), Some(2), "{op} {args}");
    assert!(out.stdout.is_empty());
    assert_eq!(
        String::from_utf8_lossy(&out.stderr).trim(),
        format!("{op}:bad-args")
    );
}

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn write(path: &Path, bytes: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

/// A bottle with one game folder: `<tmp>/bottle/drive_c/game`.
fn game() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let bottle = tmp.path().join("bottle");
    let root = bottle.join("drive_c").join("game");
    fs::create_dir_all(&root).unwrap();
    (tmp, bottle, root)
}

#[test]
fn list_prints_the_ops_sorted() {
    let out = cli().arg("--list").output().unwrap();
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        r#"["coverage_evaluate","drm_evidence","effective_arch","importer_pes","interface_versions","managed_partition","managed_scan","runtime_dlls","runtime_lookup","shim_exports","unreal_layout","verdict_parse","walk_root"]"#
    );
}

#[test]
fn verdict_parse_prints_a_valid_record_as_rust_reads_it() {
    let arg = serde_json::json!({
        "record": {
            "steamApi": "x64",
            "somethingNew": 1,
            "launchTarget": { "executable": "Bin\\g.exe", "installdir": "Game" }
        }
    })
    .to_string();
    let out = cli().args(["verdict_parse", &arg]).output().unwrap();
    assert_eq!(out.status.code(), Some(0));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["steamApi"], "x64");
    assert_eq!(v["launchTarget"]["executable"], "Bin\\g.exe");
    // An unknown member is dropped, not refused (zod's non-strict object).
    assert!(v.get("somethingNew").is_none());
}

#[test]
fn verdict_parse_prints_null_for_a_record_that_fails_the_shape() {
    for record in [
        serde_json::json!({ "steamApi": "arm" }),
        serde_json::json!({ "userRoute": null }),
        serde_json::json!({ "launchTarget": { "executable": "", "installdir": "x" } }),
        serde_json::json!([]),
        serde_json::json!(null),
    ] {
        let arg = serde_json::json!({ "record": record }).to_string();
        let out = cli().args(["verdict_parse", &arg]).output().unwrap();
        assert_eq!(out.status.code(), Some(0), "{record}");
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "null");
    }
}

#[test]
fn coverage_evaluate_answers_what_the_golden_recorded() {
    // `coverage--eval-unserved-required-version`: a bare accessor at a version the shim does not serve.
    let answer = ok(
        "coverage_evaluate",
        json!({
            "arch": "x86",
            "symbols": ["SteamUser"],
            "pool": { "dllVersions": ["SteamUser099"] },
        }),
    );
    assert_eq!(answer["required"], json!([["SteamUser", "SteamUser099"]]));
    assert_eq!(answer["problems"], json!([]));
    assert_eq!(answer["missingSymbols"], json!(["SteamUser099"]));
    assert_eq!(answer["stubbedInterfaces"], json!([]));
}

#[test]
fn coverage_evaluate_names_a_problem_and_never_appends_it_unasked() {
    let answer = ok(
        "coverage_evaluate",
        json!({ "arch": "x64", "symbols": ["SteamUser"], "pool": {} }),
    );
    assert_eq!(answer["problems"], json!(["SteamUser@unknown-version"]));
    assert_eq!(answer["required"], json!([]));
    assert_eq!(answer["missingSymbols"], json!([]));
    // A caller's own problems are appended verbatim, after the rest.
    let answer = ok(
        "coverage_evaluate",
        json!({
            "arch": "x64",
            "symbols": ["SteamAPI_Init"],
            "pool": {},
            "versionProblems": ["SteamApps@unknown-version"],
        }),
    );
    assert_eq!(
        answer["missingSymbols"],
        json!(["SteamApps@unknown-version"])
    );
}

#[test]
fn coverage_evaluate_lets_managed_versions_alone_form_the_pool() {
    let answer = ok(
        "coverage_evaluate",
        json!({
            "arch": "x86",
            "symbols": ["SteamUser"],
            "pool": {
                "managedVersions": ["SteamUser099"],
                "dllVersions": ["SteamUser016"],
            },
        }),
    );
    assert_eq!(answer["required"], json!([["SteamUser", "SteamUser099"]]));
}

#[test]
fn the_pure_questions_answer_from_the_shim_tables() {
    let answer = ok(
        "shim_exports",
        json!({ "arch": "x86", "symbols": ["SteamAPI_Init", "SteamAPI_NoSuchExport"] }),
    );
    assert_eq!(answer["exported"], json!(["SteamAPI_Init"]));
    assert!(answer["count"].as_u64().unwrap() > 0);
    assert!(
        ok("shim_exports", json!({ "arch": "x64" }))["count"]
            .as_u64()
            .unwrap()
            > 0
    );

    assert_eq!(
        ok(
            "runtime_lookup",
            json!({ "symbols": ["SteamInternal_CreateInterface"] })
        )["runtimeLookup"],
        json!(true)
    );
    assert_eq!(
        ok("runtime_lookup", json!({ "symbols": ["SteamUser"] }))["runtimeLookup"],
        json!(false)
    );

    // A lifecycle name is required; a flat method of a family the shim does not serve is counted, not required.
    let answer = ok(
        "managed_partition",
        json!({
            "names": ["SteamAPI_Init", "SteamAPI_ISteamNoSuchFamily_Method", "SteamAPI_Init"],
            "arch": "x64",
        }),
    );
    assert_eq!(answer["required"], json!(["SteamAPI_Init"]));
    assert_eq!(answer["unservedFamilyCount"], json!(1));
}

#[test]
fn walk_root_prefers_the_contained_install_root_and_falls_back_to_the_exe_folder() {
    let (_tmp, bottle, root) = game();
    let exe = root.join("bin").join("Game.exe");
    let inside = ok(
        "walk_root",
        json!({ "bottleDir": text(&bottle), "exePath": text(&exe), "installPath": text(&root) }),
    );
    assert_eq!(inside["root"], json!(text(&root)));
    // An install root outside the bottle, or an empty one, is not trusted.
    for install in [json!("/elsewhere/game"), json!("")] {
        let answer = ok(
            "walk_root",
            json!({ "bottleDir": text(&bottle), "exePath": text(&exe), "installPath": install }),
        );
        assert_eq!(answer["root"], json!(text(&root.join("bin"))));
    }
    let answer = ok(
        "walk_root",
        json!({ "bottleDir": text(&bottle), "exePath": text(&exe) }),
    );
    assert_eq!(answer["root"], json!(text(&root.join("bin"))));
}

#[test]
fn runtime_dlls_finds_the_game_dll_and_flags_a_gamelib_shim() {
    let (_tmp, _bottle, root) = game();
    write(&root.join("steam_api64.dll"), b"MZ original");
    write(
        &root.join("sub").join("Steam_API.dll"),
        b"MZ GameLibSteamBridgeShim/2",
    );
    write(&root.join("steam_api64.dll.gamelib-orig"), b"MZ backup");
    let answer = ok("runtime_dlls", json!({ "root": text(&root) }));
    let dlls = answer["dlls"].as_array().unwrap();
    assert_eq!(dlls.len(), 2, "{answer}");
    let by_name = |name: &str| dlls.iter().find(|d| d["name"] == name).unwrap();
    assert_eq!(by_name("steam_api64.dll")["isGamelibShim"], json!(false));
    assert_eq!(by_name("steam_api.dll")["isGamelibShim"], json!(true));
    // An extra root gets the same walk and its result is de-duplicated.
    let extra = root.join("sub");
    let answer = ok(
        "runtime_dlls",
        json!({ "root": text(&root), "extraRoots": [text(&extra)] }),
    );
    assert_eq!(answer["dlls"].as_array().unwrap().len(), 2);
}

#[test]
fn unreal_layout_is_null_without_an_engine_folder_and_names_the_shipping_exes() {
    let (_tmp, bottle, root) = game();
    let arg = json!({ "bottleDir": text(&bottle), "dir": text(&root) }).to_string();
    let none = cli().args(["unreal_layout", &arg]).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&none.stdout).trim(), "null");

    let steamworks = root
        .join("Engine")
        .join("Binaries")
        .join("ThirdParty")
        .join("Steamworks");
    fs::create_dir_all(&steamworks).unwrap();
    let shipping = root
        .join("Proj")
        .join("Binaries")
        .join("Win64")
        .join("Proj-Win64-Shipping.exe");
    write(&shipping, b"MZ");
    let answer = ok(
        "unreal_layout",
        json!({ "bottleDir": text(&bottle), "dir": text(&root) }),
    );
    assert_eq!(answer["steamworksDir"], json!(text(&steamworks)));
    assert_eq!(answer["shippingExes"], json!([text(&shipping)]));
}

#[test]
fn effective_arch_reads_nothing_from_a_non_pe_or_a_missing_file() {
    let (_tmp, _bottle, root) = game();
    let exe = root.join("Game.exe");
    write(&exe, b"not a PE at all");
    assert_eq!(
        ok("effective_arch", json!({ "path": text(&exe) })),
        json!({ "arch": null })
    );
    let missing = root.join("absent.exe");
    assert_eq!(
        ok("effective_arch", json!({ "path": text(&missing) })),
        json!({ "arch": null })
    );
}

#[test]
fn interface_versions_reads_ascii_and_managed_utf16_and_degrades_to_none() {
    let (_tmp, _bottle, root) = game();
    let native = root.join("steam_api.dll");
    write(&native, b"MZ\0\0 SteamUser023\0 SteamFriends017\0");
    let answer = ok("interface_versions", json!({ "path": text(&native) }));
    assert_eq!(
        answer["versions"],
        json!(["SteamFriends017", "SteamUser023"])
    );

    let managed = root.join("Assembly-CSharp.dll");
    let utf16: Vec<u8> = "SteamUser023"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    write(&managed, &utf16);
    let answer = ok(
        "interface_versions",
        json!({ "path": text(&managed), "managed": true }),
    );
    assert_eq!(answer["versions"], json!(["SteamUser023"]));

    let answer = ok(
        "interface_versions",
        json!({ "path": text(&root.join("absent.dll")) }),
    );
    assert_eq!(answer["versions"], json!([]));
}

#[test]
fn managed_scan_tells_mono_il2cpp_and_none_apart() {
    let (_tmp, bottle, root) = game();
    let exe = root.join("Game.exe");
    let scan = |arch: &str| {
        ok(
            "managed_scan",
            json!({ "bottleDir": text(&bottle), "exePath": text(&exe), "arch": arch }),
        )
    };
    assert_eq!(scan("x64"), json!({ "kind": "none", "warnings": [] }));

    write(&root.join("GameAssembly.dll"), b"MZ");
    assert_eq!(
        scan("x64"),
        json!({ "kind": "il2cpp", "reason": "il2cpp: not scanned", "warnings": [] })
    );

    write(
        &root.join("Game_Data").join("Managed").join("Broken.dll"),
        b"garbage",
    );
    let mono = scan("x86");
    assert_eq!(mono["kind"], json!("mono"));
    assert_eq!(mono["assemblies"], json!(0));
    assert_eq!(mono["unparsed"], json!(1));
    assert_eq!(mono["symbols"], json!([]));
    assert_eq!(mono["versionStrings"], json!([]));
    assert_eq!(mono["warnings"], json!([]));
}

#[test]
fn importer_pes_scans_in_process_and_reports_a_cap_as_a_fixed_word() {
    let (_tmp, _bottle, root) = game();
    let exe = root.join("Game.exe");
    write(&exe, b"MZ not a real PE");
    write(&root.join("Engine.dll"), b"MZ not a real PE either");
    let answer = ok(
        "importer_pes",
        json!({ "root": text(&root), "excludePath": text(&exe), "appId": "480" }),
    );
    // Neither file imports steam_api, so nothing is found and nothing is capped.
    assert_eq!(answer, json!({ "importers": [], "warnings": [] }));

    // 513 candidates: the 513th raises the cap once, as the reason word and never as the message (a path).
    for n in 0..513 {
        write(&root.join("many").join(format!("f{n:03}.dll")), b"MZ");
    }
    let answer = ok(
        "importer_pes",
        json!({ "root": text(&root), "excludePath": text(&exe), "appId": "480" }),
    );
    assert_eq!(answer["warnings"], json!(["importer-pe-cap"]));
    assert!(!answer.to_string().contains(&text(&root)));
}

#[test]
fn every_op_refuses_an_unknown_member_a_missing_one_and_a_wrong_type() {
    for (op, good) in [
        (
            "coverage_evaluate",
            json!({ "arch": "x86", "symbols": [], "pool": {} }),
        ),
        (
            "drm_evidence",
            json!({ "appId": "1", "files": [{ "path": "/x", "mtimeMs": 1, "size": 0 }] }),
        ),
        ("effective_arch", json!({ "path": "/x" })),
        (
            "importer_pes",
            json!({ "root": "/x", "excludePath": "/y", "appId": "1" }),
        ),
        ("interface_versions", json!({ "path": "/x" })),
        ("managed_partition", json!({ "names": [], "arch": "x86" })),
        (
            "managed_scan",
            json!({ "bottleDir": "/b", "exePath": "/b/g.exe", "arch": "x86" }),
        ),
        ("runtime_dlls", json!({ "root": "/x" })),
        ("runtime_lookup", json!({ "symbols": [] })),
        ("shim_exports", json!({ "arch": "x86" })),
        ("unreal_layout", json!({ "bottleDir": "/b", "dir": "/b/g" })),
        (
            "walk_root",
            json!({ "bottleDir": "/b", "exePath": "/b/g.exe" }),
        ),
    ] {
        let mut extra = good.clone();
        extra["somethingNew"] = json!(1);
        refused(op, extra);
        refused(op, json!({}));
        // Every member of a good argument, one at a time, replaced by a number.
        for key in good.as_object().unwrap().keys() {
            let mut wrong = good.clone();
            wrong[key] = json!(7);
            refused(op, wrong);
        }
    }
    // A bad arch word is refused, not defaulted.
    refused("shim_exports", json!({ "arch": "arm" }));
    refused("managed_partition", json!({ "names": [], "arch": "X86" }));
    // An empty path is refused.
    refused("effective_arch", json!({ "path": "" }));
}

#[test]
fn bad_args_exit_2_with_one_fixed_word_and_no_stdout() {
    for arg in ["{}", r#"{"record":{},"extra":1}"#, "[]", r#""x""#] {
        let out = cli().args(["verdict_parse", arg]).output().unwrap();
        assert_eq!(out.status.code(), Some(2), "{arg}");
        assert!(out.stdout.is_empty());
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(err.trim(), "verdict_parse:bad-args");
    }
    let out = cli().args(["nope", "{}"]).output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(
        String::from_utf8_lossy(&out.stderr).trim(),
        "nope:unknown-op"
    );
}

#[test]
fn a_refusal_never_prints_the_path_it_was_given() {
    let arg = json!({ "path": "/secret/home/dir", "extra": 1 }).to_string();
    let out = cli().args(["effective_arch", &arg]).output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(!String::from_utf8_lossy(&out.stderr).contains("secret"));
}

#[test]
fn usage_errors_exit_64() {
    assert_eq!(cli().output().unwrap().status.code(), Some(64));
    let out = cli().args(["verdict_parse", "not json"]).output().unwrap();
    assert_eq!(out.status.code(), Some(64));
    assert_eq!(
        cli().arg("--bogus").output().unwrap().status.code(),
        Some(64)
    );
}

// ---------------------------------------------------------------------------------------------
// drm_evidence (97.1-02)
// ---------------------------------------------------------------------------------------------

const LOG_HEADER: &str = "(12:00:00) [INFO]:    [Steam]:        ";
const ANCHOR: &str = "[bridge-drm] appId=219990 mode=steamclient-layer crossover=26.3.0.39832 client=1761084000 trace=/g/a b/219990-1.log";

fn relog(tail: &str) -> String {
    format!("{LOG_HEADER}bridge drm [219990]: [drm-trace] appId=219990 {tail}")
}

/// One census file as the op names it: the path, an mtime and the size on disk.
fn named(path: &Path, mtime_ms: u64) -> Value {
    let size = fs::metadata(path).unwrap().len();
    json!({ "path": text(path), "mtimeMs": mtime_ms, "size": size })
}

/// Two logs: the older holds the launch anchor and a game create-interface, the newer a game call and a helper line.
fn two_logs() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let older = tmp.path().join("gamelib.log.1");
    let newer = tmp.path().join("gamelib.log");
    let old_text = [
        format!("{LOG_HEADER}{ANCHOR}"),
        relog("pid=200 role=game event=create-interface iface=SteamClient021"),
    ]
    .join("\n");
    let new_text = [
        relog("pid=200 role=game event=call name=ISteamUser_SteamUser023_GetSteamID"),
        relog("pid=100 role=helper event=create-interface iface=SteamClient021"),
    ]
    .join("\n");
    write(&older, old_text.as_bytes());
    write(&newer, new_text.as_bytes());
    (tmp, older, newer)
}

#[test]
fn drm_evidence_answers_the_segment_and_the_evidence_over_the_named_files() {
    let (_tmp, older, newer) = two_logs();
    let files = json!([named(&newer, 20), named(&older, 10)]);
    let answer = ok("drm_evidence", json!({ "appId": "219990", "files": files }));
    // The anchor is in the second file as named (index 1), on its first line; the newer file is appended.
    assert_eq!(answer["segment"], json!({ "fileIndex": 1, "lineIndex": 0 }));
    let evidence = &answer["evidence"];
    assert_eq!(evidence["anchored"], true);
    assert_eq!(evidence["gameInterfaces"], json!(["SteamClient021"]));
    assert_eq!(
        evidence["gameCalls"],
        json!(["ISteamUser_SteamUser023_GetSteamID"])
    );
    assert_eq!(evidence["helperEvents"], 1);
    assert_eq!(evidence["pidConflict"], false);
    assert_eq!(
        answer["legacyP2p"],
        json!({ "request": false, "accepted": false, "send": false, "read": false, "complete": false })
    );
}

#[test]
fn drm_evidence_from_a_segment_reads_the_evidence_starting_there() {
    let (_tmp, older, newer) = two_logs();
    let files = json!([named(&newer, 20), named(&older, 10)]);
    // Starting at the newer file alone (no anchor in its text): nothing is anchored.
    let answer = ok(
        "drm_evidence",
        json!({ "appId": "219990", "files": files, "from": { "fileIndex": 0, "lineIndex": 0 } }),
    );
    assert_eq!(answer["segment"], json!({ "fileIndex": 0, "lineIndex": 0 }));
    assert_eq!(answer["evidence"]["anchored"], false);
    // Starting at the anchor is what the locator answers.
    let at_anchor = ok(
        "drm_evidence",
        json!({ "appId": "219990", "files": files, "from": { "fileIndex": 1, "lineIndex": 0 } }),
    );
    let located = ok("drm_evidence", json!({ "appId": "219990", "files": files }));
    assert_eq!(at_anchor, located);
}

#[test]
fn drm_evidence_without_an_anchor_is_an_empty_answer() {
    let (_tmp, older, newer) = two_logs();
    let files = json!([named(&newer, 20), named(&older, 10)]);
    let answer = ok("drm_evidence", json!({ "appId": "1", "files": files }));
    assert_eq!(answer["segment"], Value::Null);
    assert_eq!(answer["evidence"]["anchored"], false);
    assert_eq!(answer["evidence"]["gameCalls"], json!([]));
    let none = ok("drm_evidence", json!({ "appId": "219990", "files": [] }));
    assert_eq!(none["segment"], Value::Null);
}

#[test]
fn drm_evidence_reads_the_tail_ending_at_the_size_named() {
    let tmp = tempfile::tempdir().unwrap();
    let log = tmp.path().join("gamelib.log");
    let body = format!(
        "{LOG_HEADER}{ANCHOR}\n{}\n{}\n",
        relog("pid=200 role=game event=create-interface iface=SteamClient021"),
        relog("pid=200 role=game event=call name=after_the_observed_size")
    );
    write(&log, body.as_bytes());
    // The census observed the file up to the end of the create-interface line: the call line is not read.
    let observed = body.find("after_the_observed_size").unwrap();
    let observed = body[..observed].rfind('\n').unwrap() as u64;
    let files = json!([{ "path": text(&log), "mtimeMs": 1, "size": observed }]);
    let answer = ok("drm_evidence", json!({ "appId": "219990", "files": files }));
    assert_eq!(answer["evidence"]["gameCalls"], json!([]));
    assert_eq!(
        answer["evidence"]["gameInterfaces"],
        json!(["SteamClient021"])
    );
    // A file now shorter than the size named contributes no text.
    let longer = json!([{ "path": text(&log), "mtimeMs": 1, "size": body.len() as u64 + 1 }]);
    let answer = ok(
        "drm_evidence",
        json!({ "appId": "219990", "files": longer }),
    );
    assert_eq!(answer["segment"], Value::Null);
}

#[test]
fn drm_evidence_refuses_a_bad_argument_with_the_fixed_word() {
    let (_tmp, older, _newer) = two_logs();
    let file = named(&older, 10);
    // A non-digit, empty or over-long appId.
    for app_id in ["", "abc", "21999x", "12345678901"] {
        refused(
            "drm_evidence",
            json!({ "appId": app_id, "files": [file.clone()] }),
        );
    }
    // A relative path.
    refused(
        "drm_evidence",
        json!({ "appId": "1", "files": [{ "path": "gamelib.log", "mtimeMs": 1, "size": 0 }] }),
    );
    refused(
        "drm_evidence",
        json!({ "appId": "1", "files": [{ "path": "", "mtimeMs": 1, "size": 0 }] }),
    );
    // More than 12 files.
    let many: Vec<Value> = (0..13).map(|_| file.clone()).collect();
    refused("drm_evidence", json!({ "appId": "1", "files": many }));
    let twelve: Vec<Value> = (0..12).map(|_| file.clone()).collect();
    ok("drm_evidence", json!({ "appId": "1", "files": twelve }));
    // An unknown member of a file, a missing one, a wrong type, a negative size.
    refused(
        "drm_evidence",
        json!({ "appId": "1", "files": [{ "path": "/x", "mtimeMs": 1, "size": 0, "name": "x" }] }),
    );
    refused(
        "drm_evidence",
        json!({ "appId": "1", "files": [{ "path": "/x", "mtimeMs": 1 }] }),
    );
    refused(
        "drm_evidence",
        json!({ "appId": "1", "files": [{ "path": "/x", "mtimeMs": "1", "size": 0 }] }),
    );
    refused(
        "drm_evidence",
        json!({ "appId": "1", "files": [{ "path": "/x", "mtimeMs": 1, "size": -1 }] }),
    );
    refused("drm_evidence", json!({ "appId": "1", "files": ["/x"] }));
    // A `from` past the files, with an unknown member, or of the wrong type.
    for from in [
        json!({ "fileIndex": 1, "lineIndex": 0 }),
        json!({ "fileIndex": 0, "lineIndex": 0, "x": 1 }),
        json!({ "fileIndex": 0 }),
        json!({ "fileIndex": -1, "lineIndex": 0 }),
        json!(3),
    ] {
        refused(
            "drm_evidence",
            json!({ "appId": "1", "files": [file.clone()], "from": from }),
        );
    }
}

#[cfg(unix)]
#[test]
fn drm_evidence_never_follows_a_link_and_reads_no_directory() {
    let (tmp, older, newer) = two_logs();
    let link = tmp.path().join("gamelib.log.2");
    std::os::unix::fs::symlink(&older, &link).unwrap();
    let dir = tmp.path().join("gamelib.log.3");
    fs::create_dir(&dir).unwrap();
    let size = fs::metadata(&older).unwrap().len();
    // The link points at the log that holds the anchor; the op must not read through it.
    let files = json!([
        { "path": text(&link), "mtimeMs": 30, "size": size },
        { "path": text(&dir), "mtimeMs": 25, "size": 0 },
        named(&newer, 20),
    ]);
    let answer = ok("drm_evidence", json!({ "appId": "219990", "files": files }));
    assert_eq!(answer["segment"], Value::Null, "{answer}");
    // And it never printed a path.
    assert!(!answer.to_string().contains(&text(tmp.path())));
}

#[test]
fn drm_evidence_writes_nothing() {
    let (tmp, older, newer) = two_logs();
    let before: Vec<(PathBuf, Vec<u8>)> = [&older, &newer]
        .iter()
        .map(|p| ((*p).clone(), fs::read(p).unwrap()))
        .collect();
    let files = json!([named(&newer, 20), named(&older, 10)]);
    ok("drm_evidence", json!({ "appId": "219990", "files": files }));
    for (path, bytes) in before {
        assert_eq!(fs::read(&path).unwrap(), bytes);
    }
    assert_eq!(
        fs::read_dir(tmp.path()).unwrap().count(),
        2,
        "no file was created beside the logs"
    );
}
