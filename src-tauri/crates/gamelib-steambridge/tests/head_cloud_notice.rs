//! The Steam Cloud notices of a launch (261230-vn4, D-02): each verdict is one toast or none, the bridge route says
//! cloud is off, the DRM route only that the saves may be old, and every word is in the English catalogue as written
//! inline. The end-to-end half runs `head::run` over one recorded TCP Play with the launch op answering a verdict.
//!
//! POSIX only, as every binary over `head_rig`: the rig seeds its tree with modes and links.
#![cfg(unix)]

mod common;
mod head_ports;
mod head_rig;

use std::sync::atomic::Ordering;
use std::sync::Arc;

use common::{FakeHome, Scripted};
use gamelib_core::shutdown::Shutdown;
use gamelib_i18n::Catalog;
use gamelib_steambridge::head::notices::{notify_cloud_off, notify_drm_cloud_stale};
use gamelib_steambridge::head::run::{run, HeadOptions};
use gamelib_steambridge::helper::cloud_sync::{CloudOff, CloudVerdict, HasCloud};
use head_ports::ReplayNoticePorts;
use serde_json::{json, Value};

const APP: &str = "206060";

const OFF_TITLE: &str = "Steam Cloud is off this time";
const OFF_BODY: &str =
    "The game is running without Steam Cloud this time. New saves will not reach the cloud, and a game that only saves there may not save at all.";
const STALE_TITLE: &str = "Your saves may be out of date";
const STALE_BODY: &str = "GameLib could not get your latest Steam Cloud saves before the game started. Check that your save is the one you expect.";
const CONFLICT: &str = "Steam has a different save in the cloud. Open Steam to sort it out.";

const REASONS: [CloudOff; 12] = [
    CloudOff::CloudDisabled,
    CloudOff::Conflict,
    CloudOff::NotSynced,
    CloudOff::Refused,
    CloudOff::Timeout,
    CloudOff::Unavailable,
    CloudOff::NoAnswer,
    CloudOff::Offline,
    CloudOff::NotMacos,
    CloudOff::HelperMissing,
    CloudOff::IdentityOnly,
    CloudOff::NotAsked,
];

type Notify = fn(&ReplayNoticePorts, CloudVerdict);

fn bridge(ports: &ReplayNoticePorts, verdict: CloudVerdict) {
    notify_cloud_off(ports, APP, verdict);
}

fn drm(ports: &ReplayNoticePorts, verdict: CloudVerdict) {
    notify_drm_cloud_stale(ports, APP, verdict);
}

/// The toasts one call of `notify` sends over `catalog`.
fn toasts(catalog: Catalog, notify: Notify, verdict: CloudVerdict) -> Vec<Value> {
    let case = head_rig::case_named(head_rig::TRACER);
    let home = FakeHome::for_case(&case);
    let scripted = Scripted::new(&case, &home);
    let ports = ReplayNoticePorts::new(Arc::clone(&scripted), catalog, "Fixture".to_string());
    notify(&ports, verdict);
    scripted.notifies()
}

fn catalogs() -> [Catalog; 2] {
    let locales = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../public/locales");
    [Catalog::default(), Catalog::load(&locales, "en")]
}

#[test]
fn each_verdict_is_one_notice_or_none_on_both_routes() {
    let routes: [(Notify, &str, &str); 2] = [
        (bridge, OFF_TITLE, OFF_BODY),
        (drm, STALE_TITLE, STALE_BODY),
    ];
    for (notify, title, body) in routes {
        for catalog in catalogs() {
            for reason in REASONS {
                for has_cloud in [HasCloud::Yes, HasCloud::No, HasCloud::Unknown] {
                    let got = toasts(
                        catalog.clone(),
                        notify,
                        CloudVerdict::Off { reason, has_cloud },
                    );
                    let failed_to_run = matches!(
                        reason,
                        CloudOff::Unavailable | CloudOff::NoAnswer | CloudOff::HelperMissing
                    );
                    let told = match has_cloud {
                        HasCloud::Yes => reason != CloudOff::CloudDisabled,
                        HasCloud::No => false,
                        HasCloud::Unknown => failed_to_run,
                    };
                    let want = if !told {
                        vec![]
                    } else if reason == CloudOff::Conflict {
                        vec![json!({ "title": title, "body": format!("{body} {CONFLICT}") })]
                    } else {
                        vec![json!({ "title": title, "body": body })]
                    };
                    assert_eq!(got, want, "{reason:?} has_cloud={has_cloud:?}");
                }
            }
            for has_cloud in [HasCloud::Yes, HasCloud::No, HasCloud::Unknown] {
                let ready = CloudVerdict::Ready { has_cloud };
                assert_eq!(toasts(catalog.clone(), notify, ready), Vec::<Value>::new());
            }
        }
    }
}

/// A lasting failure does not toast on every launch; a game known to keep saves in the cloud is told every time.
#[test]
fn a_game_nobody_knows_about_is_told_once_per_app_run() {
    let case = head_rig::case_named(head_rig::TRACER);
    let home = FakeHome::for_case(&case);
    let scripted = Scripted::new(&case, &home);
    let ports = ReplayNoticePorts::new(
        Arc::clone(&scripted),
        Catalog::default(),
        "Fixture".to_string(),
    );
    let unknown = CloudVerdict::off(CloudOff::Unavailable);
    notify_cloud_off(&ports, APP, unknown);
    notify_cloud_off(&ports, APP, unknown);
    notify_drm_cloud_stale(&ports, APP, CloudVerdict::off(CloudOff::NoAnswer));
    assert_eq!(scripted.notifies().len(), 1, "one per game, either route");
    notify_cloud_off(&ports, "620", unknown);
    assert_eq!(scripted.notifies().len(), 2, "another game has its own");
    let known = CloudVerdict::Off {
        reason: CloudOff::Unavailable,
        has_cloud: HasCloud::Yes,
    };
    notify_cloud_off(&ports, APP, known);
    notify_cloud_off(&ports, APP, known);
    assert_eq!(scripted.notifies().len(), 4);
}

/// One recorded TCP Play with the launch op answering `verdict`: the cloud toasts it ends with.
fn play(verdict: CloudVerdict, refuse: bool) -> (bool, Vec<Value>) {
    let case = head_rig::case_named(head_rig::TRACER);
    let rig = head_rig::rig(&case, Shutdown::new());
    *rig.ops.switches.cloud.lock().expect("switch") = Some(verdict);
    rig.ops
        .switches
        .refuse_launch
        .store(refuse, Ordering::SeqCst);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime");
    let outcome = runtime.block_on(run(&rig.ctx, &rig.app_id, HeadOptions::default()));
    let cloud = rig
        .scripted
        .notifies()
        .into_iter()
        .filter(|n| {
            n["title"]
                .as_str()
                .is_some_and(|t| t.starts_with("gamelib:steam.bridge.cloud"))
        })
        .collect();
    (outcome.started(), cloud)
}

#[test]
fn a_started_bridged_game_with_cloud_off_is_told_once() {
    let off = CloudVerdict::Off {
        reason: CloudOff::NotSynced,
        has_cloud: HasCloud::Yes,
    };
    assert_eq!(
        play(off, false),
        (
            true,
            vec![json!({
                "title": "gamelib:steam.bridge.cloudOff.title",
                "body": "gamelib:steam.bridge.cloudOff.body"
            })]
        )
    );
    assert_eq!(
        play(
            CloudVerdict::Ready {
                has_cloud: HasCloud::Yes
            },
            false
        ),
        (true, vec![])
    );
    assert_eq!(play(off, true), (false, vec![]), "no game, no notice");
}
