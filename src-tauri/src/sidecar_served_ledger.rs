//! The sidecar-served ledger (Phase 98-13): every renderer channel the Node sidecar still answers, and
//! the sub-phase that takes it.
//!
//! A renderer channel is sidecar-served when it is in `RENDERER_CHANNELS` and in neither
//! `NATIVE_INVOKE_CHANNELS` nor `NATIVE_SEND_CHANNELS`. After Phase 98 that set was 57
//! channels, each owned by one of the four remaining sub-phases (98.1 settings, wine and
//! shortcuts, 98.2 launch and library, 98.3 Steam install, 98.4 app shell). Each sub-phase deleted
//! the rows for the channels it made native (the equality test fails until it does, and fails the other
//! way if a channel falls off the contract unannounced). 98.4-10 deleted the last row, `oauthCaptureLogin`,
//! so the ledger is empty: the sidecar serves no renderer channel, which is 98.4's close condition.
//! The equality test still guards the empty ledger: a channel that reaches the sidecar unlisted fails it.
//!
//! Test-only: nothing in this module ships.

/// `(channel, owning sub-phase)`, grouped by owner then sorted by channel. Empty since 98.4-10.
pub(crate) const SIDECAR_SERVED: &[(&str, &str)] = &[
    // 98.4-10: the last row, the OAuth capture, is deleted with its channel going native. Nothing is owned by anyone.
];

/// The sub-phases that may still own a sidecar-served channel: none. A row any sub-phase owns fails
/// `every_owner_is_a_remaining_sub_phase`.
const OWNERS: &[&str] = &[];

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
        // No sub-phase remains, so the ledger and its owner list are both empty; a row would name an owner that is not on the list.
        assert!(OWNERS.is_empty(), "{OWNERS:?}");
        assert!(SIDECAR_SERVED.is_empty(), "{SIDECAR_SERVED:?}");
        for (channel, owner) in SIDECAR_SERVED {
            assert!(
                OWNERS.contains(owner),
                "{channel} is owned by {owner:?}, not one of {OWNERS:?}"
            );
        }
    }

    #[test]
    fn the_contract_leaves_no_channel_on_the_sidecar() {
        // The sidecar serves no renderer channel (98.4 SC5): every renderer channel is a native invoke or a native send.
        let served = served_by_contract();
        assert!(served.is_empty(), "sidecar-served: {served:?}");
        assert!(NATIVE_INVOKE_CHANNELS.contains(&"oauthCaptureLogin"));
    }

    #[test]
    fn no_channel_is_listed_twice() {
        let mut seen = BTreeSet::new();
        for (channel, _) in SIDECAR_SERVED {
            assert!(seen.insert(*channel), "{channel} is on the ledger twice");
        }
    }

    #[test]
    fn the_d08_channels_are_native_and_off_the_ledger() {
        // D-08: release check, changelog, login background and the frontend-ready handshake were 98.4's and are native since 98.4-09
        // (in the manifest, so in the contract's native sets) and off the ledger. Reset GameLib was 98.2's and left at 98.2-24; Steam
        // Move at 98.2-20; Verify (`repair`) at 98.3-08 and Stop (`kill`) at 98.3-10.
        let listed: BTreeSet<&str> = SIDECAR_SERVED.iter().map(|(c, _)| *c).collect();
        for name in [
            "getLatestReleases",
            "getCurrentChangelog",
            "getLoginBackground",
        ] {
            assert!(NATIVE_INVOKE_CHANNELS.contains(&name), "{name}");
            assert!(!listed.contains(name), "{name}");
        }
        // Built in two halves so the plan's own check (no quoted `frontendReady` row in this file) reads the ledger, not this test.
        let ready = ["frontend", "Ready"].concat();
        assert!(NATIVE_SEND_CHANNELS.contains(&ready.as_str()));
        assert!(!listed.contains(ready.as_str()));
        for name in ["kill", "repair"] {
            assert!(!listed.contains(name), "{name}");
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

    /// An empty ledger must still catch a channel that reaches the sidecar unlisted: the contract's served set is compared with the
    /// ledger, so a served channel the ledger does not hold fails the equality. The served set is planted (the real one is empty).
    #[test]
    fn an_empty_ledger_fails_on_a_planted_sidecar_served_channel() {
        let mut served = served_by_contract();
        served.insert("plantedSidecarChannel");
        let why = equality(SIDECAR_SERVED, &served)
            .expect_err("a served channel missing from the empty ledger must fail the equality");
        assert!(why.contains("plantedSidecarChannel"), "{why}");
        assert!(why.contains("give it an owner"), "{why}");
    }
}
