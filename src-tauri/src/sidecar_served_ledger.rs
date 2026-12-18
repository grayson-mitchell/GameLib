//! The sidecar-served ledger (Phase 98-13): every renderer channel the Node sidecar still answers, and
//! the sub-phase that takes it.
//!
//! A renderer channel is sidecar-served when it is in `RENDERER_CHANNELS` and in neither
//! `NATIVE_INVOKE_CHANNELS` nor `NATIVE_SEND_CHANNELS`. After Phase 98 that set is exactly the 57
//! channels below, each owned by one of the four remaining sub-phases (98.1 settings, wine and
//! shortcuts, 98.2 launch and library, 98.3 Steam install, 98.4 app shell). Each later sub-phase deletes
//! the rows for the channels it makes native (the equality test fails until it does, and fails the other
//! way if a channel falls off the contract unannounced); 98.4 leaves the ledger empty, which is its close
//! condition. No channel of a Phase 98 family (the 43 made native and the 5 deleted here) is on it.
//!
//! Test-only: nothing in this module ships.

/// `(channel, owning sub-phase)`, grouped by owner then sorted by channel.
pub(crate) const SIDECAR_SERVED: &[(&str, &str)] = &[
    ("addShortcut", "98.1"),
    ("addToSteam", "98.1"),
    ("callTool", "98.1"),
    ("changeLanguage", "98.1"),
    ("changeTrayColor", "98.1"),
    ("getAchievements", "98.1"),
    ("getCrossoverIndex", "98.1"),
    ("getEngineState", "98.1"),
    ("getGameSettings", "98.1"),
    ("getLegendaryVersion", "98.1"),
    ("getPlaytimeFromRunner", "98.1"),
    ("getRunsForMeMap", "98.1"),
    ("hasExecutable", "98.1"),
    ("isAddedToSteam", "98.1"),
    ("removeFromSteam", "98.1"),
    ("removeShortcut", "98.1"),
    ("requestAppSettings", "98.1"),
    ("requestGameSettings", "98.1"),
    ("runWineCommand", "98.1"),
    ("runWineCommandForGame", "98.1"),
    ("setRunsForMe", "98.1"),
    ("setSetting", "98.1"),
    ("shortcutsExists", "98.1"),
    ("showUpdateSetting", "98.1"),
    ("syncSaves", "98.1"),
    ("toggleDXVK", "98.1"),
    ("toggleDXVKNVAPI", "98.1"),
    ("toggleVKD3D", "98.1"),
    ("winetricksApply", "98.1"),
    ("winetricksAvailable", "98.1"),
    ("winetricksInstalled", "98.1"),
    ("writeConfig", "98.1"),
    ("abort", "98.2"),
    ("checkGameUpdates", "98.2"),
    ("clearAchievementCache", "98.2"),
    ("clearCache", "98.2"),
    ("importGame", "98.2"),
    ("launch", "98.2"),
    ("moveInstall", "98.2"),
    ("refreshLibrary", "98.2"),
    ("resetHeroic", "98.2"),
    ("steamDirectLaunchVerdict", "98.2"),
    ("steamLaunchWithoutSteamOnce", "98.2"),
    ("steamPlayHere", "98.2"),
    ("uninstall", "98.2"),
    ("getSteamInstallSize", "98.3"),
    ("kill", "98.3"),
    ("repair", "98.3"),
    ("setSteamBridgeUserRoute", "98.3"),
    ("steamRemoveAllCopies", "98.3"),
    ("frontendReady", "98.4"),
    ("getCurrentChangelog", "98.4"),
    ("getLatestReleases", "98.4"),
    ("getLoginBackground", "98.4"),
    ("oauthCaptureLogin", "98.4"),
    ("processShortcut", "98.4"),
    ("quit", "98.4"),
];

/// The sub-phases that may own a sidecar-served channel.
const OWNERS: &[&str] = &["98.1", "98.2", "98.3", "98.4"];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ipc_contract::{NATIVE_INVOKE_CHANNELS, NATIVE_SEND_CHANNELS, RENDERER_CHANNELS};
    use std::collections::BTreeSet;

    /// The channels the contract says the sidecar still serves.
    fn served_by_contract() -> BTreeSet<&'static str> {
        RENDERER_CHANNELS
            .iter()
            .copied()
            .filter(|c| !NATIVE_INVOKE_CHANNELS.contains(c) && !NATIVE_SEND_CHANNELS.contains(c))
            .collect()
    }

    /// `Ok` when `ledger` names exactly `served`; otherwise both directions of the difference.
    fn equality(
        ledger: &[(&'static str, &'static str)],
        served: &BTreeSet<&'static str>,
    ) -> Result<(), String> {
        let listed: BTreeSet<&str> = ledger.iter().map(|(c, _)| *c).collect();
        let unowned: Vec<&&str> = served.difference(&listed).collect();
        let stale: Vec<&&str> = listed.difference(served).collect();
        if unowned.is_empty() && stale.is_empty() {
            Ok(())
        } else {
            Err(format!(
                "sidecar-served but not on the ledger (give it an owner): {unowned:?}; on the ledger but no longer sidecar-served (delete the row): {stale:?}"
            ))
        }
    }

    #[test]
    fn the_ledger_is_exactly_the_channels_the_contract_leaves_on_the_sidecar() {
        if let Err(why) = equality(SIDECAR_SERVED, &served_by_contract()) {
            panic!("{why}");
        }
    }

    #[test]
    fn every_owner_is_a_remaining_sub_phase() {
        for (channel, owner) in SIDECAR_SERVED {
            assert!(
                OWNERS.contains(owner),
                "{channel} is owned by {owner:?}, not one of {OWNERS:?}"
            );
        }
    }

    #[test]
    fn no_channel_is_listed_twice() {
        let mut seen = BTreeSet::new();
        for (channel, _) in SIDECAR_SERVED {
            assert!(seen.insert(*channel), "{channel} is on the ledger twice");
        }
    }

    #[test]
    fn the_d08_and_d13_channels_are_on_the_ledger_with_their_owners() {
        let owner = |name: &str| {
            SIDECAR_SERVED
                .iter()
                .find(|(c, _)| *c == name)
                .map(|(_, o)| *o)
        };
        // D-08: release check, changelog, login background and the frontend-ready handshake are 98.4,
        // Reset GameLib is 98.2. D-13: Steam Move and Verify (kill, repair) are ported by 98.3.
        for name in [
            "getLatestReleases",
            "getCurrentChangelog",
            "getLoginBackground",
            "frontendReady",
        ] {
            assert_eq!(owner(name), Some("98.4"), "{name}");
        }
        assert_eq!(owner("resetHeroic"), Some("98.2"));
        for name in ["kill", "repair"] {
            assert_eq!(owner(name), Some("98.3"), "{name}");
        }
    }

    /// A ledger that still lists a channel Phase 98 made native must fail, or the equality could not.
    #[test]
    fn a_planted_phase_98_channel_fails_the_equality() {
        assert!(NATIVE_INVOKE_CHANNELS.contains(&"clipboardReadText"));
        let mut planted: Vec<(&'static str, &'static str)> = SIDECAR_SERVED.to_vec();
        planted.push(("clipboardReadText", "98.1"));
        let verdict = equality(&planted, &served_by_contract());
        let why = verdict.expect_err("a native channel on the ledger must fail the equality");
        assert!(why.contains("clipboardReadText"), "{why}");
    }

    /// And a ledger missing a still-served channel fails the other way.
    #[test]
    fn a_dropped_channel_fails_the_equality() {
        let dropped: Vec<(&'static str, &'static str)> = SIDECAR_SERVED
            .iter()
            .copied()
            .filter(|(c, _)| *c != "launch")
            .collect();
        let why = equality(&dropped, &served_by_contract())
            .expect_err("a served channel missing from the ledger must fail the equality");
        assert!(why.contains("launch"), "{why}");
    }
}
