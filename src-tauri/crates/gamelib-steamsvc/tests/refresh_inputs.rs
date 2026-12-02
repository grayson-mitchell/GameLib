//! `build_refresh_inputs` against golden/refresh (D-21): every recorded case that reached `steamcm_refresh`
//! is rebuilt from its seed files and roots, and the arguments the TypeScript sent (everything except
//! `source`) must equal what Rust produces, on every CI leg.
//!
//! Nothing recorded is typed here. The seed files of a case are written under a temp directory standing in
//! for `<HOME>`, the roots are the case's own `input`, and the host flags follow the case's platform. The
//! two facts the goldens do not hold (the owner's library, so `previousGames`; the bundled allowlist, which
//! the oracle replaced with a fixed two-id list) are handled as named below.

mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use common::*;
use gamelib_core::clock::SystemClock;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform};
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_steamsvc::refresh_inputs::{
    bridge_allowlist_seed_ids, build_refresh_inputs, snapshot_metadata, BridgeBottle, InputHost,
    InputsError, RefreshRoots,
};
use gamelib_store::host::StoreHost;
use gamelib_store::json::{to_store_bytes, Json};
use serde_json::{json, Value};

/// The oracle's fixed allowlist (`SEED_IDS` of `steamSvcRefresh.oracle.test.ts`): it replaced the bundled one
/// so a data edit to the bundled file does not rewrite every golden.
const ORACLE_ALLOWLIST: [&str; 2] = ["220", "730"];

/// The one case the oracle ran as Apple silicon.
const APPLE_SILICON_CASE: &str = "refresh--known-fix-mac32";

fn norm(text: &str) -> String {
    text.replace('\\', "/")
}

/// Every string of `value` with backslashes as slashes and the home spelled `<HOME>`, as the oracle wrote
/// its paths.
fn spell_home(value: &mut Value, home: &str) {
    match value {
        Value::String(s) => *s = norm(s).replace(home, "<HOME>"),
        Value::Array(items) => items.iter_mut().for_each(|v| spell_home(v, home)),
        Value::Object(map) => map.values_mut().for_each(|v| spell_home(v, home)),
        _ => {}
    }
}

/// A profile directory standing in for `<HOME>`.
struct Profile {
    _dir: tempfile::TempDir,
    home: PathBuf,
    /// The home as the platform spells it.
    text: String,
}

impl Profile {
    fn new(prefix: &str) -> Profile {
        let dir = tempfile::Builder::new()
            .prefix(prefix)
            .tempdir()
            .expect("temp dir standing in for HOME");
        let home = dir.path().to_path_buf();
        let text = home.to_string_lossy().into_owned();
        Profile {
            _dir: dir,
            home,
            text,
        }
    }

    /// `<HOME>` in recorded text becomes the real home. A backslash (a Windows home) is doubled, because the
    /// text is a `libraryfolders.vdf` value, which Steam escapes.
    fn fill(&self, recorded: &str) -> String {
        recorded.replace("<HOME>", &self.text.replace('\\', "\\\\"))
    }

    fn path(&self, recorded: &str) -> String {
        recorded.replace("<HOME>", &self.text)
    }

    fn write_seed(&self, case: &Case) {
        for (relative, text) in case.seed_files() {
            let path = self.home.join(&relative);
            fs::create_dir_all(path.parent().expect("a seed file has a directory"))
                .expect("create a seed directory");
            fs::write(path, self.fill(&text)).expect("write a seed file");
        }
    }

    /// `store_cache/steam_metadata.json` as the TypeScript store left it.
    fn write_metadata(&self, seed: Option<&Value>) {
        let Some(seed) = seed else { return };
        let dir = self.home.join("store_cache");
        fs::create_dir_all(&dir).expect("create store_cache");
        fs::write(
            dir.join("steam_metadata.json"),
            to_store_bytes(&Json::from(seed.clone())),
        )
        .expect("write the metadata seed");
    }

    fn open_metadata(&self) -> Arc<gamelib_store::host::Store> {
        StoreHost::new()
            .open_cache(&self.home.join("store_cache"), "steam_metadata")
            .expect("open steam_metadata")
    }

    /// Every file under the profile, by relative path.
    fn tree(&self) -> BTreeMap<String, Vec<u8>> {
        fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
            let Ok(read) = fs::read_dir(dir) else { return };
            for entry in read.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    walk(root, &path, out);
                } else if let Ok(bytes) = fs::read(&path) {
                    let rel = path.strip_prefix(root).unwrap_or(&path);
                    out.insert(norm(&rel.to_string_lossy()), bytes);
                }
            }
        }
        let mut out = BTreeMap::new();
        walk(&self.home, &self.home, &mut out);
        out
    }

    /// The known-fix layers the oracle pointed `AppPaths` at: `fixes/{local,bundled,remote}`.
    fn known_fix_ctx(&self) -> Arc<KnownFixCtx> {
        let root = self.home.clone();
        let engine = EngineCtx::new(
            Arc::new(StoreHost::new()),
            Arc::new(SystemClock),
            Platform::Mac,
            EnginePaths {
                app_folder: root.join("app"),
                user_data: root.join("app"),
                tools_path: root.join("app").join("tools"),
                user_home: root.clone(),
                temp: root.join("tmp"),
            },
            Shutdown::new(),
        );
        let mut ctx = KnownFixCtx::new(
            Arc::new(engine),
            Some(root.join("fixes").join("bundled")),
            "https://relay.test",
            "0",
        );
        ctx.paths.local = root.join("fixes").join("local");
        ctx.paths.fixes = root.join("fixes").join("remote");
        Arc::new(ctx)
    }

    fn host(&self, is_mac: bool, apple_silicon: bool) -> InputHost {
        InputHost {
            known_fix: self.known_fix_ctx(),
            apple_silicon,
            is_mac,
        }
    }
}

/// The `steamapps` directory of a bridge bottle, as `getBottleSteamappsDir` builds it.
fn bridge_steamapps(profile: &Profile, name: &str) -> String {
    format!(
        "{}/Library/Application Support/CrossOver/Bottles/{name}/drive_c/Program Files (x86)/Steam/steamapps",
        profile.text
    )
}

/// The roots the shim will send, from the step `input` the oracle recorded. The oracle's names differ
/// (`nativeSteamRoot`, `readyBridgeBottles`, `bridgeSteamappsRoots`); the values are the same facts.
fn roots_of(input: &Value, profile: &Profile) -> RefreshRoots {
    let bridge_bottles: Vec<BridgeBottle> = input["readyBridgeBottles"]
        .as_array()
        .expect("readyBridgeBottles")
        .iter()
        .map(|name| {
            let name = name.as_str().expect("a bottle name");
            BridgeBottle {
                name: name.to_string(),
                steamapps_dir: bridge_steamapps(profile, name),
            }
        })
        .collect();
    let by_app: BTreeMap<String, Option<String>> = input["bridgeSteamappsRoots"]
        .as_object()
        .expect("bridgeSteamappsRoots")
        .iter()
        .map(|(app, root)| {
            let root = root.as_str().map(|r| profile.path(r));
            // The derivation of a bottle's directory is the recorded one.
            if let Some(root) = &root {
                assert!(
                    bridge_bottles
                        .iter()
                        .any(|b| norm(&b.steamapps_dir) == norm(root)),
                    "{app}: the recorded bridge root is not a derived bottle directory"
                );
            }
            (app.clone(), root)
        })
        .collect();
    RefreshRoots {
        steam_root: profile.path(input["nativeSteamRoot"].as_str().expect("nativeSteamRoot")),
        bottle_steamapps_root: input["bottleSteamappsRoot"]
            .as_str()
            .map(|r| profile.path(r)),
        bridge_bottles,
        bridge_root_by_app: Some(by_app),
    }
}

/// The recorded `steamcm_refresh` arguments of a case, if it reached the call.
fn refresh_args(case: &Case) -> Option<Value> {
    case.rust_calls()
        .into_iter()
        .find(|call| call["channel"] == "steamcm_refresh")
        .map(|call| call["args"][0].clone())
}

#[test]
fn every_recorded_refresh_call_is_rebuilt_from_its_seed_and_roots() {
    let (cases, _) = load_family("refresh").expect("golden/refresh is recorded");
    let mut compared = 0usize;
    let mut skipped: Vec<String> = Vec::new();
    let mut problems: Vec<String> = Vec::new();

    for case in &cases {
        let Some(recorded) = refresh_args(case) else {
            // The Refresh stopped before the CM call (deferral, refusal, no steamID, a failed inputs read):
            // no `steamcm_refresh` arguments were recorded, so there is nothing to compare against.
            skipped.push(format!("{}: never reached steamcm_refresh", case.id));
            continue;
        };
        let steps = case.steps();
        let step = &steps[0];
        let profile = Profile::new("gamelib-steamsvc-refresh-inputs-");
        profile.write_seed(case);
        profile.write_metadata(case.seed_metadata());
        let before = profile.tree();

        let roots = roots_of(step.input(), &profile);
        let is_mac = case.platform() == "darwin";
        let host = profile.host(is_mac, case.id == APPLE_SILICON_CASE);
        let store = profile.open_metadata();
        let metadata = snapshot_metadata(&store);
        // The owner's library is not seeded in a file: the recorded previous games are the owner's answer.
        let previous: Vec<Json> = recorded["previousGames"]
            .as_array()
            .expect("previousGames")
            .iter()
            .cloned()
            .map(Json::from)
            .collect();
        let in_flight: Vec<String> = step.input()["nativeInstallsInFlight"]
            .as_array()
            .expect("nativeInstallsInFlight")
            .iter()
            .filter_map(|id| id.as_str().map(str::to_string))
            .collect();

        let (body, bridge_ids) =
            match build_refresh_inputs(&roots, &in_flight, metadata, previous, &host) {
                Ok(built) => built,
                Err(e) => {
                    problems.push(format!("{}: the inputs could not be built: {e}", case.id));
                    continue;
                }
            };

        let mut built = serde_json::to_value(&body).expect("the body serialises");
        spell_home(&mut built, &norm(&profile.text));
        let mut expected = recorded.clone();
        expected
            .as_object_mut()
            .expect("the arguments are an object")
            .remove("source");

        // The allowlist: the golden pins the oracle's fixed list, Rust reads the bundled file. Each is
        // checked on its own terms and the rest is compared whole.
        let built_allowlist = built
            .as_object_mut()
            .and_then(|o| o.remove("bridgeAllowlist"))
            .expect("the body has an allowlist");
        let recorded_allowlist = expected
            .as_object_mut()
            .and_then(|o| o.remove("bridgeAllowlist"))
            .expect("the recording has an allowlist");
        if recorded_allowlist != json!(ORACLE_ALLOWLIST) {
            problems.push(format!(
                "{}: the oracle's allowlist is not the fixed list",
                case.id
            ));
        }
        let bundled = bridge_allowlist_seed_ids().expect("the bundled allowlist is valid");
        if built_allowlist != json!(bundled) {
            problems.push(format!(
                "{}: bridgeAllowlist is not the bundled seed list",
                case.id
            ));
        }

        if built != expected {
            problems.push(format!(
                "{}: the inputs differ\n  rust:     {built}\n  recorded: {expected}",
                case.id
            ));
        }

        // The backfill's app ids are the keys of the bridge map.
        let want_bridge: Vec<String> = expected["installState"]["bridge"]
            .as_object()
            .map(|m| {
                let mut ids: Vec<u64> = m.keys().filter_map(|k| k.parse().ok()).collect();
                ids.sort_unstable();
                ids.iter().map(u64::to_string).collect()
            })
            .unwrap_or_default();
        if bridge_ids != want_bridge {
            problems.push(format!(
                "{}: bridge app ids {bridge_ids:?} != {want_bridge:?}",
                case.id
            ));
        }

        // D-17: building the inputs wrote nothing under the profile.
        if profile.tree() != before {
            problems.push(format!("{}: building the inputs wrote a file", case.id));
        }
        compared += 1;
    }

    for line in &skipped {
        report(&format!("refresh inputs: skipped {line}"));
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    // Every recorded case either reached the call and was compared, or is named above with its reason.
    assert_eq!(compared + skipped.len(), cases.len());
    assert!(compared >= 10, "only {compared} cases were compared");
    report(&format!(
        "refresh inputs: compared {compared} of {}",
        cases.len()
    ));
}

#[test]
fn the_known_fix_list_is_empty_off_apple_silicon_and_reads_the_local_layer_on_it() {
    let (cases, _) = load_family("refresh").expect("golden/refresh is recorded");
    let case = cases
        .iter()
        .find(|c| c.id == APPLE_SILICON_CASE)
        .expect("the known-fix case is recorded");
    let step = &case.steps()[0];
    let profile = Profile::new("gamelib-steamsvc-refresh-inputs-");
    profile.write_seed(case);
    let roots = roots_of(step.input(), &profile);
    let build = |apple_silicon: bool| {
        build_refresh_inputs(
            &roots,
            &[],
            Json::Obj(Default::default()),
            Vec::new(),
            &profile.host(true, apple_silicon),
        )
        .expect("the inputs build")
        .0
        .known_fix_mac32
    };
    // 20-steam.json says macArch 32; 30-steam.json is a real fix with no macArch.
    assert_eq!(build(true), vec!["20".to_string()]);
    assert!(build(false).is_empty());
}

// ---------------------------------------------------------------------------------------------
// Behaviours the goldens do not reach
// ---------------------------------------------------------------------------------------------

fn acf(app_id: &str, state_flags: u32, size: &str) -> String {
    format!(
        "\"AppState\"\n{{\n\t\"appid\"\t\t\"{app_id}\"\n\t\"installdir\"\t\t\"Game{app_id}\"\n\t\"StateFlags\"\t\t\"{state_flags}\"\n\t\"SizeOnDisk\"\t\t\"{size}\"\n\t\"buildid\"\t\t\"7\"\n}}\n"
    )
}

fn put(dir: &Path, file: &str, text: &str) {
    fs::create_dir_all(dir).expect("create a directory");
    fs::write(dir.join(file), text).expect("write a file");
}

/// A `libraryfolders.vdf` listing `libraries`, the way Steam writes it (paths escaped).
fn library_list(libraries: &[&Path]) -> String {
    let mut text = String::from("\"libraryfolders\"\n{\n");
    for (i, lib) in libraries.iter().enumerate() {
        let path = lib.to_string_lossy().replace('\\', "\\\\");
        text.push_str(&format!(
            "\t\"{i}\"\n\t{{\n\t\t\"path\"\t\t\"{path}\"\n\t}}\n"
        ));
    }
    text.push_str("}\n");
    text
}

fn plain_roots(steam_root: &Path) -> RefreshRoots {
    RefreshRoots {
        steam_root: steam_root.to_string_lossy().into_owned(),
        bottle_steamapps_root: None,
        bridge_bottles: Vec::new(),
        bridge_root_by_app: None,
    }
}

fn build(
    roots: &RefreshRoots,
    profile: &Profile,
    is_mac: bool,
) -> Result<
    (
        gamelib_steamsvc::refresh_inputs::RefreshArgsBody,
        Vec<String>,
    ),
    InputsError,
> {
    build_refresh_inputs(
        roots,
        &[],
        Json::Obj(Default::default()),
        Vec::new(),
        &profile.host(is_mac, false),
    )
}

#[test]
fn only_the_bottle_the_resolver_names_claims_a_bridge_manifest() {
    let profile = Profile::new("gamelib-steamsvc-refresh-inputs-");
    let steam = profile.home.join("Steam");
    put(
        &steam.join("steamapps"),
        "libraryfolders.vdf",
        "\"libraryfolders\"\n{\n}\n",
    );
    let a = profile.home.join("bottle-a").join("steamapps");
    let b = profile.home.join("bottle-b").join("steamapps");
    // Both bottles hold a complete manifest for app 10 (a stray in b), and only b holds app 20.
    put(&a, "appmanifest_10.acf", &acf("10", 4, "1048576"));
    put(&b, "appmanifest_10.acf", &acf("10", 4, "1048576"));
    put(&b, "appmanifest_20.acf", &acf("20", 4, "2097152"));
    let dir = |p: &Path| p.to_string_lossy().into_owned();
    let mut roots = plain_roots(&steam);
    roots.bridge_bottles = vec![
        BridgeBottle {
            name: "a".into(),
            steamapps_dir: dir(&a),
        },
        BridgeBottle {
            name: "b".into(),
            steamapps_dir: dir(&b),
        },
    ];
    roots.bridge_root_by_app = Some(BTreeMap::from([
        ("10".to_string(), Some(dir(&a))),
        ("20".to_string(), Some(dir(&b))),
    ]));

    let (body, ids) = build(&roots, &profile, true).expect("the inputs build");
    let bridge = body.install_state.bridge.expect("a bridge map");
    assert_eq!(bridge.keys().copied().collect::<Vec<_>>(), vec![10, 20]);
    assert!(norm(&bridge[&10].install_path).contains("bottle-a"));
    assert!(norm(&bridge[&20].install_path).contains("bottle-b"));
    assert_eq!(ids, vec!["10".to_string(), "20".to_string()]);
    assert_eq!(bridge[&20].install_size, "2 MiB");

    // No attribution at all: the map is present (a bottle is ready) and empty.
    roots.bridge_root_by_app = None;
    let (body, ids) = build(&roots, &profile, true).expect("the inputs build");
    assert_eq!(body.install_state.bridge, Some(BTreeMap::new()));
    assert!(ids.is_empty());
}

#[test]
fn the_bottle_and_bridge_maps_are_read_on_macos_only() {
    let profile = Profile::new("gamelib-steamsvc-refresh-inputs-");
    let steam = profile.home.join("Steam");
    put(
        &steam.join("steamapps"),
        "libraryfolders.vdf",
        "\"libraryfolders\"\n{\n}\n",
    );
    let bottle = profile.home.join("bottle").join("steamapps");
    put(&bottle, "appmanifest_30.acf", &acf("30", 4, "1024"));
    let mut roots = plain_roots(&steam);
    roots.bottle_steamapps_root = Some(bottle.to_string_lossy().into_owned());
    roots.bridge_bottles = vec![BridgeBottle {
        name: "a".into(),
        steamapps_dir: bottle.to_string_lossy().into_owned(),
    }];
    roots.bridge_root_by_app = Some(BTreeMap::from([(
        "30".to_string(),
        Some(bottle.to_string_lossy().into_owned()),
    )]));

    let (mac, _) = build(&roots, &profile, true).expect("the inputs build");
    assert_eq!(mac.install_state.bottle.expect("a bottle map").len(), 1);
    assert!(mac.install_state.bridge.is_some());
    assert!(mac.is_mac);

    let (other, ids) = build(&roots, &profile, false).expect("the inputs build");
    assert_eq!(other.install_state.bottle, None);
    assert_eq!(other.install_state.bridge, None);
    assert!(ids.is_empty());
    assert!(!other.is_mac);
    // Absent maps are absent from the wire, as the TypeScript spread left them out.
    let wire = serde_json::to_value(&other).expect("serialises");
    assert!(wire["installState"].get("bottle").is_none());
    assert!(wire["installState"].get("bridge").is_none());
}

#[test]
fn a_listed_library_that_exists_is_scanned_and_one_that_does_not_is_dropped() {
    let profile = Profile::new("gamelib-steamsvc-refresh-inputs-");
    let steam = profile.home.join("Steam");
    let second = profile.home.join("Second");
    let gone = profile.home.join("Gone");
    let escape = |p: &Path| p.to_string_lossy().replace('\\', "\\\\");
    put(
        &steam.join("steamapps"),
        "libraryfolders.vdf",
        &format!(
            "\"libraryfolders\"\n{{\n\t\"0\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t}}\n\t\"1\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t}}\n\t\"2\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t}}\n}}\n",
            escape(&steam),
            escape(&second),
            escape(&gone)
        ),
    );
    put(
        &steam.join("steamapps"),
        "appmanifest_10.acf",
        &acf("10", 4, "1048576"),
    );
    put(
        &second.join("steamapps"),
        "appmanifest_11.acf",
        &acf("11", 4, "1048576"),
    );
    // A game being installed (no fully-installed bit) is incomplete, and reported once.
    put(
        &second.join("steamapps"),
        "appmanifest_12.acf",
        &acf("12", 1026, "0"),
    );

    let (body, _) = build(&plain_roots(&steam), &profile, false).expect("the inputs build");
    assert_eq!(
        body.install_state
            .native
            .keys()
            .copied()
            .collect::<Vec<_>>(),
        vec![10, 11]
    );
    assert_eq!(body.install_state.incomplete, vec![12]);
    assert_eq!(body.install_state.native[&10].buildid.as_deref(), Some("7"));
    assert!(norm(&body.install_state.native[&11].install_path)
        .ends_with("Second/steamapps/common/Game11"));
}

#[test]
fn a_size_that_is_not_a_number_fails_the_inputs_as_the_typescript_filesize_threw() {
    let profile = Profile::new("gamelib-steamsvc-refresh-inputs-");
    let steam = profile.home.join("Steam");
    put(
        &steam.join("steamapps"),
        "libraryfolders.vdf",
        &library_list(&[&steam]),
    );
    put(
        &steam.join("steamapps"),
        "appmanifest_10.acf",
        &acf("10", 4, "twelve"),
    );
    assert_eq!(
        build(&plain_roots(&steam), &profile, false).err(),
        Some(InputsError::SizeOnDisk)
    );
}

#[test]
fn the_roots_reject_a_field_they_do_not_know() {
    let ok = json!({ "steamRoot": "/s", "bottleSteamappsRoot": null, "bridgeBottles": [], "bridgeRootByApp": null });
    assert!(serde_json::from_value::<RefreshRoots>(ok).is_ok());
    let extra = json!({ "steamRoot": "/s", "spawn": "rm" });
    assert!(serde_json::from_value::<RefreshRoots>(extra).is_err());
    let nested = json!({ "steamRoot": "/s", "bridgeBottles": [{ "name": "a", "steamappsDir": "/d", "x": 1 }] });
    assert!(serde_json::from_value::<RefreshRoots>(nested).is_err());
}
