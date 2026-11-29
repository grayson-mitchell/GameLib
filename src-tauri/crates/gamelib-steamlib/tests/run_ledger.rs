//! The run ledger (D-11, D-29): a status moves its run forward only, and only the app's current run is
//! heard. The cases are scripted: the TS has no recorded sequence for this (its emitters do not order
//! anything, which is what the ledger is for), so the expected answers are written out here.

mod common;

use common::Fixture;
use gamelib_steamlib::owner::HostPlatform;
use gamelib_steamlib::runs::{RunKind, RunLedger, RunToken};
use tokio::runtime::Handle;

const APP: &str = "1000";

fn sends(ledger: &mut RunLedger, token: RunToken, statuses: &[&str]) -> Vec<bool> {
    statuses
        .iter()
        .map(|s| ledger.status(APP, token, s))
        .collect()
}

#[test]
fn install_goes_forward_only() {
    let mut l = RunLedger::new();
    let t = l.begin_run(APP, RunKind::Install);
    assert_eq!(
        sends(
            &mut l,
            t,
            &["installing", "installing", "done", "installing", "done"]
        ),
        [true, true, true, false, true],
        "a repeat at the same rank passes, a step back does not"
    );
}

#[test]
fn update_and_uninstall_go_forward_only() {
    for (kind, running) in [
        (RunKind::Update, "updating"),
        (RunKind::Uninstall, "uninstalling"),
    ] {
        let mut l = RunLedger::new();
        let t = l.begin_run(APP, kind);
        assert_eq!(
            sends(&mut l, t, &[running, "done", running]),
            [true, true, false],
            "{kind:?}"
        );
    }
}

#[test]
fn launch_goes_launching_playing_done() {
    let mut l = RunLedger::new();
    let t = l.begin_run(APP, RunKind::Launch);
    assert_eq!(
        sends(
            &mut l,
            t,
            &["launching", "playing", "done", "playing", "launching"]
        ),
        [true, true, true, false, false]
    );
}

#[test]
fn late_launching_after_playing_is_dropped() {
    // The TS `steamLaunchWatch` shape: the watch sees the game start and reports playing, then a slower
    // path reports launching for the same run.
    let mut l = RunLedger::new();
    let t = l.begin_run(APP, RunKind::Launch);
    assert!(l.status(APP, t, "launching"));
    assert!(l.status(APP, t, "playing"));
    assert!(
        !l.status(APP, t, "launching"),
        "the late launching is dropped"
    );
    assert!(l.status(APP, t, "playing"), "playing again still passes");
}

#[test]
fn a_stale_token_is_dropped_once_a_newer_run_begins() {
    let mut l = RunLedger::new();
    let old = l.begin_run(APP, RunKind::Install);
    assert!(l.status(APP, old, "installing"));
    let new = l.begin_run(APP, RunKind::Install);
    assert_ne!(old, new);
    assert!(
        !l.status(APP, old, "installing"),
        "the replaced run is silent"
    );
    assert!(!l.status(APP, old, "done"));
    assert!(l.status(APP, new, "installing"));
    assert_eq!(l.current(APP), Some(new));
}

#[test]
fn a_new_run_after_done_is_accepted_from_the_start() {
    let mut l = RunLedger::new();
    let first = l.begin_run(APP, RunKind::Install);
    assert!(l.status(APP, first, "installing"));
    assert!(l.status(APP, first, "done"));
    let second = l.begin_run(APP, RunKind::Install);
    assert!(
        l.status(APP, second, "installing"),
        "the new run's rank starts again"
    );
    assert!(!l.status(APP, first, "installing"));
}

#[test]
fn a_kind_is_not_another_kinds_run() {
    let mut l = RunLedger::new();
    let install = l.begin_run(APP, RunKind::Install);
    let launch = l.begin_run(APP, RunKind::Launch);
    assert!(!l.status(APP, install, "installing"), "launch replaced it");
    assert!(l.status(APP, launch, "launching"));
    // The same generation under another kind is not the same run.
    let forged = RunToken {
        kind: RunKind::Install,
        gen: launch.gen,
    };
    assert!(!l.status(APP, forged, "installing"));
}

#[test]
fn a_run_belongs_to_its_app() {
    let mut l = RunLedger::new();
    let t = l.begin_run(APP, RunKind::Install);
    assert!(!l.status("2000", t, "installing"), "no run for 2000");
    let other = l.begin_run("2000", RunKind::Install);
    assert!(
        l.status(APP, t, "installing"),
        "2000's run does not replace 1000's"
    );
    assert!(l.status("2000", other, "installing"));
}

#[test]
fn a_status_before_any_run_is_dropped() {
    let mut l = RunLedger::new();
    let t = RunToken {
        kind: RunKind::Install,
        gen: 1,
    };
    assert!(!l.status(APP, t, "installing"));
    assert_eq!(l.current(APP), None);
}

#[test]
fn a_status_the_kind_does_not_rank_passes_without_moving_the_rank() {
    let mut l = RunLedger::new();
    let t = l.begin_run(APP, RunKind::Install);
    assert!(l.status(APP, t, "installing"));
    assert!(l.status(APP, t, "error"), "unranked statuses pass");
    assert!(
        l.status(APP, t, "installing"),
        "and left the rank at installing"
    );
    assert!(l.status(APP, t, "done"));
    assert!(l.status(APP, t, "error"));
    assert!(!l.status(APP, t, "installing"), "done still holds");
    assert!(
        l.status(APP, t, "playing"),
        "a launch word on an install run is unranked, not an error"
    );
}

#[test]
fn begin_run_with_adopts_a_polls_own_generation() {
    let mut l = RunLedger::new();
    let own = RunToken {
        kind: RunKind::Install,
        gen: 41,
    };
    l.begin_run_with(APP, own);
    assert_eq!(l.current(APP), Some(own));
    assert!(l.status(APP, own, "installing"));
    assert!(l.status(APP, own, "done"));

    // Adopting the run that is already current keeps its rank.
    l.begin_run_with(APP, own);
    assert!(!l.status(APP, own, "installing"));

    // A fresh token stays above every generation adopted, so the sources do not collide.
    let fresh = l.begin_run(APP, RunKind::Install);
    assert!(fresh.gen > 41, "{fresh:?}");
    assert!(!l.status(APP, own, "installing"));

    // Adopting another generation replaces the current run.
    let other = RunToken {
        kind: RunKind::Install,
        gen: 99,
    };
    l.begin_run_with(APP, other);
    assert!(!l.status(APP, fresh, "installing"));
    assert!(l.status(APP, other, "installing"));
}

#[tokio::test]
async fn the_owner_holds_one_ledger() {
    let fx = Fixture::new(HostPlatform::Mac);
    let owner = fx.open(Handle::current());
    let t = owner.begin_run(APP, RunKind::Launch);
    assert_eq!(owner.current_run(APP), Some(t));
    assert!(owner.run_status(APP, t, "playing"));
    assert!(!owner.run_status(APP, t, "launching"));
    // A clone is the same owner, and so the same ledger.
    let clone = owner.clone();
    let next = clone.begin_run(APP, RunKind::Launch);
    assert!(!owner.run_status(APP, t, "playing"));
    assert!(owner.run_status(APP, next, "launching"));
    // A run moves no library `rev`: statuses are not library state.
    assert_eq!(owner.rev(), 0);
}
