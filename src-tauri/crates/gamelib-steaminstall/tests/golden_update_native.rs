//! Replays `golden/update_native` (90.1-07, recorded from the TypeScript `updateRegisteredSteamGame`)
//! against `update_native::update_registered_game`.
//!
//! Each step's `input` is `{ appId, experimentalInstallApp }`, decoded strictly. [`Scripted`] checks
//! the running read, the ACF read, the owner's `steamlib_update_invalidate` (D-17) and the
//! `steampoll_install_start` call (its `awaitingUpdate` pins the target resolution) call for call;
//! the helper port checks every InstallApp run (argv and the 30 s bound); the opened
//! `steam://nav/games/details` URL is compared at the step's end. The answer is compared against
//! `result.result`.
//!
//! Two ports stand in for what the shell does and the recording only describes:
//!
//! - the owner's cached update state ([`LibOwner::update_state`], the TS `getLastKnownSteamUpdateState`
//!   mirror read): `seed.stores.steamUpdateOwner[appId].state`;
//! - the bundled helper at `<HOME>/GameLib/steam-bridge/gamelib-steam-bridge-helper`, present or not
//!   as the case seeded it.
//!
//! `result.mirror` is the TS mirror after the step (the owner's state); the Rust holds no copy, and the
//! invalidation that changes it is the recorded owner call. An error copy recorded with no i18n catalog
//! is the lookup key; the Rust renders the inline default through an empty `Catalog`, and the replay
//! compares the key (90.1-11's rule).
//!
//! One case is not replayed as recorded (95.3-02, owner decision 3a, `update_native/deltas.json`): the
//! running refusal now names the game, so its rendered copy carries the case's seeded title.
//!
//! Cases re-recorded by hand in 90.5-03 (the invalid app id refused before the running read, the update
//! with no install record refused) are also named in `deltas.json`, opening with `90.5-03 (todo `; the
//! guard checks the 95.3-02 subset against [`DELTAS`] and that every other key names a recorded case.
#![cfg(unix)]

mod common;
mod helper_port;

use std::fs;
use std::path::Path;
use std::sync::Arc;

use common::*;
use gamelib_i18n::Catalog;
use gamelib_steaminstall::helper::HELPER_TIMEOUT_MS;
use gamelib_steaminstall::ports::LibOwner;
use gamelib_steaminstall::update::UpdateSettings;
use gamelib_steaminstall::update_native::{update_registered_game, UpdateNativeArgs};
use helper_port::HelperPort;
use serde_json::{json, Value};

/// Where the oracle put the bundled helper.
const HELPER: &str = "GameLib/steam-bridge/gamelib-steam-bridge-helper";

/// The update world's Steam bottle (its `getSteamBottleSettings` answer).
const STEAM_BOTTLE: &str = "GameLibSteam";

/// The copies the TS rendered through i18next, with their inline defaults as the Rust renders them
/// now: the running refusal names the game (95.3-02, owner decision 3a).
const COPIES: [(&str, &str); 1] = [(
    "gamelib:steam.update.refusedRunning",
    "Quit {{title}} before updating it.",
)];

/// The inline defaults the first Rust port rendered, which is what a replay without the documented
/// deltas holds the Rust to.
const RECORDED_COPIES: [(&str, &str); 1] = [(
    "gamelib:steam.update.refusedRunning",
    "Close the game before updating it.",
)];

/// The cases this replay answers differently from the recording (95.3-02), each named in
/// `update_native/deltas.json` with its reason.
const DELTAS: [&str; 1] = ["update_native--running-refusal"];

/// [`LibOwner`] over [`Scripted`], adding the cached update state from `seed.stores.steamUpdateOwner`.
struct UpdateOwner {
    inner: Arc<Scripted>,
}

impl LibOwner for UpdateOwner {
    fn op(&self, op: &str, args: Value) -> Result<Value, String> {
        self.inner.op(op, args)
    }
    fn entry(&self, app_id: &str) -> Option<Value> {
        LibOwner::entry(&*self.inner, app_id)
    }
    fn update_state(&self, app_id: &str) -> Option<Value> {
        self.inner
            .store("steamUpdateOwner")?
            .get(app_id)?
            .get("state")
            .filter(|s| s.is_object())
            .cloned()
    }
}

fn settings_for(case: &Case, home: &FakeHome) -> UpdateSettings {
    UpdateSettings {
        default_steam_path: case
            .seed_config()
            .and_then(|c| c["defaultSteamPath"].as_str())
            .map(|p| home.expand_text(p))
            .unwrap_or_default(),
        steam_bottle: Some(STEAM_BOTTLE.to_string()),
    }
}

/// The title the case's owner entry carries for `app_id` (its `seed.library`, an entry list or an
/// object keyed by app id), else the app id: what the running refusal names.
fn seeded_title(case: &Case, app_id: &str) -> String {
    let library = &case.value["seed"]["library"];
    let entry = match library {
        Value::Array(entries) => entries
            .iter()
            .find(|e| e["app_name"].as_str() == Some(app_id)),
        Value::Object(by_id) => by_id.get(app_id),
        _ => None,
    };
    entry
        .and_then(|e| e["title"].as_str())
        .unwrap_or(app_id)
        .to_string()
}

/// A Rust error that is the rendered default of a recorded key is spelled as the key. With the deltas
/// applied the default is the current one with the case's seeded title; without, the first port's.
fn rekey(recorded: &Value, got: &mut Value, title: &str, apply_deltas: bool) -> Result<(), String> {
    let (Some(want), Some(have)) = (recorded["error"].as_str(), got["error"].as_str()) else {
        return Ok(());
    };
    let table = if apply_deltas {
        &COPIES
    } else {
        &RECORDED_COPIES
    };
    if let Some((_, default)) = table.iter().find(|(key, _)| *key == want) {
        let default = default.replace("{{title}}", title);
        if have != default {
            return Err(format!(
                "rust error {have:?} is not the rendered copy {default:?} of {want:?}"
            ));
        }
        got["error"] = json!(want);
    }
    Ok(())
}

fn replay(case: &Case) -> Vec<String> {
    replay_as(case, true)
}

/// [`replay`], with the documented deltas applied or not: not applied, a delta case must differ from
/// its recording (a delta that does not differ is stale).
fn replay_as(case: &Case, apply_deltas: bool) -> Vec<String> {
    let home = FakeHome::for_case(case);
    let scripted = Scripted::new(case, &home);
    let helper = HelperPort::new(scripted.clone(), &home, HELPER);
    let mut ctx = build_ctx(case, &scripted, &home);
    ctx.owner = Arc::new(UpdateOwner {
        inner: scripted.clone(),
    });
    ctx.helper = helper.clone();
    let settings = settings_for(case, &home);

    let mut problems = Vec::new();
    for (index, step) in case.steps().iter().enumerate() {
        let at = format!("{} step {index} ({})", case.id, step.op());
        if step.op() != "updateRegisteredSteamGame" {
            problems.push(format!("{at}: an op this replay does not know"));
            continue;
        }
        for spawn in step.spawns() {
            if spawn["timeoutMs"] != json!(HELPER_TIMEOUT_MS) {
                problems.push(format!(
                    "{at}: a recorded InstallApp run is not bounded by HELPER_TIMEOUT_MS"
                ));
            }
        }
        let args = match UpdateNativeArgs::decode(step.input()) {
            Ok(args) => args,
            Err(why) => {
                problems.push(format!("{at}: the input did not decode ({why})"));
                continue;
            }
        };
        scripted.begin(step);
        helper.begin(step);
        let mut result = home.normalise(&update_registered_game(&ctx, &settings, &args));
        if let Err(lines) = scripted.finish() {
            problems.extend(lines.into_iter().map(|l| format!("{at}: {l}")));
        }
        let want = &step.result()["result"];
        let title = seeded_title(case, &args.app_id);
        if let Err(why) = rekey(want, &mut result, &title, apply_deltas) {
            problems.push(format!("{at}: {why}"));
        }
        if &result != want {
            problems.push(format!(
                "{at}: the Rust answered {result}, the recording says {want}"
            ));
        }
    }
    problems
}

/// The tracer: one PICS-newer registered game handed to Steam through InstallApp.
#[test]
fn the_pics_newer_installapp_ok_case_does_what_the_typescript_did() {
    let (cases, _) = load_family("update_native").expect("golden/update_native loads");
    let case = cases
        .iter()
        .find(|c| c.id == "update_native--installapp-ok")
        .expect("the InstallApp-ok case is recorded");
    let problems = replay(case);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn every_update_native_case_does_what_the_typescript_did() {
    let (cases, manifest) = load_family("update_native").expect("golden/update_native loads");
    let mut problems = Vec::new();
    let mut compared = 0;
    for case in &cases {
        assert_eq!(case.family(), "update_native");
        problems.extend(replay(case));
        compared += 1;
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    assert!(compared > 0, "no case ran");
    assert_eq!(compared, manifest.count, "every manifest case ran");
    report("update_native", compared, manifest.floor);
}

#[test]
fn a_malformed_update_payload_does_not_decode() {
    assert!(UpdateNativeArgs::decode(&json!({ "appId": "730" })).is_ok());
    for bad in [
        json!({ "appId": 730 }),
        json!({ "appId": "730", "experimentalInstallApp": "yes" }),
        json!({ "appId": "730", "path": "/x" }),
        json!({}),
    ] {
        assert!(UpdateNativeArgs::decode(&bad).is_err(), "{bad}");
    }
}

/// `update_native/deltas.json` holds two kinds of entry. The keys whose reason names 95.3-02 are exactly
/// the case [`DELTAS`] replays through the copy table; every other key names a 90.5-03 behaviour change
/// (re-recorded by hand, not in [`DELTAS`]), opens its reason with `90.5-03 (todo ` and names a recorded
/// case.
#[test]
fn the_documented_update_native_deltas_are_the_running_refusal_and_the_905_03_entries() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(GOLDEN_ROOT)
        .join("update_native")
        .join("deltas.json");
    let text = fs::read_to_string(&path).expect("update_native/deltas.json exists");
    let deltas: Value = serde_json::from_str(&text).expect("deltas.json is JSON");
    let deltas = deltas.as_object().expect("deltas.json is an object");
    let (cases, _) = load_family("update_native").expect("golden/update_native loads");
    let mut named: Vec<&str> = Vec::new();
    for (case, reason) in deltas {
        let reason = reason.as_str().expect("a delta reason is text");
        if reason.contains("95.3-02") {
            assert!(reason.len() > 80, "{case}: a delta carries its reason");
            named.push(case.as_str());
        } else {
            assert!(
                reason.starts_with("90.5-03 (todo ") && reason.len() > 80,
                "{case}: a delta names 95.3-02 or opens with `90.5-03 (todo `, with a reason"
            );
            assert!(
                cases.iter().any(|c| &c.id == case),
                "{case}: a 90.5-03 delta names a recorded case"
            );
        }
    }
    named.sort_unstable();
    assert_eq!(named, DELTAS.to_vec());
}

/// A deltas entry that names a case that does not differ fails: replayed against the first port's
/// default, each delta case must produce a difference.
#[test]
fn every_documented_delta_case_differs_from_its_recording() {
    let (cases, _) = load_family("update_native").expect("golden/update_native loads");
    for id in DELTAS {
        let case = cases
            .iter()
            .find(|c| c.id == id)
            .unwrap_or_else(|| panic!("{id} is recorded"));
        assert!(
            !replay_as(case, false).is_empty(),
            "{id}: its delta names a difference the Rust no longer shows"
        );
    }
}

/// [`UpdateOwner`] with the owner entry the running refusal reads replaced.
struct EntryOwner {
    inner: UpdateOwner,
    entry: Option<Value>,
}

impl LibOwner for EntryOwner {
    fn op(&self, op: &str, args: Value) -> Result<Value, String> {
        self.inner.op(op, args)
    }
    fn entry(&self, _app_id: &str) -> Option<Value> {
        self.entry.clone()
    }
    fn update_state(&self, app_id: &str) -> Option<Value> {
        self.inner.update_state(app_id)
    }
}

/// The running refusal of `update_native--running-refusal`, rendered through the shipped en catalogue,
/// with `entry` as the owner's library entry for the running game.
fn refusal_through_en(entry: Option<Value>) -> String {
    error_through_en(DELTAS[0], entry)
}

/// The error `case_id`'s step answers, rendered through the shipped en catalogue, with `entry` as the
/// owner's library entry for the game.
fn error_through_en(case_id: &str, entry: Option<Value>) -> String {
    let (cases, _) = load_family("update_native").expect("golden/update_native loads");
    let case = cases
        .iter()
        .find(|c| c.id == case_id)
        .expect("the case is recorded");
    let home = FakeHome::for_case(case);
    let scripted = Scripted::new(case, &home);
    let helper = HelperPort::new(scripted.clone(), &home, HELPER);
    let mut ctx = build_ctx(case, &scripted, &home);
    ctx.owner = Arc::new(EntryOwner {
        inner: UpdateOwner {
            inner: scripted.clone(),
        },
        entry,
    });
    ctx.helper = helper.clone();
    let locales = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../public/locales");
    ctx.catalog = Arc::new(Catalog::load(&locales, "en"));
    let settings = settings_for(case, &home);
    let step = &case.steps()[0];
    scripted.begin(step);
    helper.begin(step);
    let args = UpdateNativeArgs::decode(step.input()).expect("the input decodes");
    let result = update_registered_game(&ctx, &settings, &args);
    assert_eq!(result["status"], "error", "{result}");
    result["error"]
        .as_str()
        .expect("a refusal carries its copy")
        .to_string()
}

/// 90.5-03: an update with no install record answers the keyed `noManifest` copy, named for the game.
#[test]
fn no_manifest_refusal_renders_through_en() {
    let copy = error_through_en(
        "update_native--no-acf-hands-off",
        Some(json!({ "app_name": "730", "title": "Oracle Game 730" })),
    );
    assert_eq!(
        copy,
        "Steam has no install record for Oracle Game 730, so it can't be updated. Verify or reinstall the game."
    );
}

#[test]
fn the_running_refusal_names_the_owner_entry_title() {
    let copy = refusal_through_en(Some(json!({ "app_name": "730", "title": "Oracle Game" })));
    assert_eq!(copy, "Quit Oracle Game before updating it.");
}

#[test]
fn a_running_refusal_without_a_title_names_the_app_id() {
    assert_eq!(refusal_through_en(None), "Quit 730 before updating it.");
    assert_eq!(
        refusal_through_en(Some(json!({ "app_name": "730" }))),
        "Quit 730 before updating it."
    );
}

/// OD-H (95.3-02): the free-disk probe is public, so the bridge crate can call it in process. A
/// function-pointer binding is a compile-time check of the path and the signature.
#[test]
fn the_free_disk_probe_is_callable_from_another_crate() {
    let probe: fn(&gamelib_steaminstall::ports::InstallCtx, &Path) -> Option<f64> =
        gamelib_steaminstall::update_info::disk_free_bytes;
    let _ = probe;
}

/// The refusal is value text (T-95.3-04): `&`, `'` and `<` are placed as given, never HTML-escaped.
#[test]
fn a_title_with_markup_characters_is_rendered_as_given() {
    let copy = refusal_through_en(Some(
        json!({ "app_name": "730", "title": "Fish & O'Neil <3" }),
    ));
    assert_eq!(copy, "Quit Fish & O'Neil <3 before updating it.");
}
