//! The readiness machine over scripted ports and a virtual clock (96-07). Every wait runs on
//! `VirtualClock`, so the 60 s Steam wait costs no real time, and nothing here opens a socket or spawns a
//! process.

use super::*;
use crate::helper::cloud_sync::{CloudOff, HasCloud};
use crate::helper::lines::Pipe;
use crate::helper::ports::{HelperClock, HelperExit};
use crate::helper::spawn::ensure_spawned;
use crate::helper::test_ports::{
    capture_logs, captured_containing, helper_ctx_with, init_failed_line, listen_line,
    probe_not_inited, probe_ok, ready_line, spawn_port, CountingSeq, RecordingFrontend,
    RecordingOpener, ScriptedLibrary, ScriptedOffline, ScriptedPin, ScriptedProbe, ScriptedSpawner,
    VirtualClock,
};
use std::cell::Cell;

const APP: &str = "206060";
const NOT_RUNNING: &str = "Could not determine Steam client install directory";
const NOT_SIGNED_IN: &str = "ConnectToGlobalUser failed";

struct Rig {
    ctx: HelperCtx,
    spawner: Arc<ScriptedSpawner>,
    clock: Arc<VirtualClock>,
    frontend: Arc<RecordingFrontend>,
    opener: Arc<RecordingOpener>,
    probe: Arc<ScriptedProbe>,
    _root: tempfile::TempDir,
}

fn rig() -> Rig {
    let clock = VirtualClock::new(0);
    let spawner = ScriptedSpawner::on_clock(&clock);
    let frontend = RecordingFrontend::new();
    let opener = RecordingOpener::new();
    let root = tempfile::tempdir().expect("temp state root");
    let mut ctx = helper_ctx_with(
        spawner.clone(),
        clock.clone(),
        frontend.clone(),
        opener.clone(),
        root.path(),
    );
    let probe = ScriptedProbe::new();
    ctx.probe = probe.clone();
    Rig {
        ctx,
        spawner,
        clock,
        frontend,
        opener,
        probe,
        _root: root,
    }
}

/// Spawn `index` listens at +100 ms and reports READY ok at +200 ms, for `listen_id`.
fn script_ready(r: &Rig, index: usize, listen_id: &str) {
    r.spawner
        .script_line(index, 100, Pipe::Stderr, &listen_line(index, listen_id));
    r.spawner
        .script_line(index, 200, Pipe::Stderr, &ready_line("ok", listen_id));
}

/// Spawn `index` listens, then fails InitFlat with `err`.
fn script_failed(r: &Rig, index: usize, app_id: &str, err: &str) {
    r.spawner
        .script_line(index, 10, Pipe::Stderr, &listen_line(index, app_id));
    r.spawner
        .script_line(index, 20, Pipe::Stderr, &init_failed_line(err, app_id));
    r.spawner
        .script_line(index, 30, Pipe::Stderr, &ready_line("failed", app_id));
}

struct Called {
    answer: Result<EnsureAnswer, ReadyError>,
    waits: Vec<InitFlatCause>,
}

fn call(
    r: &Rig,
    app_id: &str,
    offline: &mut dyn FnMut() -> bool,
    guard: Option<&mut dyn FnMut() -> bool>,
) -> Called {
    let mut waits = Vec::new();
    let mut on_wait = |cause: InitFlatCause| waits.push(cause);
    let answer = ensure_ready(
        &r.ctx,
        app_id,
        EnsureOptions {
            on_waiting_for_steam: &mut on_wait,
            offline_by_choice: offline,
            guard: guard.map(|g| -> &mut dyn FnMut() -> bool { g }),
            cloud: None,
            game_running: false,
        },
    );
    Called { answer, waits }
}

fn call_plain(r: &Rig, app_id: &str) -> Called {
    call(r, app_id, &mut || true, None)
}

fn setup_frames(r: &Rig) -> Vec<Value> {
    r.frontend
        .emits()
        .into_iter()
        .filter(|(channel, _)| channel == "steamBridgeSetupRequired")
        .map(|(_, payload)| payload)
        .collect()
}

fn secret_of(r: &Rig, index: usize) -> String {
    r.spawner.requests()[index].env[0].1.clone()
}

fn argv_of(r: &Rig, index: usize) -> Vec<String> {
    r.spawner.requests()[index].argv.clone()
}

fn not_logged_on() -> ProbeResult {
    ProbeResult {
        not_logged_on: true,
        ..probe_not_inited()
    }
}

fn not_signed_in() -> ProbeResult {
    ProbeResult {
        not_signed_in: true,
        ..probe_not_inited()
    }
}

#[test]
fn a_helper_that_listens_reports_ready_and_answers_ok_is_ready_after_one_spawn() {
    let r = rig();
    script_ready(&r, 0, APP);
    r.probe.for_spawn(0, vec![probe_ok()]);
    let done = call_plain(&r, APP);
    let answer = done.answer.expect("answers");
    assert_eq!(answer.status, ReadyStatus::Ready);
    assert!(answer.ready);
    assert_eq!(answer.port, Some(spawn_port(0)));
    assert_eq!(answer.secret.as_deref(), Some(secret_of(&r, 0).as_str()));
    assert!(answer.error.is_none());
    assert_eq!(r.spawner.requests().len(), 1);
    assert!(setup_frames(&r).is_empty());
    assert!(done.waits.is_empty());
    assert_eq!(
        r.clock.slept().last(),
        Some(&250),
        "one poll gap before the probe"
    );
    assert!(
        r.clock.now_ms() >= 450,
        "LISTEN, READY, then the 250 ms gap"
    );
    let json = answer.to_json();
    assert_eq!(json["status"], "ready");
    assert_eq!(json["ready"], true);
    assert_eq!(json["port"], 40_000);
    assert!(
        json.get("secret").is_none(),
        "the wire answer never holds the launch secret (T-96-34)"
    );
    assert!(!json.to_string().contains(secret_of(&r, 0).as_str()));
    assert!(json.get("error").is_none());
}

#[test]
fn an_answer_omits_its_absent_keys_and_the_status_words_are_the_ts_ones() {
    let answer = EnsureAnswer::failed(ReadyStatus::Unreachable, None, "x");
    assert_eq!(
        answer.to_json(),
        json!({ "status": "unreachable", "ready": false, "error": "x" })
    );
    let words: Vec<&str> = [
        ReadyStatus::Ready,
        ReadyStatus::NotInited,
        ReadyStatus::SteamClientUpdated,
        ReadyStatus::Unreachable,
        ReadyStatus::FallbackIdentity,
        ReadyStatus::SteamNotRunning,
        ReadyStatus::SteamNotSignedIn,
        ReadyStatus::OtherSessionPlaying,
    ]
    .iter()
    .map(|s| s.as_str())
    .collect();
    assert_eq!(
        words,
        [
            "ready",
            "not-inited",
            "steam-client-updated",
            "unreachable",
            "fallback-identity",
            "steam-not-running",
            "steam-not-signed-in",
            "other-session-playing"
        ]
    );
}

#[test]
fn a_full_whoami_failure_falls_back_to_a_ready_480_helper_after_stopping_the_full_one() {
    let r = rig();
    script_ready(&r, 0, APP);
    script_ready(&r, 1, "480");
    r.probe.for_spawn(0, vec![probe_not_inited()]);
    r.probe.for_spawn(1, vec![probe_ok()]);
    let answer = call_plain(&r, APP).answer.expect("answers");
    assert_eq!(answer.status, ReadyStatus::FallbackIdentity);
    assert!(answer.ready);
    assert_eq!(answer.port, Some(spawn_port(1)));
    assert_eq!(answer.secret.as_deref(), Some(secret_of(&r, 1).as_str()));
    let requests = r.spawner.requests();
    assert_eq!(
        requests.len(),
        2,
        "the full entry was gone before the 480 spawn"
    );
    assert!(r.spawner.stop_tokens()[0].is_cancelled());
    assert!(!r.spawner.stop_tokens()[1].is_cancelled());
    assert!(requests[1].argv.contains(&"--identity-only".to_string()));
    assert!(
        setup_frames(&r).is_empty(),
        "a successful fallback sends no frame"
    );
}

#[test]
fn a_480_fallback_that_fails_too_is_one_not_inited_frame_and_stays_registered() {
    let r = rig();
    script_ready(&r, 0, APP);
    script_ready(&r, 1, "480");
    r.probe.for_spawn(0, vec![probe_not_inited()]);
    r.probe.for_spawn(1, vec![probe_not_inited()]);
    let answer = call_plain(&r, APP).answer.expect("answers");
    assert_eq!(answer.status, ReadyStatus::NotInited);
    assert!(!answer.ready);
    assert_eq!(answer.port, Some(spawn_port(1)));
    assert!(answer.secret.is_none());
    assert_eq!(
        setup_frames(&r),
        [json!([{ "appName": APP, "reason": "not-inited" }])]
    );
    assert!(
        r.ctx.registry.get(APP).is_some_and(|e| e.identity_only),
        "the failed 480 helper is left for the next call to stop"
    );
    assert!(!r.spawner.stop_tokens()[1].is_cancelled());
}

#[test]
fn steam_not_running_opens_steam_once_and_respawns_every_three_seconds_until_ready() {
    let r = rig();
    let guard_asked = Cell::new(0);
    for index in 0..3 {
        script_failed(&r, index, APP, NOT_RUNNING);
    }
    script_ready(&r, 3, APP);
    r.probe.for_spawn(3, vec![probe_ok()]);
    let mut guard = || {
        guard_asked.set(guard_asked.get() + 1);
        false
    };
    let done = call(&r, APP, &mut || true, Some(&mut guard));
    let answer = done.answer.expect("answers");
    assert_eq!(answer.status, ReadyStatus::Ready);
    assert_eq!(answer.port, Some(spawn_port(3)));
    assert_eq!(r.spawner.requests().len(), 4);
    assert_eq!(
        r.opener.opened(),
        ["steam://open/main"],
        "Steam opened once"
    );
    assert_eq!(done.waits, [InitFlatCause::SteamNotRunning], "told once");
    assert_eq!(r.clock.slept().iter().filter(|&&ms| ms == 3_000).count(), 3);
    assert_eq!(guard_asked.get(), 4, "asked before every real-AppID spawn");
    assert!(setup_frames(&r).is_empty());
    assert!(r.spawner.stop_tokens()[..3]
        .iter()
        .all(|t| t.is_cancelled()));
}

#[test]
fn a_steam_that_never_signs_in_ends_with_one_frame_after_the_budget_and_about_twenty_spawns() {
    let r = rig();
    for index in 0..40 {
        script_failed(&r, index, APP, NOT_SIGNED_IN);
    }
    let done = call_plain(&r, APP);
    let answer = done.answer.expect("answers");
    assert_eq!(answer.status, ReadyStatus::SteamNotSignedIn);
    assert!(!answer.ready);
    assert_eq!(
        answer.error.as_deref(),
        Some("Steam did not finish signing in within the wait budget")
    );
    assert_eq!(
        setup_frames(&r),
        [json!([{
            "appName": APP,
            "reason": "steam-not-signed-in",
            "fallbackAvailable": false
        }])]
    );
    let spawns = r.spawner.requests().len();
    assert!((15..=22).contains(&spawns), "about 20 spawns, got {spawns}");
    assert!(
        r.clock.now_ms() < 60_000 + 3_000 + 200,
        "ended at the budget"
    );
    assert!(
        r.opener.opened().is_empty(),
        "Steam is only started when it is not running"
    );
    assert_eq!(done.waits, [InitFlatCause::SteamNotSignedIn]);
}

#[test]
fn the_budget_is_checked_before_every_spawn_and_a_not_running_steam_says_so() {
    let mut r = rig();
    r.ctx.steam_wait = SteamWaitSchedule {
        budget_ms: 3_000,
        interval_ms: 3_000,
    };
    script_failed(&r, 0, APP, NOT_RUNNING);
    script_failed(&r, 1, APP, NOT_RUNNING);
    let answer = call_plain(&r, APP).answer.expect("answers");
    assert_eq!(answer.status, ReadyStatus::SteamNotRunning);
    assert_eq!(
        answer.error.as_deref(),
        Some("Steam did not start within the wait budget")
    );
    assert_eq!(
        r.spawner.requests().len(),
        1,
        "no spawn once the budget is spent"
    );
    assert_eq!(
        setup_frames(&r),
        [json!([{
            "appName": APP,
            "reason": "steam-not-running",
            "fallbackAvailable": false
        }])]
    );
}

#[test]
fn not_logged_on_launches_when_offline_by_choice_and_holds_when_it_is_not() {
    // Offline by choice: ready, no hold.
    let r = rig();
    script_ready(&r, 0, APP);
    r.probe.for_spawn(0, vec![not_logged_on()]);
    let asked = Cell::new(0);
    let mut by_choice = || {
        asked.set(asked.get() + 1);
        true
    };
    let done = call(&r, APP, &mut by_choice, None);
    assert_eq!(done.answer.expect("answers").status, ReadyStatus::Ready);
    assert!(done.waits.is_empty());
    assert_eq!(asked.get(), 1);
    assert_eq!(r.spawner.requests().len(), 1);

    // Not by choice: the Steam-state hold, then a fresh helper that is ready.
    let r = rig();
    script_ready(&r, 0, APP);
    script_ready(&r, 1, APP);
    r.probe.for_spawn(0, vec![not_logged_on()]);
    r.probe.for_spawn(1, vec![probe_ok()]);
    let done = call(&r, APP, &mut || false, None);
    assert_eq!(done.answer.expect("answers").status, ReadyStatus::Ready);
    assert_eq!(done.waits, [InitFlatCause::SteamNotSignedIn]);
    assert_eq!(r.spawner.requests().len(), 2);
    assert!(r.opener.opened().is_empty());
}

#[test]
fn a_signed_out_steam_at_whoami_holds_the_full_helper_but_not_the_480_one() {
    let r = rig();
    script_ready(&r, 0, APP);
    script_ready(&r, 1, APP);
    r.probe.for_spawn(0, vec![not_signed_in()]);
    r.probe.for_spawn(1, vec![probe_ok()]);
    let done = call_plain(&r, APP);
    assert_eq!(done.answer.expect("answers").status, ReadyStatus::Ready);
    assert_eq!(done.waits, [InitFlatCause::SteamNotSignedIn]);

    // A reused identity-only helper keeps reporting not-inited, so the call replaces it with a full helper,
    // whose own WHOAMI failure then falls back to a fresh 480.
    let r = rig();
    script_ready(&r, 0, "480");
    script_ready(&r, 1, APP);
    script_ready(&r, 2, "480");
    let entry = ensure_spawned(&r.ctx, APP, true, None).expect("spawns");
    assert!(entry.identity_only);
    r.probe.for_spawn(0, vec![not_signed_in()]);
    r.probe.for_spawn(1, vec![probe_not_inited()]);
    r.probe.for_spawn(2, vec![probe_ok()]);
    let done = call_plain(&r, APP);
    assert!(
        done.waits.is_empty(),
        "no hold for the identity-only helper"
    );
    assert_eq!(
        done.answer.expect("answers").status,
        ReadyStatus::FallbackIdentity
    );
}

#[test]
fn the_guard_answering_playing_before_the_first_spawn_spawns_nothing_and_sends_no_frame() {
    let r = rig();
    let asked = Cell::new(0);
    let mut guard = || {
        asked.set(asked.get() + 1);
        true
    };
    let answer = call(&r, APP, &mut || true, Some(&mut guard))
        .answer
        .expect("answers");
    assert_eq!(answer.status, ReadyStatus::OtherSessionPlaying);
    assert!(!answer.ready);
    assert!(answer.port.is_none() && answer.secret.is_none());
    assert!(answer.error.is_some());
    assert_eq!(asked.get(), 1);
    assert!(r.spawner.requests().is_empty());
    assert!(setup_frames(&r).is_empty(), "the caller owns the message");
    assert!(r.ctx.registry.get(APP).is_none());
}

#[test]
fn the_guard_answering_playing_during_the_steam_hold_ends_the_call_with_no_further_spawn() {
    let r = rig();
    script_failed(&r, 0, APP, NOT_SIGNED_IN);
    script_failed(&r, 1, APP, NOT_SIGNED_IN);
    let asked = Cell::new(0);
    let mut guard = || {
        asked.set(asked.get() + 1);
        asked.get() >= 2
    };
    let answer = call(&r, APP, &mut || true, Some(&mut guard))
        .answer
        .expect("answers");
    assert_eq!(answer.status, ReadyStatus::OtherSessionPlaying);
    assert_eq!(r.spawner.requests().len(), 1);
    assert!(setup_frames(&r).is_empty());
}

#[test]
fn the_guard_is_not_asked_for_a_reused_live_entry() {
    let mut r = rig();
    let pin = ScriptedPin::new(Some("/pinned/libsteam_api.dylib"));
    r.ctx.pin = pin.clone();
    script_ready(&r, 0, APP);
    ensure_spawned(&r.ctx, APP, false, None).expect("spawns");
    r.probe.for_spawn(0, vec![probe_ok()]);
    let mut guard = || -> bool { panic!("a reused live entry must not ask the guard") };
    let answer = call(&r, APP, &mut || true, Some(&mut guard))
        .answer
        .expect("answers");
    assert_eq!(answer.status, ReadyStatus::Ready);
    assert_eq!(r.spawner.requests().len(), 1, "reused, not respawned");
    assert_eq!(pin.resolved(), 0, "a reused entry resolves no pin");
}

#[test]
fn the_guard_is_not_asked_again_for_the_480_fallback() {
    let r = rig();
    script_ready(&r, 0, APP);
    script_ready(&r, 1, "480");
    r.probe.for_spawn(0, vec![probe_not_inited()]);
    r.probe.for_spawn(1, vec![probe_ok()]);
    let asked = Cell::new(0);
    let mut guard = || {
        asked.set(asked.get() + 1);
        false
    };
    let answer = call(&r, APP, &mut || true, Some(&mut guard))
        .answer
        .expect("answers");
    assert_eq!(answer.status, ReadyStatus::FallbackIdentity);
    assert_eq!(asked.get(), 1);
}

#[test]
fn the_pin_is_resolved_once_per_call_and_handed_to_every_spawn_the_fallback_included() {
    let mut r = rig();
    let pin = ScriptedPin::new(Some("/pinned/libsteam_api.dylib"));
    r.ctx.pin = pin.clone();
    script_failed(&r, 0, APP, NOT_RUNNING);
    script_ready(&r, 1, APP);
    script_ready(&r, 2, "480");
    r.probe.for_spawn(1, vec![probe_not_inited()]);
    r.probe.for_spawn(2, vec![probe_ok()]);
    let answer = call_plain(&r, APP).answer.expect("answers");
    assert_eq!(answer.status, ReadyStatus::FallbackIdentity);
    assert_eq!(r.spawner.requests().len(), 3);
    assert_eq!(pin.resolved(), 1);
    for index in 0..3 {
        let argv = argv_of(&r, index);
        assert_eq!(
            argv[argv.len() - 2..],
            ["--steam-api-dylib", "/pinned/libsteam_api.dylib"],
            "spawn {index}"
        );
    }
}

#[test]
fn a_clock_that_reports_shutdown_ends_the_call_and_spawns_nothing_more() {
    // During the readiness polls.
    let r = rig();
    script_ready(&r, 0, APP);
    script_ready(&r, 1, APP);
    r.clock.schedule_shutdown(300);
    let outcome = call_plain(&r, APP).answer;
    assert!(matches!(outcome, Err(ReadyError::ShuttingDown)));
    assert_eq!(r.spawner.requests().len(), 1);
    assert!(setup_frames(&r).is_empty());

    // During the Steam wait.
    let r = rig();
    script_failed(&r, 0, APP, NOT_RUNNING);
    script_failed(&r, 1, APP, NOT_RUNNING);
    r.clock.schedule_shutdown(1_000);
    let outcome = call_plain(&r, APP).answer;
    assert!(matches!(outcome, Err(ReadyError::ShuttingDown)));
    assert_eq!(r.spawner.requests().len(), 1, "no respawn after shutdown");
    assert!(setup_frames(&r).is_empty());
}

#[test]
fn a_non_numeric_app_id_is_unreachable_with_no_spawn_and_no_argument_in_the_log() {
    capture_logs();
    let r = rig();
    let answer = call_plain(&r, "x9y8z7q").answer.expect("answers");
    assert_eq!(answer.status, ReadyStatus::Unreachable);
    assert!(!answer.ready);
    assert_eq!(answer.error.as_deref(), Some("Invalid appId"));
    assert!(r.spawner.requests().is_empty());
    assert!(setup_frames(&r).is_empty());
    assert!(!captured_containing("rejected a non-numeric appId").is_empty());
    assert!(captured_containing("x9y8z7q").is_empty(), "T-28-04");
    for bad in ["", "12a", "-1", " 1"] {
        let a = call_plain(&r, bad).answer.expect("answers");
        assert_eq!(a.status, ReadyStatus::Unreachable, "{bad:?}");
    }
    assert!(r.spawner.requests().is_empty());
}

#[test]
fn a_helper_that_never_reports_a_port_is_unreachable_with_one_frame_and_no_fallback() {
    let r = rig();
    let answer = call_plain(&r, APP).answer.expect("answers");
    assert_eq!(answer.status, ReadyStatus::Unreachable);
    assert_eq!(answer.port, None);
    assert_eq!(
        answer.error.as_deref(),
        Some("Bridge helper unreachable within the poll budget")
    );
    assert_eq!(
        setup_frames(&r),
        [json!([{ "appName": APP, "reason": "unreachable" }])]
    );
    assert_eq!(r.spawner.requests().len(), 1);
    assert!(r.probe.calls().is_empty());
    assert!(answer.to_json().get("port").is_none());
}

#[test]
fn a_helper_that_exits_before_listening_is_unreachable_without_waiting_out_the_budget() {
    let r = rig();
    r.spawner.script_exit(
        0,
        50,
        HelperExit {
            code: Some(1),
            signal: None,
        },
    );
    let answer = call_plain(&r, APP).answer.expect("answers");
    assert_eq!(answer.status, ReadyStatus::Unreachable);
    assert!(r.clock.now_ms() < 500, "ended at the exit, not the budget");
}

#[test]
fn six_unanswered_polls_are_unreachable_with_the_port() {
    let r = rig();
    script_ready(&r, 0, APP);
    let answer = call_plain(&r, APP).answer.expect("answers");
    assert_eq!(answer.status, ReadyStatus::Unreachable);
    assert_eq!(answer.port, Some(spawn_port(0)));
    assert_eq!(r.probe.calls().len(), 6);
    assert_eq!(r.clock.slept().iter().filter(|&&ms| ms == 250).count(), 6);
    assert_eq!(setup_frames(&r).len(), 1);
    assert_eq!(r.spawner.requests().len(), 1, "never the 480 fallback");
}

#[test]
fn a_helper_that_never_reports_ready_is_probed_anyway_after_twenty_seconds() {
    capture_logs();
    let r = rig();
    let app = "515151";
    r.spawner
        .script_line(0, 100, Pipe::Stderr, &listen_line(0, app));
    r.probe.for_spawn(0, vec![probe_ok()]);
    let answer = call_plain(&r, app).answer.expect("answers");
    assert_eq!(answer.status, ReadyStatus::Ready);
    assert!(r.clock.now_ms() >= 20_000, "waited the whole READY budget");
    assert_eq!(
        captured_containing(
            "bridge helper [515151] never reported READY within 20000ms -- probing anyway"
        )
        .len(),
        1
    );
}

#[test]
fn a_timed_out_whoami_polls_again_and_a_late_answer_still_counts() {
    let r = rig();
    script_ready(&r, 0, APP);
    let timed_out = ProbeResult {
        health_ok: true,
        auth_ok: true,
        whoami_timed_out: true,
        ..ProbeResult::default()
    };
    r.probe.for_spawn(0, vec![timed_out, timed_out, probe_ok()]);
    let answer = call_plain(&r, APP).answer.expect("answers");
    assert_eq!(answer.status, ReadyStatus::Ready);
    assert_eq!(r.probe.calls().len(), 3);
}

#[test]
fn a_refused_hello_is_unreachable_with_its_own_log_line_and_never_tries_the_480() {
    capture_logs();
    let r = rig();
    // The log line names the appId, so this test uses one no other test does.
    let app = "808080";
    script_ready(&r, 0, app);
    r.probe.for_spawn(
        0,
        vec![ProbeResult {
            health_ok: true,
            auth_ok: false,
            ..ProbeResult::default()
        }],
    );
    let answer = call_plain(&r, app).answer.expect("answers");
    assert_eq!(answer.status, ReadyStatus::Unreachable);
    assert_eq!(answer.port, Some(spawn_port(0)));
    assert_eq!(r.spawner.requests().len(), 1, "WR-03: not the fallback");
    assert_eq!(setup_frames(&r).len(), 1);
    let lines = captured_containing("bridge helper [808080] rejected the readiness probe's HELLO");
    assert_eq!(lines.len(), 1);
    assert!(captured_containing(&secret_of(&r, 0)).is_empty(), "T-28-04");
}

#[test]
fn a_missing_accessor_stops_the_helper_and_asks_for_a_bridge_update_with_no_fallback() {
    let r = rig();
    script_ready(&r, 0, APP);
    r.probe.for_spawn(
        0,
        vec![ProbeResult {
            accessor_missing: true,
            ..probe_not_inited()
        }],
    );
    let answer = call_plain(&r, APP).answer.expect("answers");
    assert_eq!(answer.status, ReadyStatus::SteamClientUpdated);
    assert!(!answer.ready);
    assert_eq!(answer.port, Some(spawn_port(0)));
    assert_eq!(
        answer.error.as_deref(),
        Some("Steam client updated; bridge helper could not resolve SteamUser for appId 206060 -- bridge needs an update")
    );
    assert_eq!(
        setup_frames(&r),
        [json!([{
            "appName": APP,
            "reason": "steam-client-updated",
            "fallbackAvailable": false
        }])]
    );
    assert_eq!(r.spawner.requests().len(), 1);
    assert!(r.spawner.stop_tokens()[0].is_cancelled());
}

#[test]
fn a_registered_entry_whose_initflat_failed_is_stopped_and_respawned() {
    let r = rig();
    let old = ensure_spawned(&r.ctx, APP, false, None).expect("spawns");
    r.spawner.deliver(0, Pipe::Stderr, &listen_line(0, APP));
    r.spawner
        .deliver(0, Pipe::Stderr, &init_failed_line("something else", APP));
    r.spawner
        .deliver(0, Pipe::Stderr, &ready_line("failed", APP));
    assert_eq!(
        old.snapshot().init_outcome,
        Some(InitOutcome::Failed),
        "set up"
    );
    script_ready(&r, 1, APP);
    r.probe.for_spawn(1, vec![probe_ok()]);
    let answer = call_plain(&r, APP).answer.expect("answers");
    assert_eq!(answer.status, ReadyStatus::Ready);
    assert_eq!(answer.port, Some(spawn_port(1)));
    assert!(r.spawner.stop_tokens()[0].is_cancelled());
    assert_eq!(r.spawner.requests().len(), 2);
}

#[test]
fn a_reused_480_helper_that_is_ready_answers_fallback_identity_without_a_spawn() {
    let r = rig();
    script_ready(&r, 0, "480");
    ensure_spawned(&r.ctx, APP, true, None).expect("spawns");
    r.probe.for_spawn(0, vec![probe_ok()]);
    let answer = call_plain(&r, APP).answer.expect("answers");
    assert_eq!(answer.status, ReadyStatus::FallbackIdentity);
    assert!(answer.ready);
    assert_eq!(r.spawner.requests().len(), 1);
}

#[test]
fn a_reused_480_helper_that_is_no_longer_ready_is_replaced_by_a_full_helper_after_the_guard() {
    capture_logs();
    let r = rig();
    let app = "424242";
    script_ready(&r, 0, "480");
    script_ready(&r, 1, app);
    let old = ensure_spawned(&r.ctx, app, true, None).expect("spawns");
    r.probe.for_spawn(0, vec![probe_not_inited()]);
    r.probe.for_spawn(1, vec![probe_ok()]);
    let asked = Cell::new(0);
    let mut guard = || {
        asked.set(asked.get() + 1);
        false
    };
    let answer = call(&r, app, &mut || true, Some(&mut guard))
        .answer
        .expect("answers");
    assert_eq!(
        answer.status,
        ReadyStatus::Ready,
        "a full helper, not the 480"
    );
    assert_eq!(asked.get(), 1, "only the replacement is guarded");
    assert!(old.stop.is_cancelled());
    assert!(!argv_of(&r, 1).contains(&"--identity-only".to_string()));
    assert!(setup_frames(&r).is_empty());
    assert!(!captured_containing(
        "the reused identity-only (480) helper for appId 424242 is no longer ready (not-inited) -- respawning a full-AppID helper"
    )
    .is_empty());
}

#[test]
fn a_missing_helper_binary_is_a_spawn_error_not_an_answer() {
    let mut r = rig();
    r.ctx.helper_path = None;
    let outcome = call_plain(&r, APP).answer;
    assert!(matches!(
        outcome,
        Err(ReadyError::Spawn(SpawnError::HelperMissing))
    ));
    assert!(setup_frames(&r).is_empty());
}

/// A pin whose wait is ended by shutdown: it answers `None`, as the shell's does.
struct PinEndedByShutdown(gamelib_core::shutdown::Shutdown);

impl crate::helper::ports::SteamApiPin for PinEndedByShutdown {
    fn resolve(&self) -> Option<std::path::PathBuf> {
        let _ = self.0.drain(std::time::Duration::ZERO);
        None
    }
}

/// 96 IN-07: the pin wait answers `None` on shutdown, which must not read as an unpinned spawn.
#[test]
fn a_shutdown_that_begins_during_the_pin_wait_spawns_nothing() {
    let mut r = rig();
    r.ctx.pin = Arc::new(PinEndedByShutdown(r.ctx.shutdown.clone()));
    let outcome = call_plain(&r, APP).answer;
    assert!(r.spawner.requests().is_empty(), "nothing was spawned");
    assert!(setup_frames(&r).is_empty(), "no setup frame");
    assert!(!r.ctx.registry.has_live());
    assert!(matches!(outcome, Err(ReadyError::ShuttingDown)));
}

#[test]
fn a_non_darwin_hold_never_opens_steam() {
    let mut r = rig();
    r.ctx.platform = "linux";
    script_failed(&r, 0, APP, NOT_RUNNING);
    script_ready(&r, 1, APP);
    r.probe.for_spawn(1, vec![probe_ok()]);
    let done = call_plain(&r, APP);
    assert_eq!(done.answer.expect("answers").status, ReadyStatus::Ready);
    assert!(r.opener.opened().is_empty());
    assert_eq!(done.waits, [InitFlatCause::SteamNotRunning]);
}

// ---------------------------------------------------------------------------------------------
// ensure_for_launch: the wait notice and offline-by-choice
// ---------------------------------------------------------------------------------------------

fn notices(r: &Rig) -> Vec<Value> {
    r.frontend
        .emits()
        .into_iter()
        .filter(|(channel, _)| channel == "steamRequestNotice")
        .map(|(_, payload)| payload)
        .collect()
}

fn launch_rig() -> Rig {
    let mut r = rig();
    r.ctx.notice_seq = CountingSeq::new();
    r.ctx.library = ScriptedLibrary::new(APP, "Some Game");
    r
}

#[test]
fn a_hold_pushes_one_wait_notice_and_one_end_with_a_newer_seq_when_the_call_returns() {
    let r = launch_rig();
    script_failed(&r, 0, APP, NOT_RUNNING);
    script_failed(&r, 1, APP, NOT_RUNNING);
    script_ready(&r, 2, APP);
    r.probe.for_spawn(2, vec![probe_ok()]);
    let answer = ensure_for_launch(&r.ctx, APP, false, None, false, false).expect("answers");
    assert_eq!(answer.status, ReadyStatus::Ready);
    assert_eq!(
        notices(&r),
        [
            json!([{
                "appId": APP,
                "title": "Some Game",
                "kind": "bridge-wait-steam-not-running",
                "seq": 1
            }]),
            json!([{
                "appId": APP,
                "title": "Some Game",
                "kind": "bridge-wait-end",
                "seq": 2
            }]),
        ]
    );
}

#[test]
fn a_signed_out_hold_has_its_own_notice_kind() {
    let r = launch_rig();
    script_failed(&r, 0, APP, NOT_SIGNED_IN);
    script_ready(&r, 1, APP);
    r.probe.for_spawn(1, vec![probe_ok()]);
    ensure_for_launch(&r.ctx, APP, false, None, false, false).expect("answers");
    let kinds: Vec<Value> = notices(&r).iter().map(|n| n[0]["kind"].clone()).collect();
    assert_eq!(
        kinds,
        [
            json!("bridge-wait-steam-not-signed-in"),
            json!("bridge-wait-end")
        ]
    );
}

#[test]
fn a_call_that_never_holds_pushes_no_notice() {
    let r = launch_rig();
    script_ready(&r, 0, APP);
    r.probe.for_spawn(0, vec![probe_ok()]);
    ensure_for_launch(&r.ctx, APP, false, None, false, false).expect("answers");
    assert!(notices(&r).is_empty());
}

#[test]
fn the_notice_ends_when_the_budget_runs_out_and_when_shutdown_cuts_the_wait_short() {
    // Budget exhausted: the setup frame and then the end.
    let mut r = launch_rig();
    r.ctx.steam_wait = SteamWaitSchedule {
        budget_ms: 3_000,
        interval_ms: 3_000,
    };
    script_failed(&r, 0, APP, NOT_RUNNING);
    let answer = ensure_for_launch(&r.ctx, APP, false, None, false, false).expect("answers");
    assert_eq!(answer.status, ReadyStatus::SteamNotRunning);
    let kinds: Vec<Value> = notices(&r).iter().map(|n| n[0]["kind"].clone()).collect();
    assert_eq!(
        kinds,
        [
            json!("bridge-wait-steam-not-running"),
            json!("bridge-wait-end")
        ]
    );
    assert_eq!(setup_frames(&r).len(), 1);

    // Shutdown mid-hold: the call fails, the notice still ends.
    let r = launch_rig();
    script_failed(&r, 0, APP, NOT_RUNNING);
    r.clock.schedule_shutdown(1_000);
    let outcome = ensure_for_launch(&r.ctx, APP, false, None, false, false);
    assert!(matches!(outcome, Err(ReadyError::ShuttingDown)));
    let kinds: Vec<Value> = notices(&r).iter().map(|n| n[0]["kind"].clone()).collect();
    assert_eq!(
        kinds,
        [
            json!("bridge-wait-steam-not-running"),
            json!("bridge-wait-end")
        ]
    );
}

#[test]
fn offline_by_the_plays_own_reading_never_asks_the_offline_choice() {
    let mut r = launch_rig();
    let choice = ScriptedOffline::new(Some(false));
    r.ctx.offline = choice.clone();
    script_ready(&r, 0, APP);
    r.probe.for_spawn(0, vec![not_logged_on()]);
    let answer = ensure_for_launch(&r.ctx, APP, true, None, false, false).expect("answers");
    assert_eq!(answer.status, ReadyStatus::Ready);
    assert_eq!(choice.asked(), 0);
    assert!(notices(&r).is_empty());
}

#[test]
fn online_asks_the_choice_once_and_only_a_known_false_holds() {
    // Some(false): signed out, so the launch holds, then a fresh helper is ready.
    let mut r = launch_rig();
    let choice = ScriptedOffline::new(Some(false));
    r.ctx.offline = choice.clone();
    script_ready(&r, 0, APP);
    script_ready(&r, 1, APP);
    r.probe.for_spawn(0, vec![not_logged_on()]);
    r.probe.for_spawn(1, vec![probe_ok()]);
    let answer = ensure_for_launch(&r.ctx, APP, false, None, false, false).expect("answers");
    assert_eq!(answer.status, ReadyStatus::Ready);
    assert_eq!(
        choice.asked(),
        1,
        "asked once, when WHOAMI said not-logged-on"
    );
    assert_eq!(r.spawner.requests().len(), 2);
    assert_eq!(notices(&r).len(), 2);

    // Some(true) and None (unreadable) both launch.
    for answer_of_file in [Some(true), None] {
        let mut r = launch_rig();
        let choice = ScriptedOffline::new(answer_of_file);
        r.ctx.offline = choice.clone();
        script_ready(&r, 0, APP);
        r.probe.for_spawn(0, vec![not_logged_on()]);
        let answer = ensure_for_launch(&r.ctx, APP, false, None, false, false).expect("answers");
        assert_eq!(answer.status, ReadyStatus::Ready, "{answer_of_file:?}");
        assert_eq!(choice.asked(), 1);
        assert_eq!(r.spawner.requests().len(), 1);
    }
}

#[test]
fn a_call_that_is_never_not_logged_on_never_reads_the_choice() {
    let mut r = launch_rig();
    let choice = ScriptedOffline::new(Some(false));
    r.ctx.offline = choice.clone();
    script_ready(&r, 0, APP);
    r.probe.for_spawn(0, vec![probe_ok()]);
    ensure_for_launch(&r.ctx, APP, false, None, false, false).expect("answers");
    assert_eq!(choice.asked(), 0, "read lazily");
}

#[test]
fn the_guard_reaches_the_machine_and_a_playing_answer_pushes_no_notice() {
    let r = launch_rig();
    let asked = Cell::new(0);
    let mut guard = || {
        asked.set(asked.get() + 1);
        true
    };
    let answer =
        ensure_for_launch(&r.ctx, APP, false, Some(&mut guard), false, false).expect("answers");
    assert_eq!(answer.status, ReadyStatus::OtherSessionPlaying);
    assert_eq!(asked.get(), 1);
    assert!(r.spawner.requests().is_empty());
    assert!(notices(&r).is_empty());
}

// ---- WR-03: a stop overtakes an ensure that is already running ----

/// A rig whose Steam never signs in: every spawn fails InitFlat, so the call sits in the 60 s hold, respawning every
/// 3 s on the virtual clock, until something outside ends it.
fn holding_rig() -> Rig {
    let r = rig();
    for index in 0..40 {
        script_failed(&r, index, APP, NOT_SIGNED_IN);
    }
    r
}

/// At virtual time `at_ms`, runs `stop` and records how many helpers had been spawned by then.
fn stop_at(
    r: &Rig,
    at_ms: u64,
    stop: impl FnOnce(&crate::helper::registry::Registry) + Send + 'static,
) -> Arc<std::sync::atomic::AtomicUsize> {
    let spawned_by_then = Arc::new(std::sync::atomic::AtomicUsize::new(usize::MAX));
    let (registry, spawner, seen) = (
        r.ctx.registry.clone(),
        r.spawner.clone(),
        spawned_by_then.clone(),
    );
    r.clock.schedule(
        at_ms,
        Box::new(move || {
            stop(&registry);
            seen.store(
                spawner.requests().len(),
                std::sync::atomic::Ordering::SeqCst,
            );
        }),
    );
    spawned_by_then
}

#[test]
fn a_users_stop_of_the_app_during_the_steam_hold_spawns_and_registers_no_helper_afterwards() {
    let r = holding_rig();
    let at_stop = stop_at(&r, 4_000, |registry| {
        registry.stop(APP);
    });
    let done = call_plain(&r, APP);
    assert!(matches!(done.answer, Err(ReadyError::Stopped)));
    let at_stop = at_stop.load(std::sync::atomic::Ordering::SeqCst);
    assert!((1..40).contains(&at_stop), "mid-hold: {at_stop}");
    assert_eq!(
        r.spawner.requests().len(),
        at_stop,
        "no spawn after the Stop"
    );
    assert!(r.ctx.registry.get(APP).is_none());
    assert!(setup_frames(&r).is_empty());
}

#[test]
fn a_stop_of_another_app_does_not_overtake_the_hold() {
    let r = rig();
    for index in 0..2 {
        script_failed(&r, index, APP, NOT_SIGNED_IN);
    }
    script_ready(&r, 2, APP);
    r.probe.for_spawn(2, vec![probe_ok()]);
    stop_at(&r, 1_000, |registry| {
        registry.stop("777");
    });
    let answer = call_plain(&r, APP).answer.expect("answers");
    assert_eq!(answer.status, ReadyStatus::Ready);
    assert_eq!(r.spawner.requests().len(), 3);
}

#[test]
fn a_call_that_starts_after_a_stop_is_not_overtaken_by_it() {
    let r = rig();
    r.ctx.registry.stop(APP);
    script_ready(&r, 0, APP);
    r.probe.for_spawn(0, vec![probe_ok()]);
    let answer = call_plain(&r, APP).answer.expect("answers");
    assert_eq!(answer.status, ReadyStatus::Ready);
    assert_eq!(r.spawner.requests().len(), 1);
}

#[test]
fn the_machines_own_replacements_never_overtake_their_own_call() {
    // The 480 fallback retires the full helper, a Steam hold retires each held helper, and a failed InitFlat is
    // retired at the start: none of those is a stop, so each call goes on to its answer.
    let r = rig();
    script_ready(&r, 0, APP);
    script_ready(&r, 1, "480");
    r.probe.for_spawn(0, vec![probe_not_inited()]);
    r.probe.for_spawn(1, vec![probe_ok()]);
    let answer = call_plain(&r, APP).answer.expect("answers");
    assert_eq!(answer.status, ReadyStatus::FallbackIdentity);
    assert_eq!(r.spawner.requests().len(), 2);
}

// ---------------------------------------------------------------------------------------------
// The Steam Cloud download (261230-vn4)
// ---------------------------------------------------------------------------------------------

const SYNCED: CloudVerdict = CloudVerdict::Ready {
    has_cloud: HasCloud::Yes,
};

fn cloud_off(reason: CloudOff) -> CloudVerdict {
    CloudVerdict::Off {
        reason,
        has_cloud: HasCloud::Yes,
    }
}

/// [`call_cloud_while`] with no game running, as a new Play after the last game ended.
fn call_cloud(
    r: &Rig,
    verdict: CloudVerdict,
    takes_ms: u64,
    guard: Option<&mut dyn FnMut() -> bool>,
    during: &dyn Fn(),
) -> (Result<EnsureAnswer, ReadyError>, u32) {
    call_cloud_while(r, false, verdict, takes_ms, guard, during)
}

/// One `ensure_ready` whose download answers `verdict` after `takes_ms` of virtual time, counting the asks.
fn call_cloud_while(
    r: &Rig,
    game_running: bool,
    verdict: CloudVerdict,
    takes_ms: u64,
    guard: Option<&mut dyn FnMut() -> bool>,
    during: &dyn Fn(),
) -> (Result<EnsureAnswer, ReadyError>, u32) {
    let mut asked = 0;
    let mut on_wait = |_| {};
    let mut offline = || true;
    let mut download = || {
        asked += 1;
        r.clock.advance(takes_ms);
        during();
        verdict
    };
    let answer = ensure_ready(
        &r.ctx,
        APP,
        EnsureOptions {
            on_waiting_for_steam: &mut on_wait,
            offline_by_choice: &mut offline,
            guard: guard.map(|g| -> &mut dyn FnMut() -> bool { g }),
            cloud: Some(&mut download),
            game_running,
        },
    );
    (answer, asked)
}

fn has_cloud_argument(argv: &[String]) -> bool {
    argv.windows(2).any(|w| w == ["--cloud", "ready"])
}

fn ready_rig() -> Rig {
    let r = rig();
    script_ready(&r, 0, APP);
    r.probe.for_spawn(0, vec![probe_ok()]);
    r
}

#[test]
fn a_finished_download_spawns_the_helper_with_cloud_ready_and_the_answer_carries_it() {
    let r = ready_rig();
    let (answer, asked) = call_cloud(&r, SYNCED, 0, None, &|| {});
    let answer = answer.expect("answers");
    assert_eq!(asked, 1);
    assert!(has_cloud_argument(&argv_of(&r, 0)), "{:?}", argv_of(&r, 0));
    assert_eq!(answer.cloud, SYNCED);
    assert_eq!(answer.to_json().get("cloud"), None, "not on the wire");
}

#[test]
fn every_other_verdict_spawns_without_the_argument_and_still_launches() {
    for reason in [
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
    ] {
        let r = ready_rig();
        let (answer, _) = call_cloud(&r, cloud_off(reason), 0, None, &|| {});
        let answer = answer.expect("answers");
        assert!(answer.ready, "{reason:?}");
        assert_eq!(answer.cloud, cloud_off(reason));
        assert_eq!(
            argv_of(&r, 0),
            ["--appid", APP, "--port", "0"],
            "{reason:?}"
        );
    }
}

#[test]
fn the_download_follows_a_guard_that_passed_and_never_one_that_did_not() {
    let r = rig();
    let mut playing = || true;
    let (answer, asked) = call_cloud(&r, SYNCED, 0, Some(&mut playing), &|| {});
    assert_eq!(
        answer.expect("answers").status,
        ReadyStatus::OtherSessionPlaying
    );
    assert_eq!(asked, 0);
    assert!(r.spawner.requests().is_empty());
}

#[test]
fn a_live_entry_with_cloud_off_is_reused_and_keeps_its_verdict() {
    let r = ready_rig();
    r.probe.for_spawn(0, vec![probe_ok(), probe_ok()]);
    let (first, _) = call_cloud(&r, cloud_off(CloudOff::Conflict), 0, None, &|| {});
    assert!(first.expect("answers").ready);
    let (second, asked) = call_cloud(&r, SYNCED, 0, None, &|| {});
    assert_eq!(asked, 0);
    assert_eq!(r.spawner.requests().len(), 1);
    assert_eq!(
        second.expect("answers").cloud,
        cloud_off(CloudOff::Conflict)
    );
}

#[test]
fn a_cloud_ready_entry_is_reused_while_its_game_is_running() {
    let r = ready_rig();
    r.probe.for_spawn(0, vec![probe_ok(), probe_ok()]);
    let (first, _) = call_cloud(&r, SYNCED, 0, None, &|| {});
    assert!(first.expect("answers").ready);
    let (second, asked) = call_cloud_while(&r, true, SYNCED, 0, None, &|| {});
    assert_eq!(asked, 0, "nothing is downloaded under a running game");
    assert_eq!(r.spawner.requests().len(), 1);
    assert!(!r.spawner.stop_tokens()[0].is_cancelled());
    assert_eq!(second.expect("answers").cloud, SYNCED);
}

/// A leaked helper (no monitor, a launch that failed late, anything nobody thought of) must not hand the next Play the
/// files as they were when it was spawned.
#[test]
fn a_cloud_ready_entry_with_no_running_game_is_stopped_then_guarded_downloaded_and_respawned() {
    let r = ready_rig();
    script_ready(&r, 1, APP);
    r.probe.for_spawn(1, vec![probe_ok()]);
    let (first, _) = call_cloud(&r, SYNCED, 0, None, &|| {});
    assert!(first.expect("answers").ready);
    let leaked = r.ctx.registry.get(APP).expect("left registered");

    // The child ends 200 ms after it is told to.
    let spawner = r.spawner.clone();
    r.clock.schedule(
        r.clock.now_ms() + 200,
        Box::new(move || {
            spawner.exit(
                0,
                HelperExit {
                    code: None,
                    signal: Some(15),
                },
            );
        }),
    );
    let events = std::cell::RefCell::new(Vec::new());
    let mut guard = || {
        events.borrow_mut().push((
            "guard",
            r.spawner.stop_tokens()[0].is_cancelled(),
            leaked.snapshot().exited,
        ));
        false
    };
    let (second, asked) = call_cloud(&r, SYNCED, 0, Some(&mut guard), &|| {
        events.borrow_mut().push((
            "download",
            r.spawner.stop_tokens()[0].is_cancelled(),
            leaked.snapshot().exited,
        ));
        assert_eq!(r.spawner.requests().len(), 1, "before the respawn");
    });
    assert_eq!(
        *events.borrow(),
        [("guard", true, true), ("download", true, true)],
        "stopped and gone, then the guard, then the download"
    );
    assert_eq!(asked, 1);
    assert_eq!(r.spawner.requests().len(), 2);
    assert!(has_cloud_argument(&argv_of(&r, 1)), "{:?}", argv_of(&r, 1));
    assert_eq!(second.expect("answers").cloud, SYNCED);
}

#[test]
fn a_stopped_helper_that_does_not_end_is_replaced_with_cloud_off() {
    let r = ready_rig();
    script_ready(&r, 1, APP);
    r.probe.for_spawn(1, vec![probe_ok()]);
    let (first, _) = call_cloud(&r, SYNCED, 0, None, &|| {});
    assert!(first.expect("answers").ready);
    let before = r.clock.now_ms();
    let (second, asked) = call_cloud(&r, SYNCED, 0, None, &|| {});
    let second = second.expect("answers");
    assert!(r.clock.now_ms() - before >= 5_000, "it was waited for");
    assert!(second.ready, "the game still starts");
    assert_eq!(asked, 0, "Steam still has the app open");
    assert!(!has_cloud_argument(&argv_of(&r, 1)), "{:?}", argv_of(&r, 1));
    assert_eq!(second.cloud, cloud_off(CloudOff::NoAnswer));
}

#[test]
fn an_unreachable_helper_is_not_left_registered() {
    let r = rig();
    script_ready(&r, 0, APP);
    r.probe.for_spawn(0, vec![ProbeResult::default(); 6]);
    let (answer, _) = call_cloud(&r, SYNCED, 0, None, &|| {});
    assert_eq!(answer.expect("answers").status, ReadyStatus::Unreachable);
    assert!(r.spawner.stop_tokens()[0].is_cancelled());
    assert!(!r.ctx.registry.has_live());

    // One with cloud off stays registered, as the recordings have it.
    let r = rig();
    script_ready(&r, 0, APP);
    r.probe.for_spawn(0, vec![ProbeResult::default(); 6]);
    let (answer, _) = call_cloud(&r, cloud_off(CloudOff::Refused), 0, None, &|| {});
    assert_eq!(answer.expect("answers").status, ReadyStatus::Unreachable);
    assert!(r.ctx.registry.has_live());
}

#[test]
fn the_480_fallback_asks_nothing_gets_no_argument_and_reports_what_the_game_has() {
    let r = rig();
    script_ready(&r, 0, APP);
    script_ready(&r, 1, "480");
    r.probe.for_spawn(0, vec![probe_not_inited()]);
    r.probe.for_spawn(1, vec![probe_ok()]);
    let (answer, asked) = call_cloud(&r, SYNCED, 0, None, &|| {});
    let answer = answer.expect("answers");
    assert_eq!(answer.status, ReadyStatus::FallbackIdentity);
    assert_eq!(asked, 1, "for the full helper only");
    assert!(!has_cloud_argument(&argv_of(&r, 1)), "{:?}", argv_of(&r, 1));
    assert_eq!(answer.cloud, cloud_off(CloudOff::IdentityOnly));
}

#[test]
fn a_stop_during_the_download_spawns_nothing() {
    let r = rig();
    let (answer, asked) = call_cloud(&r, SYNCED, 0, None, &|| {
        r.ctx.registry.stop(APP);
    });
    assert!(matches!(answer, Err(ReadyError::Stopped)));
    assert_eq!(asked, 1);
    assert!(r.spawner.requests().is_empty());
    assert!(!r.ctx.registry.has_live());
}

#[test]
fn a_shutdown_during_the_download_spawns_nothing() {
    let r = rig();
    let (answer, _) = call_cloud(&r, SYNCED, 0, None, &|| {
        r.ctx.shutdown.token().cancel();
    });
    assert!(matches!(answer, Err(ReadyError::ShuttingDown)));
    assert!(r.spawner.requests().is_empty());
}

#[test]
fn a_long_download_asks_the_guard_again_and_a_session_that_began_meanwhile_stops_the_spawn() {
    let r = rig();
    let asks = Cell::new(0);
    let mut guard = || {
        asks.set(asks.get() + 1);
        asks.get() > 1
    };
    let (answer, _) = call_cloud(&r, SYNCED, 5_000, Some(&mut guard), &|| {});
    assert_eq!(
        answer.expect("answers").status,
        ReadyStatus::OtherSessionPlaying
    );
    assert_eq!(asks.get(), 2);
    assert!(r.spawner.requests().is_empty());

    // A short one does not.
    let r = ready_rig();
    let asks = Cell::new(0);
    let mut guard = || {
        asks.set(asks.get() + 1);
        false
    };
    let (answer, _) = call_cloud(&r, SYNCED, 4_999, Some(&mut guard), &|| {});
    assert!(answer.expect("answers").ready);
    assert_eq!(asks.get(), 1);
}

/// The Steam hold: every respawn downloads again, and the time spent downloading is not taken from the 60 s wait.
#[test]
fn the_steam_hold_downloads_before_each_respawn_without_spending_its_budget() {
    let spawns_of = |takes_ms: u64, verdict: CloudVerdict| {
        let r = rig();
        for index in 0..40 {
            script_failed(&r, index, APP, NOT_SIGNED_IN);
        }
        let (answer, asked) = call_cloud(&r, verdict, takes_ms, None, &|| {});
        assert_eq!(
            answer.expect("answers").status,
            ReadyStatus::SteamNotSignedIn
        );
        (r.spawner.requests().len(), asked)
    };
    let not_synced = cloud_off(CloudOff::Unavailable);
    let (instant_spawns, instant_asks) = spawns_of(0, not_synced);
    assert_eq!(usize::try_from(instant_asks).unwrap(), instant_spawns);
    let (slow_spawns, slow_asks) = spawns_of(4_000, not_synced);
    assert_eq!(slow_spawns, instant_spawns, "as many tries as before");
    assert_eq!(usize::try_from(slow_asks).unwrap(), slow_spawns);
    // A download that hangs and does not end ready is waited for once.
    let (hung_spawns, hung_asks) = spawns_of(45_000, cloud_off(CloudOff::Timeout));
    assert_eq!(hung_spawns, instant_spawns);
    assert_eq!(hung_asks, 1);
}

/// Steam offline by the user's choice can sync nothing, so a download that said ready does not reach the helper.
#[test]
fn offline_by_choice_at_whoami_replaces_the_cloud_ready_helper_with_one_with_cloud_off() {
    let r = ready_rig();
    script_ready(&r, 1, APP);
    r.probe.for_spawn(0, vec![not_logged_on()]);
    r.probe.for_spawn(1, vec![not_logged_on()]);
    let guard_asks = Cell::new(0);
    let mut guard = || {
        guard_asks.set(guard_asks.get() + 1);
        false
    };
    // The child ends as soon as the clock moves.
    let spawner = r.spawner.clone();
    r.clock.schedule(
        600,
        Box::new(move || {
            spawner.exit(
                0,
                HelperExit {
                    code: None,
                    signal: Some(15),
                },
            );
        }),
    );
    let (answer, asked) = call_cloud(&r, SYNCED, 0, Some(&mut guard), &|| {});
    let answer = answer.expect("answers");
    assert_eq!(answer.status, ReadyStatus::Ready);
    assert_eq!(asked, 1, "not downloaded again");
    assert_eq!(guard_asks.get(), 2, "once before each spawn");
    assert_eq!(r.spawner.requests().len(), 2);
    assert!(has_cloud_argument(&argv_of(&r, 0)), "{:?}", argv_of(&r, 0));
    assert!(
        !argv_of(&r, 1).iter().any(|a| a == "--cloud"),
        "{:?}",
        argv_of(&r, 1)
    );
    assert!(r.spawner.stop_tokens()[0].is_cancelled());
    assert!(!r.spawner.stop_tokens()[1].is_cancelled());
    assert_eq!(answer.secret.as_deref(), Some(secret_of(&r, 1).as_str()));
    assert_eq!(answer.cloud, cloud_off(CloudOff::Offline));
}

/// The same arm with nothing downloaded keeps the one helper it has.
#[test]
fn offline_by_choice_with_cloud_off_already_spawns_once() {
    let r = ready_rig();
    r.probe.for_spawn(0, vec![not_logged_on()]);
    let (answer, _) = call_cloud(&r, cloud_off(CloudOff::Refused), 0, None, &|| {});
    assert!(answer.expect("answers").ready);
    assert_eq!(r.spawner.requests().len(), 1);
}

#[test]
fn the_launch_downloads_only_when_told_to_and_never_offline() {
    for (offline, download, runs) in [(false, false, 0), (true, true, 0), (false, true, 1)] {
        let mut r = ready_rig();
        let run = Arc::new(CountingRun::default());
        r.ctx.helper_run = run.clone();
        let answer =
            ensure_for_launch(&r.ctx, APP, offline, None, download, false).expect("answers");
        assert!(answer.ready, "cloud never stops a launch");
        assert_eq!(run.0.load(std::sync::atomic::Ordering::SeqCst), runs);
        assert!(!has_cloud_argument(&argv_of(&r, 0)));
    }
}

/// Counts the runs and answers none of them.
#[derive(Default)]
struct CountingRun(std::sync::atomic::AtomicU32);

impl gamelib_steaminstall::ports::HelperRun for CountingRun {
    fn run(
        &self,
        _: Vec<String>,
        _: std::time::Duration,
    ) -> gamelib_steaminstall::ports::HelperOutput {
        self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        gamelib_steaminstall::ports::HelperOutput::default()
    }
}
