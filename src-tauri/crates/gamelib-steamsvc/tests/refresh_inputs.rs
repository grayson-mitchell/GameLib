//! `build_refresh_inputs` against golden/refresh (D-21): every recorded case that reached `steamcm_refresh`
//! is rebuilt from its seed files and roots, and the arguments the TypeScript sent (everything except
//! `source`) must equal what Rust produces, on every CI leg.
//!
//! Nothing recorded is typed here. The seed files of a case are written under a temp directory standing in
//! for `<HOME>`, the roots are the case's own `input`, and the host flags follow the case's platform. The
//! two facts the goldens do not hold (the owner's library, so `previousGames`; the bundled allowlist, which
//! the oracle replaced with a fixed two-id list) are handled as named below.

mod common;

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use common::*;
use gamelib_core::clock::{Clock, SystemClock};
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform};
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_steamsvc::refresh_inputs::{
    apply_metadata_updates, bridge_allowlist_seed_ids, build_refresh_inputs,
    forget_removed_metadata, snapshot_metadata, BridgeBottle, InputHost, InputsError, RefreshRoots,
};
use gamelib_store::host::StoreHost;
use gamelib_store::json::{to_store_bytes, Json, Obj};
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

        let (body, bridge_ids) = match build_refresh_inputs(&roots, metadata, previous, &host) {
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
    assert_eq!(bridge[&20].install_size.as_deref(), Some("2 MiB"));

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

/// Quick 261204-qz4: an empty or non-numeric SizeOnDisk is withheld (no `installSize`), and the Refresh still
/// builds its inputs; the TypeScript `filesize` threw here and failed the whole Refresh. A real `0` is kept.
#[test]
fn an_unreadable_size_is_withheld_and_does_not_fail_the_inputs() {
    let profile = Profile::new("gamelib-steamsvc-refresh-inputs-");
    let steam = profile.home.join("Steam");
    let steamapps = steam.join("steamapps");
    put(&steamapps, "libraryfolders.vdf", &library_list(&[&steam]));
    for (id, size) in [("10", "twelve"), ("11", ""), ("12", "0"), ("13", "1048576")] {
        put(
            &steamapps,
            &format!("appmanifest_{id}.acf"),
            &acf(id, 4, size),
        );
    }
    let (body, _) =
        build(&plain_roots(&steam), &profile, false).expect("an unreadable size fails nothing");
    let native = &body.install_state.native;
    assert_eq!(
        native.keys().copied().collect::<Vec<_>>(),
        vec![10, 11, 12, 13]
    );
    assert_eq!(native[&10].install_size, None);
    assert_eq!(native[&11].install_size, None);
    assert_eq!(native[&12].install_size.as_deref(), Some("0 B"));
    assert_eq!(native[&13].install_size.as_deref(), Some("1 MiB"));

    let wire = serde_json::to_value(&body).expect("the body serialises");
    for id in ["10", "11"] {
        let install = &wire["installState"]["native"][id];
        assert!(
            install.get("installSize").is_none(),
            "{id}: no installSize key"
        );
        assert!(install["installPath"].is_string(), "{id}: an installPath");
    }
    assert_eq!(wire["installState"]["native"]["12"]["installSize"], "0 B");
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

// ---------------------------------------------------------------------------------------------
// The metadata apply (P-05)
// ---------------------------------------------------------------------------------------------

/// A clock stopped at the oracle's pinned time.
struct Fixed(u64);

impl Clock for Fixed {
    fn now_ms(&self) -> u64 {
        self.0
    }
}

fn stamp(store: &gamelib_store::host::Store, id: &str) {
    store
        .set(
            &format!("__timestamp.{id}"),
            Json::Str(gamelib_info::cache_view::js_date_string(BASE_MS as i64)),
        )
        .expect("stamp a TS write");
}

/// What a TypeScript `steamMetadataStore.set(id, entry)` leaves: the entry and its timestamp.
fn ts_write(store: &gamelib_store::host::Store, id: &str, entry: &Value) {
    store
        .set(id, Json::from(entry.clone()))
        .expect("a TS write");
    stamp(store, id);
}

/// The metadata file as a loose value (key order is not compared).
fn metadata_file(profile: &Profile) -> Option<Value> {
    let bytes = fs::read(profile.home.join("store_cache").join("steam_metadata.json")).ok()?;
    Some(serde_json::from_slice(&bytes).expect("the store file is JSON"))
}

/// The case the oracle ran with a TypeScript write of the same content as the entry that was sent.
const REWRITTEN_EQUAL: &str = "refresh--metadata-rewritten-equal-still-applied";

#[test]
fn the_apply_leaves_the_bytes_the_typescript_left_for_every_recorded_refresh() {
    let (cases, _) = load_family("refresh").expect("golden/refresh is recorded");
    let mut compared = 0usize;
    let mut stale_cases = 0usize;
    let mut problems: Vec<String> = Vec::new();

    for case in &cases {
        let Some(call) = case
            .rust_calls()
            .into_iter()
            .find(|call| call["channel"] == "steamcm_refresh")
        else {
            continue;
        };
        // A Refresh that failed or fell back carries no reply to apply.
        let Some(updates) = call["reply"]["result"]["metadataUpdates"].as_object() else {
            continue;
        };
        let step = &case.steps()[0];
        let recorded = step.result()["metadata"].clone();

        let profile = Profile::new("gamelib-steamsvc-metadata-apply-");
        profile.write_metadata(case.seed_metadata());
        let store = profile.open_metadata();
        let sent = snapshot_metadata(&store);
        if sent.to_value() != call["args"][0]["metadata"] {
            problems.push(format!("{}: the snapshot is not what was sent", case.id));
        }

        // What a TypeScript writer did while the Refresh ran, read back from the recorded outcome: an entry
        // the file holds that is not the Refresh's update is the TS one (the entry was skipped as stale).
        let mut expect_stale = 0usize;
        for (id, update) in updates {
            let held = &recorded[id];
            if !held.is_null() && held != update {
                ts_write(&store, id, held);
                expect_stale += 1;
            }
        }
        if case.id == REWRITTEN_EQUAL {
            // The same content written again as a new object: the compare is deep, so it is not stale.
            let id = updates.keys().next().expect("an update").clone();
            ts_write(&store, &id, &call["args"][0]["metadata"][&id]);
        }

        let done = apply_metadata_updates(
            &store,
            &Fixed(BASE_MS),
            &sent,
            &Json::from(Value::Object(updates.clone())),
        );
        if done.stale != expect_stale || done.applied + done.stale != updates.len() {
            problems.push(format!(
                "{}: applied {} stale {} refused {}, expected {} stale of {}",
                case.id,
                done.applied,
                done.stale,
                done.refused,
                expect_stale,
                updates.len()
            ));
        }
        let held = metadata_file(&profile);
        if held.as_ref().unwrap_or(&Value::Null) != &recorded {
            problems.push(format!(
                "{}: the store differs\n  rust:     {}\n  recorded: {recorded}",
                case.id,
                held.map_or("no file".to_string(), |v| v.to_string())
            ));
        }
        if expect_stale > 0 {
            stale_cases += 1;
        }
        compared += 1;
    }

    assert!(problems.is_empty(), "{}", problems.join("\n"));
    // The two stale-skip goldens (an entry changed by a TS write, a new entry written by TS) were reached.
    assert!(stale_cases >= 2, "only {stale_cases} stale cases ran");
    assert!(compared >= 10, "only {compared} cases were compared");
    report(&format!("refresh metadata: compared {compared}"));
}

fn entry(score: u64) -> Value {
    json!({ "art_cover": "https://cdn.example/cover.jpg", "metacritic_score": score })
}

fn fresh_store(profile: &Profile, seed: Value) -> Arc<gamelib_store::host::Store> {
    profile.write_metadata(Some(&seed));
    profile.open_metadata()
}

fn envelope() -> Value {
    json!({ "gamelib": { "schemaVersion": 1 } })
}

#[test]
fn an_entry_absent_when_sent_and_present_at_apply_is_stale() {
    let profile = Profile::new("gamelib-steamsvc-metadata-apply-");
    let store = fresh_store(
        &profile,
        json!({ "10": entry(1), "__internal__": envelope() }),
    );
    let sent = snapshot_metadata(&store);
    // A TypeScript writer adds app 20 after the snapshot.
    ts_write(&store, "20", &entry(50));

    let updates = Json::from(json!({ "20": entry(77) }));
    let done = apply_metadata_updates(&store, &Fixed(BASE_MS), &sent, &updates);
    assert_eq!((done.applied, done.stale, done.refused), (0, 1, 0));
    assert_eq!(store.get("20"), Some(Json::from(entry(50))));
}

#[test]
fn an_entry_removed_since_it_was_sent_is_stale_and_is_not_brought_back() {
    let profile = Profile::new("gamelib-steamsvc-metadata-apply-");
    let store = fresh_store(
        &profile,
        json!({ "10": entry(1), "__internal__": envelope() }),
    );
    let sent = snapshot_metadata(&store);
    store.remove("10").expect("remove");

    let updates = Json::from(json!({ "10": entry(9) }));
    let done = apply_metadata_updates(&store, &Fixed(BASE_MS), &sent, &updates);
    assert_eq!((done.applied, done.stale, done.refused), (0, 1, 0));
    assert_eq!(store.get("10"), None);
}

#[test]
fn a_rewrite_with_the_keys_in_another_order_is_not_stale() {
    let profile = Profile::new("gamelib-steamsvc-metadata-apply-");
    let store = fresh_store(
        &profile,
        json!({ "10": entry(1), "__internal__": envelope() }),
    );
    let sent = snapshot_metadata(&store);
    // The same two keys, written in the other order.
    let mut swapped = Obj::new();
    swapped.insert_js("metacritic_score", Json::from(json!(1)));
    swapped.insert_js(
        "art_cover",
        Json::from(json!("https://cdn.example/cover.jpg")),
    );
    store.set("10", Json::Obj(swapped)).expect("a TS write");

    let updates = Json::from(json!({ "10": entry(2) }));
    let done = apply_metadata_updates(&store, &Fixed(BASE_MS), &sent, &updates);
    assert_eq!((done.applied, done.stale), (1, 0));
    assert_eq!(store.get("10"), Some(Json::from(entry(2))));
}

#[test]
fn an_applied_entry_is_stamped_and_a_stale_one_keeps_its_timestamp() {
    let profile = Profile::new("gamelib-steamsvc-metadata-apply-");
    let old = "Sat Jan 01 2000 00:00:00 GMT+0000 (Coordinated Universal Time)";
    let store = fresh_store(
        &profile,
        json!({
            "10": entry(1), "11": entry(1), "__internal__": envelope(),
            "__timestamp": { "10": old, "11": old }
        }),
    );
    let sent = snapshot_metadata(&store);
    store
        .set("11", Json::from(entry(5)))
        .expect("a TS write, stamped by it");

    let updates = Json::from(json!({ "10": entry(2), "11": entry(3) }));
    let done = apply_metadata_updates(&store, &Fixed(BASE_MS), &sent, &updates);
    assert_eq!((done.applied, done.stale), (1, 1));
    let now = "Sun Nov 29 2026 12:00:00 GMT+0000 (Coordinated Universal Time)";
    assert_eq!(
        store.get("__timestamp.10"),
        Some(Json::Str(now.to_string()))
    );
    assert_eq!(
        store.get("__timestamp.11"),
        Some(Json::Str(old.to_string()))
    );
}

#[test]
fn a_key_that_is_not_a_numeric_app_id_is_refused_and_never_a_path() {
    let profile = Profile::new("gamelib-steamsvc-metadata-apply-");
    let store = fresh_store(
        &profile,
        json!({ "10": entry(1), "__internal__": envelope() }),
    );
    let sent = snapshot_metadata(&store);

    let updates =
        Json::from(json!({ "10.metacritic_score": 9, "__internal__": {}, "x": 1, "": 2 }));
    let done = apply_metadata_updates(&store, &Fixed(BASE_MS), &sent, &updates);
    assert_eq!((done.applied, done.stale, done.refused), (0, 0, 4));
    assert_eq!(store.get("10"), Some(Json::from(entry(1))));
}

#[test]
fn a_read_only_store_refuses_every_update_and_is_left_as_it_was() {
    let profile = Profile::new("gamelib-steamsvc-metadata-apply-");
    let dir = profile.home.join("store_cache");
    fs::create_dir_all(&dir).expect("create store_cache");
    let newer = json!({ "10": entry(1), "__internal__": { "gamelib": { "schemaVersion": 9 } } });
    let file = dir.join("steam_metadata.json");
    fs::write(&file, to_store_bytes(&Json::from(newer))).expect("seed a newer-than-supported file");
    let before = fs::read(&file).expect("read");
    let store = profile.open_metadata();
    let sent = snapshot_metadata(&store);

    let updates = Json::from(json!({ "10": entry(2) }));
    let done = apply_metadata_updates(&store, &Fixed(BASE_MS), &sent, &updates);
    assert_eq!((done.applied, done.stale, done.refused), (0, 0, 1));
    assert_eq!(fs::read(&file).expect("read"), before);
}

#[test]
fn the_snapshot_leaves_out_the_envelope_and_the_timestamps() {
    let profile = Profile::new("gamelib-steamsvc-metadata-apply-");
    let store = fresh_store(
        &profile,
        json!({ "10": entry(1), "__internal__": envelope(), "__timestamp": { "10": "t" } }),
    );
    let sent = snapshot_metadata(&store);
    assert_eq!(sent.to_value(), json!({ "10": entry(1) }));
}

// ---------------------------------------------------------------------------------------------
// The drop (quick 261229-c3h)
// ---------------------------------------------------------------------------------------------

fn ids(list: &[&str]) -> Vec<String> {
    list.iter().map(ToString::to_string).collect()
}

fn kept(list: &[&str]) -> HashSet<String> {
    list.iter().map(ToString::to_string).collect()
}

#[test]
fn an_unchanged_entry_goes_with_its_timestamp_and_every_other_stays() {
    let profile = Profile::new("gamelib-steamsvc-metadata-drop-");
    let store = fresh_store(
        &profile,
        json!({
            "10": entry(1), "20": entry(2), "__internal__": envelope(),
            "__timestamp": { "10": "t", "20": "t" }
        }),
    );
    let sent = snapshot_metadata(&store);
    let other = store.get("20");

    let dropped = forget_removed_metadata(&store, &sent, &ids(&["10"]), &kept(&[]));

    assert_eq!(dropped, 1);
    assert_eq!(store.get("10"), None);
    assert_eq!(store.get("__timestamp.10"), None);
    assert_eq!(store.get("20"), other);
    assert_eq!(
        metadata_file(&profile),
        Some(json!({
            "20": entry(2), "__internal__": envelope(), "__timestamp": { "20": "t" }
        }))
    );
}

#[test]
fn an_entry_changed_since_it_was_sent_stays_and_so_does_one_that_was_not_sent() {
    let profile = Profile::new("gamelib-steamsvc-metadata-drop-");
    let store = fresh_store(
        &profile,
        json!({ "10": entry(1), "__internal__": envelope(), "__timestamp": { "10": "t" } }),
    );
    let sent = snapshot_metadata(&store);
    // A verdict lands and another app gets an entry while the Refresh runs.
    store
        .set("10", Json::from(entry(9)))
        .expect("a later write");
    ts_write(&store, "20", &entry(2));

    let dropped = forget_removed_metadata(&store, &sent, &ids(&["10", "20"]), &kept(&[]));

    assert_eq!(dropped, 0);
    assert_eq!(store.get("10"), Some(Json::from(entry(9))));
    assert_eq!(store.get("20"), Some(Json::from(entry(2))));
    assert_eq!(
        store.get("__timestamp.10"),
        Some(Json::Str("t".to_string()))
    );
}

#[test]
fn an_entry_that_holds_a_choice_of_the_users_stays_whole() {
    for (member, value) in [
        ("forcedWindowsViaBottle", json!(true)),
        ("bridge", json!({ "userRoute": "bottle" })),
        ("bridge", json!({ "userRoute": "bridge" })),
        ("bridge", json!({ "noticeAcknowledgedFor": "native" })),
        ("bridge", json!({ "limitedNoticeShown": true })),
    ] {
        let profile = Profile::new("gamelib-steamsvc-metadata-drop-");
        let mut chosen = entry(1);
        chosen[member] = value.clone();
        let store = fresh_store(
            &profile,
            json!({ "10": chosen.clone(), "__internal__": envelope() }),
        );
        let sent = snapshot_metadata(&store);

        let dropped = forget_removed_metadata(&store, &sent, &ids(&["10"]), &kept(&[]));

        assert_eq!(dropped, 0, "{member} {value}");
        assert_eq!(
            store.get("10"),
            Some(Json::from(chosen)),
            "{member} {value}"
        );
    }
}

#[test]
fn a_flag_that_is_off_and_a_bridge_verdict_alone_are_no_choice() {
    let profile = Profile::new("gamelib-steamsvc-metadata-drop-");
    let mut off = entry(1);
    off["forcedWindowsViaBottle"] = json!(false);
    let mut scanned = entry(2);
    scanned["bridge"] = json!({ "steamApi": "x64" });
    let store = fresh_store(
        &profile,
        json!({ "10": off, "20": scanned, "__internal__": envelope() }),
    );
    let sent = snapshot_metadata(&store);

    let dropped = forget_removed_metadata(&store, &sent, &ids(&["10", "20"]), &kept(&[]));

    assert_eq!(dropped, 2);
    assert_eq!(store.get("10"), None);
    assert_eq!(store.get("20"), None);
}

#[test]
fn a_kept_app_stays_and_a_key_that_is_not_an_app_id_is_ignored() {
    let profile = Profile::new("gamelib-steamsvc-metadata-drop-");
    let store = fresh_store(
        &profile,
        json!({ "10": entry(1), "__internal__": envelope() }),
    );
    let sent = snapshot_metadata(&store);
    let before = fs::read(profile.home.join("store_cache").join("steam_metadata.json")).ok();

    let removed = ids(&["10", "10.metacritic_score", "__internal__", "x", ""]);
    let dropped = forget_removed_metadata(&store, &sent, &removed, &kept(&["10"]));

    assert_eq!(dropped, 0);
    assert_eq!(
        fs::read(profile.home.join("store_cache").join("steam_metadata.json")).ok(),
        before
    );
}
