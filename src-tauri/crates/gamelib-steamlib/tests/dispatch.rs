//! The op table the shell routes the `steamlib_*` channels to (Phase 89 plan 12, D-19).
//!
//! The facade is process-wide, so the tests that install an owner take one lock and reset it.

mod common;

use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use common::*;
use gamelib_core::shutdown::Shutdown;
use gamelib_steamlib::dispatch::{dispatch, facade, OPS};
use gamelib_steamlib::owner::{HostPlatform, Owner};
use serde_json::{json, Value};

static FACADE: Mutex<()> = Mutex::new(());

/// Serialises the tests that touch the process-wide facade, and leaves it empty on the way out.
struct FacadeGuard(#[allow(dead_code)] MutexGuard<'static, ()>);

impl FacadeGuard {
    fn take() -> FacadeGuard {
        let guard = FacadeGuard(FACADE.lock().unwrap_or_else(|e| e.into_inner()));
        facade::reset_for_test();
        guard
    }
}

impl Drop for FacadeGuard {
    fn drop(&mut self) {
        facade::reset_for_test();
    }
}

fn open_with(fx: &Fixture, games: &[&str]) -> Owner {
    let library: Vec<_> = games.iter().map(|id| game(id)).collect();
    fx.seed(&library, None);
    fx.open_with_shutdown(tokio::runtime::Handle::current(), Shutdown::new())
}

fn install_args(app_id: &str) -> Vec<Value> {
    vec![json!({
        "appId": app_id,
        "installPath": "/games/steamapps/common/Test",
        "sizeOnDisk": "1048576",
        "buildid": "9000",
        "source": "native",
    })]
}

#[test]
fn ops_are_sorted_and_unique() {
    let mut sorted = OPS.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(sorted, OPS, "OPS is sorted, without a repeat");
}

#[test]
fn the_table_has_the_eighteen_channels() {
    // The sixteen of plan 89-12, plus `steamlib_update_needs_pics` (89-10's handoff for 89-19's batched
    // PICS shim), plus `steamlib_bridge_running` (90.2-07, ruling 5).
    assert_eq!(OPS.len(), 18);
    assert!(OPS.iter().all(|op| op.starts_with("steamlib_")));
    assert_eq!(
        OPS.iter()
            .filter(|op| **op == "steamlib_update_needs_pics")
            .count(),
        1
    );
}

fn roots() -> Value {
    json!({ "steamRoot": "/gamelib-steamlib-test/does-not-exist" })
}

fn observation() -> Value {
    json!({
        "appId": "100",
        "kind": "registered",
        "candidate": {
            "steamappsDir": "/fake/steamapps",
            "buildid": "100",
            "targetBuildId": "100",
            "stateFlags": 4,
            "bytesToDownload": 0,
            "bytesDownloaded": 0,
            "scheduledAutoUpdate": 0,
            "betaKey": null,
        },
        "pics": { "outcome": "notAsked" },
        "steamNotRunning": false,
        "force": false,
        "nowMs": 1,
    })
}

/// One valid argument object for every op.
fn valid_args(op: &str) -> Value {
    match op {
        "steamlib_apply_enrichment" => json!({ "appId": "100", "game": { "title": "Renamed" } }),
        "steamlib_apply_refresh" => json!({ "entries": [], "syncedAtMs": 1 }),
        "steamlib_bridge_failed" => json!({ "appId": "100", "op": "mark" }),
        "steamlib_bridge_installed" => json!({ "appId": "100", "installPath": "/bottle/100" }),
        "steamlib_bridge_running" => json!({ "appId": "100", "op": "set" }),
        "steamlib_bridge_uninstalled" => json!({ "appId": "100" }),
        "steamlib_install_clear" => json!({ "appId": "100" }),
        "steamlib_install_set" => install_args("100")[0].clone(),
        "steamlib_mac_arch" => json!({ "appId": "100", "op": "check" }),
        "steamlib_reconcile" => json!({ "roots": roots(), "mode": "focus", "inFlight": [] }),
        "steamlib_resume" => json!({ "appId": "100", "op": "clear" }),
        "steamlib_session_native" => json!({ "appId": "100", "token": 1, "op": "begin" }),
        "steamlib_snapshot" => json!({}),
        "steamlib_uninstall_observe" => {
            json!({ "appId": "100", "source": "native", "roots": roots() })
        }
        "steamlib_update_invalidate" => json!({ "appId": "100" }),
        "steamlib_update_needs_pics" | "steamlib_update_observe" => observation(),
        "steamlib_update_set_estimate" => json!({
            "appId": "100",
            "estimate": {
                "targetBuild": "101",
                "downloadBytes": 1,
                "peakBytes": 2,
                "oldManifestAvailable": true,
                "computedAt": 3,
            },
        }),
        other => panic!("no valid arguments written for {other}"),
    }
}

#[test]
fn every_op_answers_no_owner_without_an_owner() {
    let _guard = FacadeGuard::take();
    for op in OPS {
        assert_eq!(
            dispatch(op, &[valid_args(op)]),
            Err(format!("{op}:no-owner")),
            "{op}"
        );
    }
}

#[test]
fn every_op_answers_bad_args_on_an_unknown_field_or_no_argument() {
    let _guard = FacadeGuard::take();
    for op in OPS {
        let mut extra = valid_args(op);
        extra["surprise"] = json!(1);
        assert_eq!(
            dispatch(op, &[extra]),
            Err(format!("{op}:bad-args")),
            "{op}: an unknown field"
        );
        if *op != "steamlib_snapshot" {
            assert_eq!(
                dispatch(op, &[]),
                Err(format!("{op}:bad-args")),
                "{op}: no argument"
            );
            assert_eq!(
                dispatch(op, &[json!({})]),
                Err(format!("{op}:bad-args")),
                "{op}: an empty object"
            );
        }
    }
}

#[test]
fn every_op_checks_its_app_id() {
    let _guard = FacadeGuard::take();
    for op in OPS.iter().filter(|op| **op != "steamlib_snapshot") {
        let mut args = valid_args(op);
        if args.get("appId").is_none() {
            continue; // steamlib_apply_refresh and steamlib_reconcile carry lists, checked below
        }
        for bad in ["", "12345678901", "10a", "-1", " 1"] {
            args["appId"] = json!(bad);
            assert_eq!(
                dispatch(op, std::slice::from_ref(&args)),
                Err(format!("{op}:bad-args")),
                "{op}: appId {bad:?}"
            );
        }
    }
}

#[test]
fn lists_and_strings_are_bounded() {
    let _guard = FacadeGuard::take();
    let bad = |op: &str, args: Value| {
        assert_eq!(dispatch(op, &[args]), Err(format!("{op}:bad-args")), "{op}");
    };
    bad(
        "steamlib_apply_refresh",
        json!({ "entries": vec![json!({}); 20_001], "syncedAtMs": 1 }),
    );
    bad(
        "steamlib_reconcile",
        json!({ "roots": roots(), "mode": "boot", "inFlight": vec!["1"; 20_001] }),
    );
    bad(
        "steamlib_reconcile",
        json!({ "roots": roots(), "mode": "boot", "inFlight": ["x"] }),
    );
    bad(
        "steamlib_reconcile",
        json!({ "roots": roots(), "mode": "afterRefresh", "inFlight": [] }),
    );
    bad(
        "steamlib_bridge_installed",
        json!({ "appId": "1", "installPath": "p".repeat(65_537) }),
    );
    bad(
        "steamlib_resume",
        json!({ "appId": "1", "op": "markStarted", "installdir": "Game" }),
    );
    bad(
        "steamlib_session_native",
        json!({ "appId": "1", "token": 0, "op": "begin" }),
    );
    bad(
        "steamlib_session_native",
        json!({ "appId": "1", "token": 9_007_199_254_740_992u64, "op": "begin" }),
    );
    bad(
        "steamlib_mac_arch",
        json!({ "appId": "1", "op": "verdict", "verdict": "16" }),
    );
    bad(
        "steamlib_mac_arch",
        json!({ "appId": "1", "op": "seedKnownFix" }),
    );
    let mut long_build = observation();
    long_build["candidate"]["buildid"] = json!("b".repeat(257));
    bad("steamlib_update_observe", long_build);
    // `candidate` is the ACF's fields or `null` (quick 261203-qaq), never anything else, and never absent.
    for op in ["steamlib_update_observe", "steamlib_update_needs_pics"] {
        let mut text_candidate = observation();
        text_candidate["candidate"] = json!("x");
        bad(op, text_candidate);
        let mut no_candidate = observation();
        no_candidate.as_object_mut().unwrap().remove("candidate");
        bad(op, no_candidate);
    }
}

#[tokio::test]
async fn install_set_replies_with_the_rev_and_the_entry_and_queues_one_frame() {
    let _guard = FacadeGuard::take();
    let fx = Fixture::new(HostPlatform::Mac);
    let owner = open_with(&fx, &["100"]);
    facade::install_for_test(owner.clone());
    let before = owner.rev();

    let reply = dispatch("steamlib_install_set", &install_args("100")).expect("the op answers");
    let rev = reply["rev"].as_u64().expect("rev");
    assert_eq!(rev, before + 1, "one op moves the rev once");
    assert_eq!(reply["entry"]["is_installed"], json!(true));
    assert_eq!(
        reply["entry"]["install"]["install_path"],
        json!("/games/steamapps/common/Test")
    );
    assert_eq!(reply["entry"]["install"]["version"], json!("9000"));

    assert!(owner.wait_mirror_idle(Duration::from_secs(5)));
    let frames = fx.recording.take_mirror_frames();
    assert_eq!(frames.len(), 1, "one op, one frame");
    assert_eq!(
        frames[0]["rev"], reply["rev"],
        "the frame carries the reply's rev"
    );
    assert_eq!(frames[0]["full"], json!(false));
    assert_eq!(frames[0]["upserts"], json!([reply["entry"].clone()]));
    assert_eq!(frames[0]["removed"], json!([]));
}

#[tokio::test]
async fn install_set_for_an_entry_the_owner_does_not_hold_fabricates_none() {
    let _guard = FacadeGuard::take();
    let fx = Fixture::new(HostPlatform::Mac);
    let owner = open_with(&fx, &["100"]);
    facade::install_for_test(owner.clone());
    let before = owner.rev();

    let reply = dispatch("steamlib_install_set", &install_args("200")).expect("answers");
    assert_eq!(reply, json!({ "rev": before, "entry": null }));
    assert!(owner.wait_mirror_idle(Duration::from_secs(5)));
    assert!(
        fx.recording.take_mirror_frames().is_empty(),
        "no change, no frame"
    );
}

#[test]
fn install_set_without_an_owner_answers_no_owner() {
    let _guard = FacadeGuard::take();
    assert_eq!(
        dispatch("steamlib_install_set", &install_args("100")),
        Err("steamlib_install_set:no-owner".to_string())
    );
}

#[test]
fn a_bad_argument_answers_bad_args_whether_or_not_an_owner_exists() {
    let _guard = FacadeGuard::take();
    let bad = |args: Vec<Value>| dispatch("steamlib_install_set", &args);
    let want = Err("steamlib_install_set:bad-args".to_string());

    let mut extra = install_args("100");
    extra[0]["surprise"] = json!(1);
    assert_eq!(bad(extra), want, "an extra field");

    assert_eq!(
        bad(install_args("12345678901")),
        want,
        "an appId over ten digits"
    );
    assert_eq!(bad(install_args("")), want, "an empty appId");
    assert_eq!(bad(install_args("10a")), want, "a non-numeric appId");
    assert_eq!(bad(install_args("-1")), want, "a signed appId");
    assert_eq!(bad(Vec::new()), want, "no argument");

    let mut long_path = install_args("100");
    long_path[0]["installPath"] = json!("x".repeat(65_537));
    assert_eq!(bad(long_path), want, "a path over the bound");

    let mut long_size = install_args("100");
    long_size[0]["sizeOnDisk"] = json!("9".repeat(257));
    assert_eq!(bad(long_size), want, "a size over the bound");

    let mut bad_source = install_args("100");
    bad_source[0]["source"] = json!("steam");
    assert_eq!(
        bad(bad_source),
        want,
        "a source that is not native, bottle or bridge"
    );
}

#[tokio::test]
async fn a_bad_argument_leaves_the_owner_untouched() {
    let _guard = FacadeGuard::take();
    let fx = Fixture::new(HostPlatform::Mac);
    let owner = open_with(&fx, &["100"]);
    facade::install_for_test(owner.clone());
    let before = owner.rev();

    let mut args = install_args("100");
    args[0]["surprise"] = json!(1);
    assert!(dispatch("steamlib_install_set", &args).is_err());
    assert_eq!(owner.rev(), before);
    assert!(owner.wait_mirror_idle(Duration::from_secs(5)));
    assert!(fx.recording.take_mirror_frames().is_empty());
}

#[test]
fn an_unknown_op_is_refused() {
    let _guard = FacadeGuard::take();
    assert_eq!(
        dispatch("steamlib_nope", &[json!({})]),
        Err("steamlib_nope:unknown-op".to_string())
    );
}

fn call(op: &str, args: Value) -> Value {
    dispatch(op, &[args]).unwrap_or_else(|e| panic!("{op}: {e}"))
}

fn rev(reply: &Value) -> u64 {
    reply["rev"].as_u64().expect("a rev")
}

fn opened(games: &[&str]) -> (Fixture, Owner, FacadeGuard) {
    let guard = FacadeGuard::take();
    let fx = Fixture::new(HostPlatform::Mac);
    let owner = open_with(&fx, games);
    facade::install_for_test(owner.clone());
    (fx, owner, guard)
}

#[tokio::test(flavor = "multi_thread")]
async fn the_install_and_resume_ops_answer_the_rev_and_the_entry_and_each_queues_a_frame() {
    let (fx, owner, _guard) = opened(&["100"]);
    let mut revs = vec![owner.rev()];
    let mut step = |op: &str, args: Value| {
        let reply = call(op, args);
        revs.push(rev(&reply));
        reply
    };

    let started = step(
        "steamlib_resume",
        json!({
            "appId": "100", "op": "markStarted",
            "targetSteamappsDir": "/steamapps", "installdir": "Game", "installedAtStart": false,
        }),
    );
    assert_eq!(
        started["entry"]["install"]["steamResumePending"],
        json!(true)
    );
    assert_eq!(
        started["entry"]["install"]["steamResumeInstalldir"],
        json!("Game")
    );

    let set = step("steamlib_install_set", install_args("100")[0].clone());
    assert_eq!(set["entry"]["is_installed"], json!(true));
    let cleared = step("steamlib_install_clear", json!({ "appId": "100" }));
    assert_eq!(cleared["entry"]["is_installed"], json!(false));
    assert_eq!(cleared["entry"]["install"], json!({}));
    let bridged = step(
        "steamlib_bridge_installed",
        json!({ "appId": "100", "installPath": "/bottle/100" }),
    );
    assert_eq!(
        bridged["entry"]["install"]["install_path"],
        json!("/bottle/100")
    );
    assert_eq!(bridged["entry"]["install"]["platform"], json!("Windows"));
    let gone = step("steamlib_bridge_uninstalled", json!({ "appId": "100" }));
    assert_eq!(gone["entry"]["is_installed"], json!(false));
    let marked = step(
        "steamlib_resume",
        json!({ "appId": "100", "op": "markIncomplete" }),
    );
    assert_eq!(
        marked["entry"]["install"]["steamResumePending"],
        json!(true)
    );

    assert!(
        revs.windows(2).all(|w| w[0] < w[1]),
        "every op moved the rev: {revs:?}"
    );
    // An entry the owner does not hold is answered null and moves nothing.
    let absent = call("steamlib_install_clear", json!({ "appId": "999" }));
    assert_eq!(
        absent,
        json!({ "rev": *revs.last().unwrap(), "entry": null })
    );

    assert!(owner.wait_mirror_idle(Duration::from_secs(5)));
    let frames = fx.recording.take_mirror_frames();
    let frame_revs: Vec<u64> = frames.iter().map(|f| f["rev"].as_u64().unwrap()).collect();
    assert_eq!(
        frame_revs,
        revs[1..].to_vec(),
        "one frame per op, carrying the op's rev"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_session_ops_apply_tokens_and_the_bridge_failed_set() {
    let (_fx, _owner, _guard) = opened(&["100"]);
    let begin = |token: u64, op: &str| {
        call(
            "steamlib_session_native",
            json!({ "appId": "100", "token": token, "op": op }),
        )
    };
    let began = begin(2, "begin");
    assert_eq!(began["inFlight"], json!(true));
    assert_eq!(began["aborted"], json!(false));
    let stale = begin(1, "begin");
    assert_eq!(rev(&stale), rev(&began), "an older run moves nothing");
    let aborted = begin(2, "aborted");
    assert_eq!(aborted["aborted"], json!(true));
    let ended = begin(2, "end");
    assert_eq!(ended["inFlight"], json!(false));

    let mark = call(
        "steamlib_bridge_failed",
        json!({ "appId": "100", "op": "mark" }),
    );
    assert_eq!(mark["bridgeFailed"], json!(true));
    let clear = call(
        "steamlib_bridge_failed",
        json!({ "appId": "100", "op": "clear" }),
    );
    assert_eq!(clear["bridgeFailed"], json!(false));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_snapshot_answers_the_library_with_or_without_an_empty_object() {
    let (_fx, owner, _guard) = opened(&["100", "200"]);
    let wire = dispatch("steamlib_snapshot", &[]).expect("no argument");
    assert_eq!(wire["rev"], json!(owner.rev()));
    assert_eq!(wire["games"].as_array().unwrap().len(), 2);
    assert!(wire["syncedAt"].is_null());
    assert_eq!(wire["bridgeFailed"], json!([]));
    assert_eq!(wire["updates"], json!([]));
    assert_eq!(
        dispatch("steamlib_snapshot", &[json!({})]),
        Ok(wire.clone())
    );
    assert_eq!(dispatch("steamlib_snapshot", &[Value::Null]), Ok(wire));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refresh_and_an_enrichment_apply_the_entries_they_carry() {
    let (fx, owner, _guard) = opened(&["100"]);
    let before = owner.rev();
    let entry = |id: &str| game(id).to_value();
    let refreshed = call(
        "steamlib_apply_refresh",
        json!({ "entries": [entry("100"), entry("200")], "syncedAtMs": 5 }),
    );
    assert_eq!(rev(&refreshed), before + 1);
    assert_eq!(refreshed["upserts"].as_array().unwrap().len(), 2);
    assert_eq!(refreshed["removed"], json!([]));
    assert_eq!(refreshed["needsReconcile"], json!(["200"]));
    assert_eq!(owner.snapshot().synced_at, Some(5));

    let enriched = call(
        "steamlib_apply_enrichment",
        json!({ "appId": "200", "game": { "title": "Renamed" } }),
    );
    assert_eq!(enriched["entry"]["title"], json!("Renamed"));
    let absent = call(
        "steamlib_apply_enrichment",
        json!({ "appId": "300", "game": { "title": "Nobody" } }),
    );
    assert_eq!(absent["entry"], json!(null));

    assert!(owner.wait_mirror_idle(Duration::from_secs(5)));
    assert_eq!(
        fx.recording.take_mirror_frames().len(),
        2,
        "the Refresh and the enrichment"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_update_ops_decide_estimate_and_forget() {
    let (_fx, _owner, _guard) = opened(&["100"]);
    let needs = call("steamlib_update_needs_pics", observation());
    assert!(needs["needsPics"].is_boolean());

    let observed = call("steamlib_update_observe", observation());
    assert_eq!(observed["appId"], json!("100"));
    assert_eq!(observed["state"]["appId"], json!("100"));
    assert_eq!(observed["state"]["installedBuild"], json!("100"));

    let estimated = call(
        "steamlib_update_set_estimate",
        valid_args("steamlib_update_set_estimate"),
    );
    assert_eq!(estimated["state"]["estimate"]["targetBuild"], json!("101"));
    assert!(rev(&estimated) > rev(&observed));

    let forgotten = call("steamlib_update_invalidate", json!({ "appId": "100" }));
    assert_eq!(forgotten["state"], json!(null));
    assert!(rev(&forgotten) > rev(&estimated));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_null_candidate_is_an_unreadable_bridge_acf_and_is_decided_unknown() {
    let (_fx, _owner, _guard) = opened(&["100"]);
    let mut unreadable = observation();
    unreadable["kind"] = json!("bridge");
    unreadable["candidate"] = json!(null);

    let needs = call("steamlib_update_needs_pics", unreadable.clone());
    assert_eq!(needs, json!({ "needsPics": false }));

    let observed = call("steamlib_update_observe", unreadable);
    assert_eq!(observed["appId"], json!("100"));
    assert_eq!(
        observed["state"],
        json!({
            "appId": "100",
            "kind": "bridge",
            "state": "unknown",
            "installedBuild": "",
            "branch": "public",
            "reason": "acf-unreadable",
            "checkedAt": 1,
        })
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_mac_arch_ops_check_judge_and_seed() {
    let (_fx, _owner, _guard) = opened(&["100"]);
    let check = |source: &str| {
        call(
            "steamlib_mac_arch",
            json!({ "appId": "100", "op": "check", "source": source }),
        )
    };
    assert_eq!(
        check("native"),
        json!({ "needed": true }),
        "a native install on a Mac"
    );
    assert_eq!(
        check("bottle"),
        json!({ "needed": false }),
        "only a native install is checked"
    );

    let verdict = call(
        "steamlib_mac_arch",
        json!({ "appId": "100", "op": "verdict", "verdict": "64" }),
    );
    assert_eq!(verdict["entry"]["mac_arch"], json!("64"));
    assert_eq!(
        check("native"),
        json!({ "needed": false }),
        "a verified arch is not checked again"
    );

    let late = call(
        "steamlib_mac_arch",
        json!({ "appId": "100", "op": "verdict", "verdict": "32" }),
    );
    assert_eq!(
        late["entry"]["mac_arch"],
        json!("64"),
        "a verdict for a verified arch is refused"
    );
    assert_eq!(
        rev(&late),
        rev(&verdict),
        "a verdict for a verified arch is refused"
    );

    let seeded = call(
        "steamlib_mac_arch",
        json!({ "appId": "100", "op": "seedKnownFix", "saysMac32": false }),
    );
    assert_eq!(
        seeded["entry"]["mac_arch"],
        json!("64"),
        "no hint retracts nothing that was not seeded"
    );

    let hinted = call(
        "steamlib_mac_arch",
        json!({ "appId": "100", "op": "seedKnownFix", "saysMac32": true }),
    );
    assert_eq!(
        hinted["entry"]["mac_arch"],
        json!("64"),
        "a known-fix seed for a verified arch is refused"
    );
    assert_eq!(
        rev(&hinted),
        rev(&verdict),
        "a known-fix seed for a verified arch is refused"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_uninstall_observation_and_a_reconcile_answer_over_a_missing_root() {
    let (_fx, owner, _guard) = opened(&["100"]);
    let observed = call(
        "steamlib_uninstall_observe",
        valid_args("steamlib_uninstall_observe"),
    );
    assert!(observed.get("rev").is_some() && observed.get("entry").is_some());

    // The reconcile is async: from inside the runtime it refuses, from a worker thread it runs.
    assert_eq!(
        dispatch("steamlib_reconcile", &[valid_args("steamlib_reconcile")]),
        Err("steamlib_reconcile:wrong-thread".to_string())
    );
    let worker = tokio::task::block_in_place(|| {
        std::thread::spawn(|| dispatch("steamlib_reconcile", &[valid_args("steamlib_reconcile")]))
            .join()
            .expect("the worker did not panic")
    });
    let reply = worker.expect("the reconcile answers");
    for key in [
        "rev",
        "upserts",
        "surfaced",
        "flippedNative",
        "complete",
        "skipped",
    ] {
        assert!(reply.get(key).is_some(), "the reply carries {key}");
    }
    assert!(rev(&reply) >= owner.rev().saturating_sub(1));
}
