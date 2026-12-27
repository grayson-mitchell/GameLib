//! The Rust replay of `golden/wine_flags` (91.1-06): `getWineFlags`, `getWineFlagsArray`, `getUmuPath` and
//! `isUmuSupported` (with and without the installed check) recorded from the TypeScript for every wine
//! type, wrapper, quoted bin and umu state on mac, linux and windows.
//!
//! A count floor lives here next to the replay (equal to the MANIFEST's), so editing the JSON alone cannot
//! lower the bar, and an empty list fails.
//!
//! The Rust answer equals the TS on every recorded case but the two `deltas.json` names (quick 261227-k0y,
//! `disable-umu-setting-ignored`): the recorded `disableUMU: true` is ignored, so each of them is held to the
//! answers of its sibling recording without the setting (`DISABLE_UMU_CASES`). Their inputs are as recorded.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gamelib_core::clock::SystemClock;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform};
use gamelib_launch::builders::wine_flags::{get_wine_flags, get_wine_flags_array};
use gamelib_store::host::StoreHost;
use gamelib_testutil::FakeHome;
use gamelib_wine::ctx::WineCtx;
use gamelib_wine::wine_cmd::command::{umu_path, umu_supported, umu_supported_unchecked};
use gamelib_wine::wine_cmd::env::{EnvSnapshot, GameSettingsView};
use gamelib_wine::wine_cmd::WineHost;
use serde_json::{json, Map, Value};

/// `golden/wine_flags` holds 28 cases, the MANIFEST floor; a later edit may raise this, never lower it.
const CASE_FLOOR: usize = 28;

/// The wine types `WineKind` has; the golden's `oracle-unknown` is the TS `default:` branch.
const KNOWN_TYPES: [&str; 4] = ["wine", "toolkit", "proton", "crossover"];

/// The delta id of `golden/wine_flags/deltas.json` (quick 261227-k0y).
const DISABLE_UMU_DELTA: &str = "disable-umu-setting-ignored";

/// The recorded `disableUMU: true` cases, each with the sibling recording it is held to: the same input but for
/// the setting.
const DISABLE_UMU_CASES: [(&str, &str); 2] = [
    (
        "wine-flags--linux--proton-disable-umu",
        "wine-flags--linux--proton-umu-on-path",
    ),
    (
        "wine-flags--linux--proton-disable-umu-with-wrapper",
        "wine-flags--linux--proton-umu-default-runtime-with-wrapper",
    ),
];

/// The recorded answers of a case: everything the replay compares.
const ANSWERS: [&str; 5] = [
    "flags",
    "flagsArray",
    "umuPath",
    "umuSupported",
    "umuSupportedNoCheck",
];

/// The recording whose answers the case `name` is held to: its own, or for a `DISABLE_UMU_CASES` entry its
/// sibling's, after checking that the two inputs differ in the setting alone and the answers do differ.
fn expected_of<'a>(name: &str, case: &'a Value, all: &'a [(String, Value)]) -> &'a Value {
    let Some((_, sibling_name)) = DISABLE_UMU_CASES.iter().find(|(id, _)| *id == name) else {
        return case;
    };
    let (_, sibling) = all
        .iter()
        .find(|(file, _)| file.trim_end_matches(".json") == *sibling_name)
        .unwrap_or_else(|| panic!("{sibling_name} is not recorded"));
    let without_setting = |value: &Value| {
        let mut input = value["input"].clone();
        input.as_object_mut().expect("input").remove("disableUMU");
        input
    };
    assert_eq!(case["input"]["disableUMU"], json!(true), "{name}");
    assert_ne!(
        sibling["input"]["disableUMU"],
        json!(true),
        "{sibling_name}"
    );
    assert_eq!(without_setting(case), without_setting(sibling), "{name}");
    assert_eq!(case["platform"], sibling["platform"], "{name}");
    assert!(
        ANSWERS.iter().any(|key| case[*key] != sibling[*key]),
        "{name}: the delta changes nothing"
    );
    sibling
}

fn golden_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/golden/wine_flags")
}

fn platform_of(name: &str) -> Platform {
    match name {
        "linux" => Platform::Linux,
        "mac" => Platform::Mac,
        "windows" => Platform::Windows,
        other => panic!("unknown platform {other}"),
    }
}

/// Every case file, by name. Fails below the floor, so a shrunken or empty directory cannot pass.
fn cases() -> Vec<(String, Value)> {
    let mut names: Vec<String> = std::fs::read_dir(golden_dir())
        .expect("golden/wine_flags is readable")
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("wine-flags--") && n.ends_with(".json"))
        .collect();
    names.sort();
    assert!(
        names.len() >= CASE_FLOOR,
        "golden/wine_flags: scanned {}, below the floor of {CASE_FLOOR}",
        names.len()
    );
    names
        .into_iter()
        .map(|n| {
            let bytes = std::fs::read(golden_dir().join(&n)).unwrap();
            let v: Value = serde_json::from_slice(&bytes).unwrap_or_else(|e| panic!("{n}: {e}"));
            (n, v)
        })
        .collect()
}

/// One case's world: a fake HOME holding the tools folder, the directory `umu-run` may sit in, and the
/// platform injected through the engine context.
struct Rig {
    _home: FakeHome,
    tools: PathBuf,
    umu_bin: PathBuf,
    ctx: WineCtx,
    host: WineHost,
}

impl Rig {
    fn new(platform: Platform, umu_on_path: bool, default_umu_exists: bool) -> Rig {
        let home = FakeHome::new("wine-flags-");
        let root = home.root().to_path_buf();
        let app_folder = root.join(".config").join("GameLib");
        let tools = app_folder.join("tools");
        let umu_bin = root.join("umu-bin");
        std::fs::create_dir_all(&umu_bin).unwrap();
        let engine = Arc::new(EngineCtx::new(
            Arc::new(StoreHost::new()),
            Arc::new(SystemClock),
            platform,
            EnginePaths {
                tools_path: tools.clone(),
                user_data: app_folder.clone(),
                app_folder,
                user_home: root.clone(),
                temp: root.join("tmp"),
            },
            Shutdown::new(),
        ));
        let ctx = WineCtx::new(engine, tools.join("runtimes"));
        if default_umu_exists {
            let default = tools.join("runtimes").join("umu").join("umu_run.py");
            std::fs::create_dir_all(default.parent().unwrap()).unwrap();
            std::fs::write(&default, "").unwrap();
        }
        if umu_on_path {
            let bin = umu_bin.join("umu-run");
            std::fs::write(&bin, "#!/bin/sh\n").unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
            }
        }
        // The PATH is the directory above and nothing else, so the host's own umu-run is never found.
        let host = WineHost {
            env: EnvSnapshot::from_pairs([("PATH", umu_bin.to_string_lossy().into_owned())]),
            ..WineHost::default()
        };
        Rig {
            _home: home,
            tools,
            umu_bin,
            ctx,
            host,
        }
    }

    /// The golden's placeholders, resolved to this run's paths.
    fn fill(&self, text: &str) -> String {
        text.replace("<UMU_BIN>", &self.umu_bin.to_string_lossy())
            .replace("<TOOLS>", &self.tools.to_string_lossy())
    }

    /// `fill` over every string of a JSON value, so a Windows path's backslashes are never spliced into JSON
    /// text (where `\U` is an invalid escape).
    fn fill_value(&self, value: &Value) -> Value {
        match value {
            Value::String(text) => Value::String(self.fill(text)),
            Value::Array(items) => Value::Array(items.iter().map(|v| self.fill_value(v)).collect()),
            Value::Object(map) => Value::Object(
                map.iter()
                    .map(|(k, v)| (k.clone(), self.fill_value(v)))
                    .collect(),
            ),
            other => other.clone(),
        }
    }
}

/// Every string of a JSON value with `\` read as `/`. The golden spells a path with `/` after its placeholder
/// (`<TOOLS>/runtimes/umu/umu_run.py`) while Windows joins with `\`, so the two sides are compared with one
/// separator. Mixed separators name the same path on Windows.
fn slashed(value: &Value) -> Value {
    match value {
        Value::String(text) => Value::String(text.replace('\\', "/")),
        Value::Array(items) => Value::Array(items.iter().map(slashed).collect()),
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(k, v)| (k.replace('\\', "/"), slashed(v)))
                .collect(),
        ),
        other => other.clone(),
    }
}

fn settings_of(input: &Value) -> GameSettingsView {
    let mut settings = Map::new();
    settings.insert("wineVersion".into(), input["wineVersion"].clone());
    if let Some(disable) = input["disableUMU"].as_bool() {
        settings.insert("disableUMU".into(), json!(disable));
    }
    serde_json::from_value(Value::Object(settings)).expect("settings decode")
}

#[test]
fn every_wine_flags_golden_matches_the_ts() {
    let mut failures: Vec<String> = Vec::new();
    let mut unknown_types = 0;
    let mut deltas_used = 0;
    let all = cases();
    for (file, case) in &all {
        let name = file.trim_end_matches(".json");
        let platform = platform_of(case["platform"].as_str().expect("platform"));
        let input = &case["input"];
        let rig = Rig::new(
            platform,
            input["umuOnPath"].as_bool().expect("umuOnPath"),
            input["defaultUmuExists"]
                .as_bool()
                .expect("defaultUmuExists"),
        );
        // The TS `default:` branch answers no flags for a wine type it does not know. `WineKind` has four
        // variants, so the settings of such a case do not decode and no call reaches `get_wine_flags`: the
        // unknown type is refused one step earlier. What the TS recorded for it is still checked to be the
        // empty answer, and only the `--unknown-type` cases may take this path.
        if !KNOWN_TYPES.contains(&input["wineVersion"]["type"].as_str().expect("type")) {
            if !name.ends_with("--unknown-type") {
                failures.push(format!("{name}: a type the port does not know"));
            }
            if serde_json::from_value::<GameSettingsView>(
                json!({ "wineVersion": input["wineVersion"] }),
            )
            .is_ok()
            {
                failures.push(format!("{name}: an unknown wine type decoded"));
            }
            if case["flags"] != json!({})
                || case["flagsArray"] != json!([])
                || case["umuSupported"] != json!(false)
                || case["umuSupportedNoCheck"] != json!(false)
            {
                failures.push(format!(
                    "{name}: the TS answer for an unknown type is not empty"
                ));
            }
            unknown_types += 1;
            continue;
        }
        let settings = settings_of(input);
        let wrapper = input["wrapper"].as_str().expect("wrapper");
        let want = expected_of(name, case, &all);
        deltas_used += usize::from(want != case);

        let flags = get_wine_flags(&rig.ctx, &settings, &rig.host, wrapper)
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        let mut got_flags = Map::new();
        for (flag, value) in &flags.0 {
            got_flags.insert(
                (*flag).to_string(),
                value.as_ref().map_or(json!(true), |v| json!(v)),
            );
        }
        let expected_flags = rig.fill_value(&want["flags"]);
        if slashed(&Value::Object(got_flags)) != slashed(&expected_flags) {
            failures.push(format!("{name}: flags {:?} != {expected_flags}", flags.0));
        }

        let array = get_wine_flags_array(&rig.ctx, &settings, &rig.host, wrapper).unwrap();
        let expected_array = rig.fill_value(&want["flagsArray"]);
        if slashed(&json!(array)) != slashed(&expected_array) {
            failures.push(format!("{name}: flagsArray {array:?} != {expected_array}"));
        }

        let path = umu_path(&rig.ctx, &rig.host);
        let expected_path = rig.fill(want["umuPath"].as_str().expect("umuPath"));
        if path.to_string_lossy().replace('\\', "/") != expected_path.replace('\\', "/") {
            failures.push(format!("{name}: umuPath {path:?} != {expected_path}"));
        }
        let supported = umu_supported(&rig.ctx, &settings, &rig.host);
        if supported != want["umuSupported"].as_bool().expect("umuSupported") {
            failures.push(format!("{name}: umuSupported {supported}"));
        }
        let unchecked = umu_supported_unchecked(&rig.ctx, &settings);
        if unchecked
            != want["umuSupportedNoCheck"]
                .as_bool()
                .expect("umuSupportedNoCheck")
        {
            failures.push(format!("{name}: umuSupportedNoCheck {unchecked}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_eq!(unknown_types, 3, "one unknown-type case per platform");
    assert_eq!(deltas_used, DISABLE_UMU_CASES.len(), "{DISABLE_UMU_DELTA}");
}

/// The floor guard itself: the case list is non-empty and covers all three platforms and every branch the
/// plan names, so the replay above cannot pass by iterating a thin set.
#[test]
fn the_case_list_is_not_vacuous() {
    let cases = cases();
    for platform in ["mac", "linux", "windows"] {
        assert!(
            cases.iter().any(|(_, c)| c["platform"] == platform),
            "no {platform} case"
        );
    }
    for kind in ["wine", "toolkit", "proton", "crossover", "oracle-unknown"] {
        assert!(
            cases
                .iter()
                .any(|(_, c)| c["input"]["wineVersion"]["type"] == kind),
            "no {kind} case"
        );
    }
    let text = std::fs::read_to_string(golden_dir().join("deltas.json")).unwrap();
    let deltas: Value = serde_json::from_str(&text).unwrap();
    let deltas = deltas.as_object().expect("deltas.json is an object");
    assert_eq!(
        deltas.keys().map(String::as_str).collect::<Vec<_>>(),
        [DISABLE_UMU_DELTA]
    );
    let reason = deltas[DISABLE_UMU_DELTA]
        .as_str()
        .expect("the reason is a string");
    assert!(reason.starts_with("quick 261227-k0y:"), "{reason}");
}

/// `Path.parse(wineBin)` throws on a binary that is not rooted; the port refuses it the same way rather than
/// handing the runner a relative `--wine`. A proton bin takes no such check (the TS only quotes it).
#[test]
fn a_relative_wine_bin_is_refused_but_a_proton_one_is_quoted() {
    let rig = Rig::new(Platform::Linux, false, false);
    let wine = settings_of(&json!({
        "wineVersion": { "bin": "wine/bin/wine", "name": "w", "type": "wine" },
    }));
    let err = get_wine_flags(&rig.ctx, &wine, &rig.host, "").unwrap_err();
    assert_eq!(
        err,
        gamelib_launch::builders::wine_flags::WineFlagsError::PathNotValid("wine/bin/wine".into())
    );
    let proton = settings_of(&json!({
        "wineVersion": { "bin": "proton", "name": "p", "type": "proton" },
    }));
    let flags = get_wine_flags_array(&rig.ctx, &proton, &rig.host, "").unwrap();
    assert_eq!(
        flags,
        ["--no-wine", "--wrapper", " \"proton\" waitforexitandrun"]
    );
}

/// Darwin runs this with Windows spellings: a backslash path and its slash twin compare equal, and a placeholder
/// path with backslashes fills into a value without reaching JSON text.
#[test]
fn windows_separators_compare_equal_and_fill_without_json_escapes() {
    assert_eq!(
        slashed(&json!(["C:\\tools\\runtimes/umu/umu_run.py"])),
        slashed(&json!(["C:/tools/runtimes/umu/umu_run.py"]))
    );
    let mut rig = Rig::new(Platform::Linux, false, false);
    rig.tools = std::path::PathBuf::from("C:\\Users\\x\\tools");
    let filled = rig.fill_value(&json!({ "--wrapper": "<TOOLS>/runtimes/umu" }));
    assert_eq!(
        filled["--wrapper"],
        json!("C:\\Users\\x\\tools/runtimes/umu")
    );
}
