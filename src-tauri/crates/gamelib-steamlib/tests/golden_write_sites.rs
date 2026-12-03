//! Replays the install-group write sites of `golden/write_sites` against the owner: `forceUninstall`
//! (site 4, `install_clear`), `markBridgeGameInstalled` (site 5, `bridge_installed`) and
//! `markBridgeGameUninstalled` (site 6, `bridge_uninstalled`), each with an existing and an absent entry.
//! The entry, the pushes and the bytes of the files are compared; an absent entry is never fabricated.
//!
//! `pollUninstallOnce` (site 14) is `Owner::uninstall_observe`: its eleven cases replay below, each over a
//! reader scripted with the manifest states the oracle scripted, and compare the entry, the pushes, the
//! status and the notification in order, and the bytes of the three store files.
//!
//! The other sites of the slice belong to the plans that port their groups: `findGameInfo` (3) and the
//! known-fix seed (7, 8 mac_arch).
//!
//! A case or rule named in `write_sites/deltas.json` is a deliberate fix of a TS quirk (quick 261203-qap):
//! its expectation is derived here from the recordings, never written by hand, and the recordings stay as
//! the TypeScript wrote them. The recorder (`steamLibWriteSites.oracle.test.ts`) was deleted in 89-19, so no
//! case is ever re-recorded: `deltas.json` is the record of each difference.

mod common;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use common::*;
use gamelib_steamlib::groups::AcfSource;
use gamelib_steamlib::owner::HostPlatform;
use gamelib_steamlib::persist::PersistClass;
use gamelib_steamlib::reconcile::{InstalledMap, ReconcileFs};
use gamelib_steampoll::acf_state::{AcfState, PollRoots};
use gamelib_store::json::Json;
use serde_json::Value;
use tokio::runtime::Handle;

const APP: &str = "1000";
const SITES: [&str; 3] = [
    "forceUninstall",
    "markBridgeGameInstalled",
    "markBridgeGameUninstalled",
];

/// The keys of `write_sites/deltas.json` this file's replays account for (quick 261203-qap).
const DELTAS: [&str; 1] = [NO_ENTRY];

/// Todo (b): every root confirmed absent and no entry. The TS sent `done` and an untitled
/// `notify.uninstalled`; the owner sends the status alone.
const NO_ENTRY: &str = "write_sites--poll-uninstall-native-no-entry";

#[tokio::test]
async fn golden_write_sites_install_group_cases_replay_entry_pushes_and_bytes() {
    let cases = slice_cases("write_sites");
    let (count, floor) = manifest("write_sites");
    assert_eq!(cases.len() as u64, count);
    assert!(cases.len() as u64 >= floor);
    let mut compared = 0;
    for (id, case) in &cases {
        let steps = jarr(case, "steps");
        let site = jstr(steps[0].get("input").expect("input"), "site");
        if !SITES.contains(&site) {
            continue;
        }
        let fx = Fixture::new(HostPlatform::Mac);
        let (library, synced_at) = seed_of(case);
        fx.seed(&library, synced_at);
        let owner = fx.open(Handle::current());
        for (n, step) in steps.iter().enumerate() {
            let input = step.get("input").expect("input");
            match jstr(input, "site") {
                "forceUninstall" => {
                    owner.install_clear(APP, PersistClass::Coalesced);
                }
                "markBridgeGameInstalled" => {
                    owner.bridge_installed(
                        APP,
                        jstr(input, "installPath"),
                        PersistClass::Coalesced,
                    );
                }
                "markBridgeGameUninstalled" => {
                    owner.bridge_uninstalled(APP, PersistClass::Coalesced);
                }
                other => panic!("{id}: {other}"),
            }
            assert!(
                owner.flush(Duration::from_secs(10)),
                "{id}: step {n}: flush"
            );

            let want_after = match step.get("entryAfter").expect("entryAfter") {
                Json::Null => None,
                other => Some(other.clone()),
            };
            assert_eq!(owner.get(APP), want_after, "{id}: step {n}: entry");

            let want_emits: Vec<(String, Vec<Value>)> = jarr(step, "emits")
                .iter()
                .map(|e| {
                    (
                        jstr(e, "channel").to_string(),
                        jarr(e, "args").iter().map(Json::to_value).collect(),
                    )
                })
                .collect();
            assert_eq!(
                fx.recording.take_emits(),
                want_emits,
                "{id}: step {n}: pushes"
            );

            let sha = step.get("fileSha256").expect("fileSha256");
            for name in ["steam_library", "steam_sync"] {
                assert_eq!(
                    fx.file_text(name).map(|t| sha256_hex(&t)),
                    jopt_str(sha, name).map(str::to_string),
                    "{id}: step {n}: bytes of {name}"
                );
            }
        }
        compared += 1;
    }
    assert_eq!(
        compared, 6,
        "force-uninstall, bridge-installed and bridge-uninstalled, each twice"
    );
    report(&format!("golden write_sites(install): compared {compared}"));
}

// ---------------------------------------------------------------------------------------------
// pollUninstallOnce (site 14): Owner::uninstall_observe
// ---------------------------------------------------------------------------------------------

/// The manifest states the oracle scripted for one case, by source; a source it did not script is absent.
struct ScriptedStates {
    states: HashMap<&'static str, AcfState>,
}

impl ScriptedStates {
    fn from_input(input: &Json) -> ScriptedStates {
        let mut states = HashMap::new();
        if let Some(Json::Obj(acf)) = input.get("acf") {
            for (source, state) in acf.iter() {
                let key = match source.as_str() {
                    "native" => "native",
                    "bottle" => "bottle",
                    "bridge" => "bridge",
                    other => panic!("an unknown source {other}"),
                };
                let state: AcfState =
                    serde_json::from_value(state.to_value()).expect("a recorded manifest state");
                states.insert(key, state);
            }
        }
        ScriptedStates { states }
    }
}

impl ReconcileFs for ScriptedStates {
    fn installed(&self, _: &PollRoots, _: AcfSource) -> Result<InstalledMap, String> {
        panic!("an uninstall observation reads no install map");
    }
    fn downloading(&self, _: &PollRoots) -> Option<Vec<String>> {
        panic!("an uninstall observation scans nothing");
    }
    fn breadcrumb_installed(&self, _: &str, _: &str) -> bool {
        panic!("an uninstall observation checks no breadcrumb");
    }
    fn read_state(&self, _: &PollRoots, _: &str, source: AcfSource) -> AcfState {
        let key = match source {
            AcfSource::Native => "native",
            AcfSource::Bottle => "bottle",
            AcfSource::Bridge => "bridge",
        };
        self.states.get(key).cloned().unwrap_or(AcfState::Absent)
    }
}

/// The value writes (not the `__timestamp.` frames of the same write) the TS made to one store.
fn ts_value_writes(step: &Json, store: &str) -> usize {
    jarr(step, "storeWrites")
        .iter()
        .filter(|w| jstr(w, "store") == store && !jstr(w, "key").starts_with("__timestamp."))
        .count()
}

#[tokio::test]
async fn golden_write_sites_uninstall_cases_replay_entry_pushes_notifications_and_bytes() {
    let cases = slice_cases("write_sites");
    let expected = cases
        .iter()
        .filter(|(id, _)| id.starts_with("write_sites--poll-uninstall-"))
        .count();
    let mut compared = 0;
    for (id, case) in &cases {
        let step = &jarr(case, "steps")[0];
        let input = step.get("input").expect("input");
        if jstr(input, "site") != "pollUninstallOnce" {
            continue;
        }
        assert_eq!(jarr(case, "steps").len(), 1, "{id}: one observation");

        let counts = Arc::new(Counts::default());
        let fx = Fixture::with_host(counting_host(&counts), HostPlatform::Mac);
        let (library, synced_at) = seed_of(case);
        fx.seed(&library, synced_at);
        let metadata = seed_metadata_of(case);
        if !metadata.is_empty() {
            fx.seed_metadata(&metadata);
        }
        let before = ["steam_library", "steam_sync", "steam_metadata"]
            .map(|name| (name, fx.file_text(name)));
        counts.reset();
        let timeline = Timeline::new(HostPlatform::Mac);
        let owner = fx.open_with_host(Handle::current(), timeline.clone());

        let source = AcfSource::parse(jstr(input, "source"));
        let roots = PollRoots {
            steam_root: "<HOME>/Steam".to_string(),
            bottle_steamapps_root: Some("/fake/bottle/steamapps".to_string()),
            bridge_steamapps_root: Some("/fake/bridge/steamapps".to_string()),
        };
        // Not allowlisted, so not bridge-authoritative: the oracle's cases never set it.
        let bridge_authoritative = owner.is_bridge_authoritative(APP, false);
        assert!(!bridge_authoritative);
        let fs = ScriptedStates::from_input(input);
        owner.uninstall_observe_with(&fs, APP, source, &roots, bridge_authoritative);
        assert!(owner.flush(Duration::from_secs(10)), "{id}: flush");

        let want_after = match step.get("entryAfter").expect("entryAfter") {
            Json::Null => None,
            other => Some(other.clone()),
        };
        assert_eq!(owner.get(APP), want_after, "{id}: entry");
        let recorded = golden_events(step);
        let want_events = if id == NO_ENTRY {
            // Quick 261203-qap, todo (b): the recorded untitled "Game Uninstalled" is not sent. The recording
            // held exactly that one notification, so the delta cannot pass vacuously.
            let shows: Vec<&Vec<Value>> = recorded
                .iter()
                .filter(|(c, _)| c == "notification:show")
                .map(|(_, args)| args)
                .collect();
            assert_eq!(
                shows,
                [&vec![
                    serde_json::json!({"title": "", "body": "notify.uninstalled"})
                ]],
                "{id}: the recording held one untitled uninstalled toast"
            );
            recorded
                .into_iter()
                .filter(|(c, _)| c != "notification:show")
                .collect()
        } else {
            recorded
        };
        assert_eq!(
            timeline.take(),
            want_events,
            "{id}: pushes, status and notification in order"
        );

        let sha = step.get("fileSha256").expect("fileSha256");
        for name in ["steam_library", "steam_sync", "steam_metadata"] {
            let now = fx.file_text(name);
            assert_eq!(
                now.as_deref().map(sha256_hex),
                jopt_str(sha, name).map(str::to_string),
                "{id}: bytes of {name}"
            );
            let was = before
                .iter()
                .find(|(n, _)| *n == name)
                .expect("before")
                .1
                .clone();
            let want_writes = if now == was {
                0
            } else {
                ts_value_writes(step, &format!("store_cache/{name}")).min(1)
            };
            assert_eq!(counts.of(name), want_writes, "{id}: writes of {name}");
        }

        // The oracle's TS threw (a size `Number()` cannot read): nothing happened, and the owner says so once.
        let threw = step.get("reply").is_some_and(|r| r.get("threw").is_some());
        if threw {
            assert!(
                timeline
                    .log_lines()
                    .iter()
                    .filter(|l| l.contains(APP))
                    .count()
                    == 1,
                "{id}: one log line for the throw: {:?}",
                timeline.log_lines()
            );
        }
        compared += 1;
    }
    assert_eq!(
        compared, expected,
        "every poll-uninstall case is replayed (a case with another site name would be skipped)"
    );
    assert_eq!(compared, 11, "the recorded poll-uninstall cases");
    report(&format!(
        "golden write_sites(uninstall): compared {compared}"
    ));
}

#[tokio::test]
async fn a_confirmed_absent_bottle_clears_the_forced_windows_flag_and_nothing_else() {
    let cases = slice_cases("write_sites");
    let (_, case) = cases
        .iter()
        .find(|(id, _)| id == "write_sites--poll-uninstall-forced-windows-cleared")
        .expect("the case is recorded");
    let fx = Fixture::new(HostPlatform::Mac);
    let (library, synced_at) = seed_of(case);
    fx.seed(&library, synced_at);
    fx.seed_metadata(&seed_metadata_of(case));
    let owner = fx.open(Handle::current());
    let keys = |m: &Json| match m {
        Json::Obj(o) => o.iter().map(|(k, _)| k.clone()).collect::<Vec<_>>(),
        other => panic!("not an object: {other:?}"),
    };
    let before = owner.metadata_entry(APP).expect("seeded");
    assert_eq!(
        before.get("forcedWindowsViaBottle"),
        Some(&Json::Bool(true))
    );
    let roots = PollRoots {
        steam_root: "<HOME>/Steam".to_string(),
        bottle_steamapps_root: Some("/fake/bottle/steamapps".to_string()),
        bridge_steamapps_root: None,
    };
    let fs = ScriptedStates {
        states: HashMap::new(),
    };
    owner.uninstall_observe_with(&fs, APP, AcfSource::Bottle, &roots, false);
    let after = owner.metadata_entry(APP).expect("still there");
    assert_eq!(
        after.get("forcedWindowsViaBottle"),
        Some(&Json::Bool(false)),
        "the flag is false, not removed"
    );
    assert_eq!(
        keys(&after),
        keys(&before),
        "the other keys are in place and in order"
    );
    for key in ["art_cover", "art_square", "extra"] {
        assert_eq!(after.get(key), before.get(key), "{key} is untouched");
    }

    // A flag that is already false, or absent, is not written again; a native source never touches it.
    let writes = {
        let counts = Arc::new(Counts::default());
        let fx = Fixture::with_host(counting_host(&counts), HostPlatform::Mac);
        fx.seed(&library, synced_at);
        fx.seed_metadata(&[(
            APP.to_string(),
            parse_text(r#"{"art_cover":"","forcedWindowsViaBottle":false}"#),
        )]);
        counts.reset();
        let owner = fx.open(Handle::current());
        owner.uninstall_observe_with(&fs, APP, AcfSource::Bottle, &roots, false);
        counts.of("steam_metadata")
    };
    assert_eq!(writes, 0, "false stays false without a write");

    let native = {
        let fx = Fixture::new(HostPlatform::Mac);
        fx.seed(&library, synced_at);
        fx.seed_metadata(&seed_metadata_of(case));
        let owner = fx.open(Handle::current());
        owner.uninstall_observe_with(&fs, APP, AcfSource::Native, &roots, false);
        owner.metadata_entry(APP).expect("seeded")
    };
    assert_eq!(
        native.get("forcedWindowsViaBottle"),
        Some(&Json::Bool(true)),
        "only a bottle or bridge source clears it"
    );
}

#[test]
fn the_documented_deltas_are_exactly_those_this_replay_treats_differently() {
    let want: std::collections::BTreeSet<String> = DELTAS.iter().map(|s| s.to_string()).collect();
    assert_eq!(delta_ids("write_sites"), want);
    let case_ids: std::collections::BTreeSet<String> = slice_cases("write_sites")
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    let deltas = parse_file(&golden_dir("write_sites").join("deltas.json"));
    for id in &want {
        if id.starts_with("write_sites--") {
            assert!(case_ids.contains(id), "{id}: a recorded case");
        } else {
            assert!(!case_ids.contains(id), "{id}: a rule, not a case id");
        }
        // Each names its reason in words: a delta without one is a difference nobody explained.
        let reason = deltas.get(id).and_then(Json::as_str).unwrap_or_default();
        assert!(reason.len() > 150, "{id}: a delta carries its reason");
        assert!(reason.contains("261203-qap"), "{id}: names the quick task");
        assert!(
            !reason.contains("/Users/") && !reason.contains("C:\\Users"),
            "{id}: no local path"
        );
    }
}
