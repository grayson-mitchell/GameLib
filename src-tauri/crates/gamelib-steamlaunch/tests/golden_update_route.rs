//! The `update_route` golden family replayed through the Rust update op (90.2-18).
//!
//! Every case of `steamLaunchUpdateRoute.oracle.test.ts` is one `update` step of `SteamGame.update`. The
//! replay runs [`update_route::update`] over the case's seed (the settings, the bridge bottle files) with
//! the recorded Rust calls scripted (the auth note, the native ACF read, the hand-off to Steam), then plays
//! the TS half of a bridge answer: the stubbed `updateBridgeGame` the oracle named, with the options the TS
//! hands it. The step's `result` (`{ answer, terminal }`) must match, every recorded call must have been
//! made with its recorded arguments and nothing else, and the op never sleeps. Error text renders through a
//! catalog that echoes its keys, as the oracle's uninitialised i18next did.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use common::{build_ctx, load_family, report, FakeHome, GoldenCase, Scripted};
use gamelib_i18n::Catalog;
use gamelib_steamlaunch::direct::{KnownFixDrm, SteamBottle};
use gamelib_steamlaunch::install_route;
use gamelib_steamlaunch::ports::LaunchCtx;
use gamelib_steamlaunch::route::{
    AuthLease, BottleMonitors, LeaseRelease, RouteHost, SteamBottleFacts,
};
use gamelib_steamlaunch::update_route::{self, UpdateAnswer};
use serde_json::{json, Map, Value};

/// The floor the replay carries (the family's MANIFEST floor).
const UPDATE_FLOOR: usize = 10;

/// The error keys the update op renders.
const CATALOG_KEYS: [&str; 3] = [
    install_route::ERROR_GENERIC,
    update_route::ERROR_OPT_IN_STEAM_MANAGED,
    update_route::ERROR_NOT_BRIDGE_OR_NATIVE,
];

/// A catalog whose every key the op uses renders as itself (`<ns>:<key>`).
fn key_echo_catalog(home: &FakeHome) -> Catalog {
    let locales = home.path().join("locales");
    let mut namespaces: Map<String, Value> = Map::new();
    for full in CATALOG_KEYS {
        let (ns, key) = full.split_once(':').expect("a namespaced key");
        let mut node = namespaces
            .entry(ns.to_string())
            .or_insert_with(|| json!({}));
        let parts: Vec<&str> = key.split('.').collect();
        for part in &parts[..parts.len() - 1] {
            node = node
                .as_object_mut()
                .expect("a namespace node")
                .entry(part.to_string())
                .or_insert_with(|| json!({}));
        }
        node[parts[parts.len() - 1]] = json!(full);
    }
    let en = locales.join("en");
    fs::create_dir_all(&en).expect("create the catalog dir");
    for (ns, doc) in namespaces {
        fs::write(en.join(format!("{ns}.json")), doc.to_string()).expect("write a catalog");
    }
    Catalog::load(Path::new(&locales), "en")
}

/// No known fix, no stored Steam bottle name (the oracle's bottle is the default `GameLibSteam`), a ready
/// bottle, no monitor and a granted lease: the update op reads none of them but the bottle name.
struct Quiet;

impl KnownFixDrm for Quiet {
    fn drm(&self, _app_id: &str) -> Result<Option<Value>, String> {
        Ok(None)
    }
}

impl SteamBottle for Quiet {
    fn stored_name(&self) -> Option<String> {
        None
    }
}

impl SteamBottleFacts for Quiet {
    fn is_ready(&self, _ctx: &LaunchCtx) -> bool {
        true
    }

    fn crossover_installed(&self, _ctx: &LaunchCtx) -> bool {
        true
    }

    fn wine_bin_hints(&self) -> Vec<String> {
        Vec::new()
    }

    fn wine_version(&self) -> Option<Value> {
        None
    }
}

impl BottleMonitors for Quiet {
    fn phase(&self, _app_id: &str) -> Option<String> {
        None
    }
}

impl AuthLease for Quiet {
    fn acquire(&self, _reason: &str, _app_id: &str) -> Result<LeaseRelease, String> {
        Ok(Box::new(|| {}))
    }
}

fn route_host() -> RouteHost {
    let quiet = Arc::new(Quiet);
    RouteHost {
        known_fix_drm: quiet.clone(),
        steam_bottle: quiet.clone(),
        bottle: quiet.clone(),
        monitors: quiet.clone(),
        lease: quiet,
        shim64_path: PathBuf::new(),
    }
}

/// The oracle's step result for the Rust answer: a bridge answer plays the TS half (the stubbed
/// `updateBridgeGame`, answering done, with the options the TS hands it).
fn step_result(answer: UpdateAnswer) -> Value {
    match answer {
        UpdateAnswer::Done(result) => json!({ "answer": result, "terminal": null }),
        UpdateAnswer::Bridge {
            unattended,
            opt_in_dlc,
        } => json!({
            "answer": { "status": "done" },
            "terminal": {
                "name": "bridge-update",
                "args": {
                    "unattended": if unattended { json!(true) } else { Value::Null },
                    "optInDlc": opt_in_dlc
                        .map(|ids| ids.iter().map(u32::to_string).collect::<Vec<_>>()),
                },
            },
        }),
    }
}

/// Replays one case's steps; answers the problems found.
fn replay_case(case: &GoldenCase) -> Vec<String> {
    let home = FakeHome::for_case(case);
    let scripted = Scripted::new(case, &home);
    let mut ctx = build_ctx(case, &scripted, &home);
    ctx.catalog = Arc::new(key_echo_catalog(&home));
    let host = route_host();
    let mut problems = Vec::new();
    for (i, step) in case.steps.iter().enumerate() {
        let at = format!("{} step {i} ({})", case.case, step.op);
        if step.op != "update" {
            problems.push(format!("{at}: not an update step"));
            continue;
        }
        scripted.begin(step);
        let app_id = step.input["appId"].as_str().unwrap_or_default();
        let args = step
            .input
            .get("overwrites")
            .cloned()
            .unwrap_or_else(|| json!({}));
        let made = home.normalise(&step_result(update_route::update(
            &ctx, &host, app_id, &args,
        )));
        if made != step.result {
            problems.push(format!(
                "{at}: result recorded {}, the Rust answered {made}",
                step.result
            ));
        }
        if !scripted.sleeps().is_empty() {
            problems.push(format!("{at}: the Rust slept; the op never waits"));
        }
        if let Err(lines) = scripted.finish() {
            problems.extend(lines.into_iter().map(|l| format!("{at}: {l}")));
        }
    }
    problems
}

/// Every `update_route` case does what the TypeScript did.
#[test]
fn every_update_route_case_does_what_the_typescript_did() {
    let only = std::env::var("GOLDEN_CASE").ok();
    let cases = load_family("update_route");
    let mut problems = Vec::new();
    let mut compared = 0;
    for case in cases
        .iter()
        .filter(|c| only.as_deref().is_none_or(|o| o == c.case))
    {
        problems.extend(replay_case(case));
        compared += 1;
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    if only.is_none() {
        assert_eq!(compared, cases.len(), "every update case ran");
        assert!(
            compared >= UPDATE_FLOOR,
            "the update cases fell below the floor: {compared} < {UPDATE_FLOOR}"
        );
    }
    report("update_route", compared, UPDATE_FLOOR);
}
