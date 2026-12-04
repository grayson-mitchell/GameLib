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
#![cfg(unix)]

mod common;
mod helper_port;

use std::sync::Arc;

use common::*;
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

/// The copies the TS rendered through i18next, with their inline defaults.
const COPIES: [(&str, &str); 1] = [(
    "gamelib:steam.update.refusedRunning",
    "Close the game before updating it.",
)];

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

/// A Rust error that is the rendered default of a recorded key is spelled as the key.
fn rekey(recorded: &Value, got: &mut Value) -> Result<(), String> {
    let (Some(want), Some(have)) = (recorded["error"].as_str(), got["error"].as_str()) else {
        return Ok(());
    };
    if let Some((_, default)) = COPIES.iter().find(|(key, _)| *key == want) {
        if have != *default {
            return Err(format!(
                "rust error {have:?} is not the rendered copy {default:?} of {want:?}"
            ));
        }
        got["error"] = json!(want);
    }
    Ok(())
}

fn replay(case: &Case) -> Vec<String> {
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
        if let Err(why) = rekey(want, &mut result) {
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
