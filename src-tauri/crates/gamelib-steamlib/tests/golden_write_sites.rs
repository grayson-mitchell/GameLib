//! Replays the install-group write sites of `golden/write_sites` against the owner: `forceUninstall`
//! (site 4, `install_clear`), `markBridgeGameInstalled` (site 5, `bridge_installed`) and
//! `markBridgeGameUninstalled` (site 6, `bridge_uninstalled`), each with an existing and an absent entry.
//! The entry, the pushes and the bytes of the files are compared; an absent entry is never fabricated.
//!
//! The other sites of the slice belong to the plans that port their groups: `findGameInfo` (3), the
//! known-fix seed (7, 8 mac_arch) and `pollUninstallOnce` (14).

mod common;

use std::time::Duration;

use common::*;
use gamelib_steamlib::owner::HostPlatform;
use gamelib_steamlib::persist::PersistClass;
use gamelib_store::json::Json;
use serde_json::Value;
use tokio::runtime::Handle;

const APP: &str = "1000";
const SITES: [&str; 3] = [
    "forceUninstall",
    "markBridgeGameInstalled",
    "markBridgeGameUninstalled",
];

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
