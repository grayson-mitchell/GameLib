//! The install flow's depot leg, placement and its error exits (95.2-06, 95.2-07): the Rust twin of
//! `installBridgeGameLeased` (`gameInstallBridge.ts`) up to the scan verdict.
//!
//! The flow clears the finalized marker, runs the depot download in process into the bottle's own `steamapps`
//! (`os: "windows"`, `pollerSource: "bridge"`, the install args unchanged) and reads its result. A
//! `deferredToSetup` result (a dialog owns the next step, nothing was downloaded) and an `abort` (a user cancel,
//! never a bridge failure) answer as they are with no frame. Any other non-`done` result is the error exit
//! ([`fail_exit`]): the app is marked bridge-failed, the finalized marker is set and exactly one
//! `gameStatusUpdate` `done` is sent, as the TypeScript `clearFinishing` did.
//!
//! A `done` download continues (95.2-07) in the TypeScript order: the Windows launch exe is resolved (none is a
//! `steamBridgeSetupRequired` `launch-exe-not-resolved` frame and the error exit), the game's install root is
//! derived from it ([`resolve_bridge_game_install_root`]), the shim is placed, and the placement's dead ends
//! run: a placement `error` and an x86 `shim-not-built` take the error exit; a win64 `shim-not-built` (no
//! 64-bit shim was ever built to try) clears the spent forced route, persists the prescreen `x64`, stops the
//! install poll, removes the per-game bottle with the facts the caller passed when it holds nothing but the game,
//! and otherwise only the game (quick 261231-cdj; a refusal is logged and the dead end carries on), sends `win64-no-shim` and takes the error exit. A placement that carries a scan verdict
//! then has it persisted.
//!
//! 95.2-08 continues in the TypeScript order ([`placement`]): the DRM signal ([`drm_signal`]: an absent member
//! changes nothing, `null` clears a stale `ceg`, `ceg` writes it, reports the detected fix and stops the install
//! unless the user forced the bridge, [`ceg_dead_end`]), the `placed-miss` log, the prescreen reconcile, the
//! installed flip when the game's root is known, the failed-flag clear, the finishing status, the shared redists
//! (the one `allowLogon` call, never fatal), the finishing status again, the launch DRM-wrapper scan and its CEG
//! markers, the `mode` verdict write, then the owed finish ([`super::finish::owe`]) and the answer. Only this
//! success path owes the finish: every other path has sent its own terminal `done`.
//!
//! The terminal guard ([`FinishGuard`]): a panic anywhere in the flow still ends the install, by setting the
//! finalized marker and sending one `done` (no toast, nothing owed); the op then answers its `panic` word.
//!
//! A verdict writer answers `Ok(false)` when the store holds no entry for the app (the Rust never fabricates
//! one, Pitfall 5): that is logged as `verdict not recorded` and is never a failure.
//!
//! The wire answer is `{ result, drmPrefetch }`; `drmPrefetch` is `{ drmWrapper: "steamstub", cegMarkers }` only
//! when the resolved mode is `steamclient-layer`, else `null` (the TypeScript also prefetched for a SteamStub exe
//! that carried CEG markers; the port does not, Pitfall 10).
//!
//! Secret hygiene (T-28-04): the log lines name the op and a word, never an argument, a path or a record.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;

use gamelib_steaminstall::bridge_contents::scan_bridge_bottle;
use gamelib_steaminstall::bridge_facts::{
    bottle_dir, bottle_steam_root, bottle_steamapps_dir, bridge_bottle_name_for,
};
use gamelib_steaminstall::plan::CancelToken;
use serde_json::{json, Value};

use super::finish::{owe, OwedKind};
use super::root::{resolve_bridge_game_install_root, resolve_bridge_mode};
use super::{InstallArgs, InstallCtx, RemovalFacts, FINISHING_CONTEXT};
use crate::drm_stamp::{detect_exe_steam_drm, detect_launch_drm_wrapper, DrmSignal, Wrapper};
use crate::maintenance::remove_all::{remove_only_the_game, GameGone, GameStays};
use crate::maintenance::MaintenanceCtx;
use crate::place::PlaceArgs;
use crate::ports::BridgeCtx;
use crate::redist::RedistInstallArgs;
use crate::verdict::{
    read_bridge_verdict, set_steam_api_prescreen, set_user_route, write_drm_verdict,
    write_mode_verdict, write_scan_verdict, BridgeMode, SteamApi, UserRoute, VerdictDrm,
};

/// The renderer channel a status change goes out on (and the bus event of the same name).
const STATUS_CHANNEL: &str = "gameStatusUpdate";

/// The finalized-marker op on the steampoll host.
const FINALIZED_OP: &str = "steampoll_bridge_finalized";

/// The renderer channel the bridge's dead ends offer the bottled fallback on (a frame only, no bus event).
const SETUP_REQUIRED_CHANNEL: &str = "steamBridgeSetupRequired";

/// The steampoll op that stops the install poll.
const POLL_STOP_OP: &str = "steampoll_install_stop";

/// The engine op that removes the per-game bridge bottle.
pub(crate) const REMOVE_BRIDGE_OP: &str = "engine_bottle_remove_bridge";

/// The install arg the user's forced "Try the bridge anyway" sets.
const FORCE_ARG: &str = "steamForceWindowsViaBottle";

/// The placement's `shim-not-built` error text (`gameInstallBridge.ts`, byte for byte).
const SHIM_NOT_BUILT: &str = "Bridge shim has not been built yet (packaging step pending)";

/// What a placement reply that is not a placement result reads (`parsePlaceShimReply`'s `PLACE_MALFORMED`).
const PLACE_MALFORMED: &str = "steambridge_place_shim answered a malformed reply";

/// The statuses a placement answers.
const PLACE_STATUSES: [&str; 7] = [
    "placed",
    "already-placed",
    "placed-miss",
    "no-steam-api",
    "withheld",
    "shim-not-built",
    "error",
];

/// The fail-closed install failure `parseInstallReply` (`installReplies.ts`) gives a depot reply it cannot read:
/// the generic install copy, English, with a retry. What a depot port `Err`, a malformed reply and a bottle path
/// that is not UTF-8 all read.
pub(crate) fn generic_install_error() -> Value {
    json!({
        "status": "error",
        "error": "The Steam download failed.",
        "errorAction": "retry"
    })
}

/// The wire answer of the op with no DRM prefetch.
fn answer(result: Value) -> Value {
    answer_with(result, Value::Null)
}

/// The wire answer of the op: `{ result, drmPrefetch }`.
fn answer_with(result: Value, drm_prefetch: Value) -> Value {
    json!({ "result": result, "drmPrefetch": drm_prefetch })
}

/// The terminal guard (Pitfall 1, Pattern 4): taken at the start of [`run`], settled when the flow returns. A
/// flow that panics never reaches the settle, so the drop ends the install the way the TypeScript's `finally`
/// did: it sets the finalized marker and sends the one `done` that clears the tile. No toast is sent and nothing
/// is owed (the install did not finish), and the drop never panics itself.
struct FinishGuard<'a> {
    ctx: &'a InstallCtx,
    app_id: &'a str,
    settled: bool,
}

impl Drop for FinishGuard<'_> {
    fn drop(&mut self) {
        if self.settled {
            return;
        }
        let (ctx, app) = (self.ctx, self.app_id);
        let sent = catch_unwind(AssertUnwindSafe(|| {
            log::error!("steambridge_install: the install ended abnormally for {app}");
            set_finalized(ctx, app, true);
            send_status(ctx, app, "done", None);
        }));
        if sent.is_err() {
            log::error!("steambridge_install: the terminal frame was not sent for {app}");
        }
    }
}

/// Sends one `gameStatusUpdate` frame to the renderer and the same payload to the app-runtime bus
/// (`sendGameStatusUpdate`). `context` is the status context word, when the status carries one.
pub(crate) fn send_status(ctx: &InstallCtx, app_id: &str, status: &str, context: Option<&str>) {
    let mut payload = json!({ "appName": app_id, "runner": "steam", "status": status });
    if let Some(context) = context {
        payload["context"] = json!(context);
    }
    ctx.frontend.emit(STATUS_CHANNEL, json!([payload.clone()]));
    ctx.frontend.bus(STATUS_CHANNEL, payload);
}

/// Sets or clears the bridge poller's finalized marker for `app_id` (`setBridgeInstallFinalized`). A failure is
/// logged as a word and never fatal (80-REVIEW C-WR-02): the marker is a display hint.
pub(crate) fn set_finalized(ctx: &InstallCtx, app_id: &str, finalized: bool) {
    let args = json!({ "appId": app_id, "finalized": finalized });
    if ctx.poll.op(FINALIZED_OP, args).is_err() {
        log::warn!("steambridge_install: the finalized marker was not written");
    }
}

/// The error exit: marks the app bridge-failed, sets the finalized marker and sends the one `done` frame that
/// settles the tile (`clearFinishing`), then answers `result` as it is.
pub(crate) fn fail_exit(ctx: &InstallCtx, app_id: &str, result: Value) -> Value {
    fail_exit_with(ctx, app_id, result, None)
}

/// [`fail_exit`] with a `steamBridgeSetupRequired` frame sent after the failed mark and before the settling
/// `done` (the TypeScript sent it from the install, then the driver's `clearFinishing` sent the `done`).
fn fail_exit_with(
    ctx: &InstallCtx,
    app_id: &str,
    result: Value,
    setup_required: Option<Value>,
) -> Value {
    if ctx.library.bridge_failed(app_id, true).is_err() {
        log::warn!("steambridge_install: the bridge-failed mark was not written");
    }
    if let Some(frame) = setup_required {
        ctx.frontend.emit(SETUP_REQUIRED_CHANNEL, json!([frame]));
    }
    set_finalized(ctx, app_id, true);
    send_status(ctx, app_id, "done", None);
    answer(result)
}

/// The `steamBridgeSetupRequired` frame: `reason`, the fallback on offer, `missingSymbols` when the dead end
/// names them and `forceWindowsViaBottle` only when the install args forced the bridge.
fn setup_required(
    app_id: &str,
    reason: &str,
    missing_symbols: Option<&[&str]>,
    forced: bool,
) -> Value {
    let mut frame = json!({ "appName": app_id, "reason": reason });
    if let Some(symbols) = missing_symbols {
        frame["missingSymbols"] = json!(symbols);
    }
    frame["fallbackAvailable"] = json!(true);
    if forced {
        frame["forceWindowsViaBottle"] = json!(true);
    }
    frame
}

/// `{ status: "error", error }`, the result the dead ends answer.
fn error_result(text: &str) -> Value {
    json!({ "status": "error", "error": text })
}

/// A word from an engine answer, safe for a log line: lowercase letters, digits and `-` up to 40 long, else
/// `unspecified`. Nothing else from an answer reaches a log (T-28-04).
pub(crate) fn log_word(answer: &Value, member: &str) -> String {
    answer
        .get(member)
        .and_then(Value::as_str)
        .filter(|w| {
            !w.is_empty()
                && w.len() <= 40
                && w.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        })
        .unwrap_or("unspecified")
        .to_string()
}

/// Logs a verdict writer's answer: `Ok(false)` is nothing written, never a failure. It covers an app with no
/// library entry (Pitfall 5), a non-numeric app id and a refused change, so this line names no cause: the
/// writer logs the real reason of a refusal itself (IN-03).
pub(crate) fn log_unrecorded(app_id: &str, written: Result<bool, String>) {
    match written {
        Ok(true) => {}
        Ok(false) => log::info!("steambridge_install: verdict not recorded for {app_id}"),
        Err(_) => log::warn!("steambridge_install: a verdict write failed for {app_id}"),
    }
}

/// The `result` of a depot reply when it is an install result (`done`, `error` or `abort`), else the generic
/// failure: a reply that cannot be read never reads as a success.
fn depot_result(reply: Result<Value, String>) -> Value {
    let Ok(reply) = reply else {
        return generic_install_error();
    };
    match reply.get("result") {
        Some(result)
            if result
                .get("status")
                .and_then(Value::as_str)
                .is_some_and(|s| matches!(s, "done" | "error" | "abort")) =>
        {
            result.clone()
        }
        _ => generic_install_error(),
    }
}

/// The flow. `bridge` is the bridge context the verdict writers read; `cancel` is the op's own token (cancelled
/// by `steaminstall_cancel` by app id and by a quit). The token is read once, at entry, as the TypeScript's
/// `signal.aborted` guard was. A cancel reaches the depot and the redist pass through their own tracked ops,
/// but one that lands between the two does not stop the placement. Every path that returns has sent its own
/// terminal frames (or, for a deferred or aborted download, none by design); a path that unwinds is ended by
/// [`FinishGuard`].
pub(crate) fn run(
    bridge: &BridgeCtx,
    ctx: &InstallCtx,
    args: &InstallArgs,
    bottle: &str,
    cancel: &CancelToken,
) -> Value {
    let mut guard = FinishGuard {
        ctx,
        app_id: args.app_id.as_str(),
        settled: false,
    };
    let out = run_flow(bridge, ctx, args, bottle, cancel);
    guard.settled = true;
    out
}

fn run_flow(
    bridge: &BridgeCtx,
    ctx: &InstallCtx,
    args: &InstallArgs,
    bottle: &str,
    cancel: &CancelToken,
) -> Value {
    let app = args.app_id.as_str();
    // Cancelled before anything ran (a queue cancel that landed while this call waited): the tile settles and
    // the call answers `abort`, as the TypeScript's `signal.aborted` guard did.
    if cancel.is_cancelled() {
        send_status(ctx, app, "done", None);
        return answer(json!({ "status": "abort" }));
    }
    // A new install must show finishing again (quick 261031-ihs).
    set_finalized(ctx, app, false);
    let Some(target) = bottle_steamapps_dir(&ctx.user_home, bottle)
        .to_str()
        .map(str::to_string)
    else {
        return fail_exit(ctx, app, generic_install_error());
    };
    let result = depot_result(ctx.depot.install(json!({
        "appId": app,
        "os": "windows",
        "targetSteamappsDirOverride": target,
        "pollerSource": "bridge",
        "installArgs": Value::Object(args.install_args.clone()),
    })));
    // A Steam client that is not installed or never launched reports `done` with `deferredToSetup`: a dialog
    // owns the next step, nothing was downloaded, and it is not a bridge failure (quick 261027-tot).
    if result.get("deferredToSetup").and_then(Value::as_bool) == Some(true) {
        return answer(result);
    }
    let status = result.get("status").and_then(Value::as_str);
    // A user cancel is not a bridge failure; marking it would route the reinstall to bottled Steam (59-REVIEW CR-02).
    if status == Some("abort") {
        return answer(result);
    }
    if status != Some("done") {
        return fail_exit(ctx, app, result);
    }
    placement(bridge, ctx, args, bottle, result)
}

/// A placement reply that is not a placement result reads as `{ status: "error", error }` (`parsePlaceShimReply`'s
/// `PLACE_MALFORMED`); a reply with a known status is kept as it is. Shared with the update and verify follow-ups.
pub(crate) fn normalize_placed(placed: Value) -> Value {
    let status = placed.get("status").and_then(Value::as_str);
    if status.is_some_and(|s| PLACE_STATUSES.contains(&s)) {
        placed
    } else {
        error_result(PLACE_MALFORMED)
    }
}

/// Placement and what follows a finished download, in the TypeScript order. `result` is the depot's `done`.
fn placement(
    bridge: &BridgeCtx,
    ctx: &InstallCtx,
    args: &InstallArgs,
    bottle: &str,
    result: Value,
) -> Value {
    let app = args.app_id.as_str();
    let forced = args.install_args.get(FORCE_ARG) == Some(&Value::Bool(true));
    // A rejected or unreadable resolve narrows to no exe, so it never throws into the install.
    let Some(exe) = ctx.steps.resolve_launch_exe(app) else {
        log::warn!(
            "steambridge_install: no Windows launch executable resolved for {app}, shim not placed"
        );
        let frame = setup_required(app, "launch-exe-not-resolved", None, forced);
        return fail_exit_with(
            ctx,
            app,
            error_result(&format!(
                "Could not resolve a Windows launch executable for appId {app}"
            )),
            Some(frame),
        );
    };
    let install_root = resolve_bridge_game_install_root(&ctx.user_home, bottle, Path::new(&exe))
        .and_then(|root| root.to_str().map(str::to_string));
    let placed = ctx.steps.place_shim(&PlaceArgs {
        app_id: app.to_string(),
        game_exe_path: exe.clone(),
        bottle_name: Some(bottle.to_string()),
        persisted_interface_versions: None,
        persisted_original_fingerprints: None,
        game_install_root: install_root.clone(),
    });
    let placed = normalize_placed(placed);
    let status = placed["status"].as_str().unwrap_or("error");
    if status == "error" || status == "shim-not-built" {
        let text = if status == "shim-not-built" {
            SHIM_NOT_BUILT.to_string()
        } else {
            placed["error"]
                .as_str()
                .unwrap_or(PLACE_MALFORMED)
                .to_string()
        };
        log::warn!("steambridge_install: shim placement failed for {app} ({status})");
        if status == "shim-not-built" && placed["arch"].as_str() == Some("x64") {
            return win64_no_shim(bridge, ctx, args, forced, &text);
        }
        return fail_exit(ctx, app, error_result(&text));
    }
    // A placement carries a verdict for `placed`, `placed-miss` and `no-steam-api`; `already-placed` (a
    // byte-identical no-op) carries none and leaves whatever was persisted untouched.
    if let Some(verdict) = placed.get("verdict").filter(|v| !v.is_null()) {
        log_unrecorded(app, write_scan_verdict(bridge.store.as_ref(), app, verdict));
    }
    // Quick 261024-br4: a CEG exe needs the Windows Steam client, which a bridge bottle does not have, so the
    // install stops and offers the bottled fallback through the one `drm-wrapped` frame (the narrow DRM
    // fallback, never a general route). A forced bridge (D-51-11) is honoured and the install continues.
    if let Some(markers) = drm_signal(bridge, ctx, app, &placed) {
        return ceg_dead_end(ctx, args, forced, &markers);
    }
    if status == "placed-miss" {
        log::warn!(
            "steambridge_install: shim coverage miss for {app} ({} missing symbols); the shim was placed anyway",
            placed["verdict"]["missingSymbols"]
                .as_array()
                .map_or(0, Vec::len)
        );
    }
    reconcile_prescreen(bridge, app, &placed);

    // The synchronous flip is the real completion signal for the bridge path: the depot download and the shim
    // placement have both succeeded by here (24-13).
    if let Some(root) = &install_root {
        if ctx.library.bridge_installed(app, root).is_err() {
            log::warn!("steambridge_install: the installed record was not written for {app}");
        }
    }
    // A successful (re)install un-poisons the session so the next eligibility check routes back to the bridge.
    if ctx.library.bridge_failed(app, false).is_err() {
        log::warn!("steambridge_install: the bridge-failed mark was not cleared for {app}");
    }

    // The shared redists download under THIS install's logon, so Play never needs one. Never fails the install.
    send_status(ctx, app, "installing", Some(FINISHING_CONTEXT));
    redist_step(
        ctx,
        app,
        args.bottle_settings.as_ref(),
        args.redist_skipped.as_deref(),
    );
    send_status(ctx, app, "installing", Some(FINISHING_CONTEXT));
    let drm_prefetch = resolve_mode(bridge, ctx, app, bottle, &exe);

    // The only path that owes the finish: every other path above has sent its own terminal `done`.
    owe(ctx, app, OwedKind::Install);
    answer_with(result, drm_prefetch)
}

/// `persistBridgeDrmSignal`: persists the placement's DRM signal and decides whether it is a dead end. An absent
/// `drm` member (not checked, or the PE did not parse) leaves the stored value alone; `null` (parsed, not CEG)
/// clears a stale `ceg`; a CEG signal is written, reported as a detected fix (before the forced-route check, so a
/// forced title still reports, Pitfall 6) and answers its markers, unless the user forced the bridge, which is
/// logged and honoured (`None`). The markers of an empty list are still a dead end, as the TypeScript's array
/// was truthy.
pub(crate) fn drm_signal(
    bridge: &BridgeCtx,
    ctx: &InstallCtx,
    app: &str,
    placed: &Value,
) -> Option<Vec<String>> {
    let drm = placed.get("drm")?;
    if drm.is_null() {
        log_unrecorded(app, write_drm_verdict(bridge.store.as_ref(), app, None));
        return None;
    }
    if drm.get("kind").and_then(Value::as_str) != Some("ceg") {
        return None;
    }
    let markers: Vec<String> = drm
        .get("markers")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    log_unrecorded(
        app,
        write_drm_verdict(bridge.store.as_ref(), app, Some(VerdictDrm::Ceg)),
    );
    ctx.fixes.report_ceg(app);
    let forced = read_bridge_verdict(bridge.store.as_ref(), app)
        .is_some_and(|v| v.user_route == Some(UserRoute::Bridge));
    if forced {
        log::warn!(
            "steambridge_install: found Steam CEG DRM for {app} ({} markers) but the user forced the bridge; continuing",
            markers.len()
        );
        return None;
    }
    Some(markers)
}

/// The CEG dead end: the downloaded bits are orphaned (the fallback re-downloads, nothing is moved), so the
/// install poll stops, the per-game bottle is removed with the facts the caller passed (a refusal is logged and
/// the dead end carries on), the app is marked bridge-failed and the bottled fallback is offered through the one
/// `drm-wrapped` frame. The error exit settles the tile with the one `done`; no toast, nothing owed.
fn ceg_dead_end(ctx: &InstallCtx, args: &InstallArgs, forced: bool, markers: &[String]) -> Value {
    let app = args.app_id.as_str();
    log::warn!(
        "steambridge_install: Steam CEG DRM found for {app} ({} markers); stopping the bridge install",
        markers.len()
    );
    if ctx.poll.op(POLL_STOP_OP, json!({ "appId": app })).is_err() {
        log::warn!("steambridge_install: the install poll was not stopped");
    }
    let mctx = crate::maintenance::current();
    remove_bridge_bottle(
        ctx,
        mctx.as_deref(),
        app,
        &args.removal,
        "detecting Steam CEG DRM",
    );
    let frame = setup_required(app, "drm-wrapped", None, forced);
    let text = format!(
        "Steam CEG DRM detected ({}): this game needs the Windows Steam client",
        markers.join(", ")
    );
    fail_exit_with(ctx, app, error_result(&text), Some(frame))
}

/// `reconcileBridgePrescreen` (CR-04): reconciles the persisted steam_api prescreen with a placement result.
/// `none` is only ever written over unset, `none` or `unknown` (never downgrading a real x86/x64/both), and a
/// stored `none` is upgraded to the scanned arch when the placement found a real import.
pub(crate) fn reconcile_prescreen(bridge: &BridgeCtx, app: &str, placed: &Value) {
    let current = read_bridge_verdict(bridge.store.as_ref(), app).and_then(|v| v.steam_api);
    let store = bridge.store.as_ref();
    match placed["status"].as_str() {
        Some("no-steam-api") => {
            if matches!(current, None | Some(SteamApi::None | SteamApi::Unknown)) {
                log_unrecorded(app, set_steam_api_prescreen(store, app, SteamApi::None));
            }
        }
        Some("placed" | "placed-miss" | "already-placed") if current == Some(SteamApi::None) => {
            let arch = match placed["verdict"]["arch"].as_str() {
                Some("x86") => SteamApi::X86,
                Some("x64") => SteamApi::X64,
                _ => return,
            };
            log_unrecorded(app, set_steam_api_prescreen(store, app, arch));
        }
        _ => {}
    }
}

/// The shared redists: the one call that may open a Steam logon (`allowLogon`, the Rust twin of the TypeScript
/// Rule I), shared by the install and the update and verify follow-ups so the grant exists once (95.3-06, Pattern
/// 4, T-95.2-30). A pass with `settings` runs it; a pass without them logs why it was skipped. Never fatal.
/// Answers whether the pass ran and was answered (`false` for a skip or a failed call).
pub(crate) fn redist_step(
    ctx: &InstallCtx,
    app: &str,
    settings: Option<&Value>,
    skipped: Option<&str>,
) -> bool {
    let Some(settings) = settings else {
        log::warn!(
            "steambridge_install: appId {app} install-time shared redists skipped: no usable engine ({})",
            skip_word(skipped)
        );
        return false;
    };
    let call = RedistInstallArgs {
        app_id: app.to_string(),
        bottle_settings: settings.clone(),
        allow_logon: Some(true),
        runner_bin_dir: None,
    };
    match ctx.steps.redist(&call) {
        Ok(reply) => {
            let status = log_word(&reply, "status");
            let count = |member: &str| reply[member].as_array().map_or(0, Vec::len);
            let line = format!(
                "Steam {app}: shared redist step {status} ({} installed, {} failed)",
                count("installed"),
                count("failed")
            );
            if matches!(status.as_str(), "settled" | "skipped") {
                log::info!("{line}");
            } else {
                log::warn!("{line}");
            }
            true
        }
        Err(error) => {
            log::warn!(
                "Steam {app}: shared redist step failed, launching anyway: {}",
                fixed_word(&error)
            );
            false
        }
    }
}

/// The caller's skip reason when it is a short word (`^[a-z0-9 :_-]{1,64}$`), else `unknown`: a reason can carry
/// anything the caller's error said, so nothing longer or stranger reaches a log (T-28-04).
fn skip_word(reason: Option<&str>) -> &str {
    reason
        .filter(|r| {
            (1..=64).contains(&r.len())
                && r.bytes().all(|b| {
                    b.is_ascii_lowercase()
                        || b.is_ascii_digit()
                        || matches!(b, b' ' | b':' | b'_' | b'-')
                })
        })
        .unwrap_or("unknown")
}

/// The whole of an error, when it is itself a fixed word (`^[a-z0-9:_-]{1,64}$`), else `failed`. Never a prefix of a
/// longer string: a message that named a path or an argument anywhere in it must not reach a log (T-28-04).
fn fixed_word(error: &str) -> &str {
    if (1..=64).contains(&error.len())
        && error.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b':' | b'_' | b'-')
        })
    {
        error
    } else {
        "failed"
    }
}

/// The launch DRM-wrapper scan and the `mode` verdict (`prefetchBridgeDrmDownloads`, up to the prefetch itself).
/// The exe is read-only scanned, never edited. CEG markers are read once, and only for a SteamStub exe. The mode
/// is persisted so a fresh DRM-mode title is excluded from the override before its first launch, and answers the
/// prefetch the TypeScript tail runs: only a `steamclient-layer` title prefetches (Pitfall 10, the TypeScript
/// also prefetched a SteamStub exe that carried CEG markers and then ran it in `tcp` mode).
pub(crate) fn resolve_mode(
    bridge: &BridgeCtx,
    ctx: &InstallCtx,
    app: &str,
    bottle: &str,
    exe: &str,
) -> Value {
    let wrapped =
        detect_launch_drm_wrapper(bridge, &bottle_dir(&ctx.user_home, bottle), Path::new(exe));
    let markers = match wrapped.drm_wrapper {
        Some(Wrapper::Steamstub) => match detect_exe_steam_drm(bridge, &wrapped.drm_exe) {
            DrmSignal::Ceg(markers) => markers,
            DrmSignal::Absent | DrmSignal::Clean => Vec::new(),
        },
        _ => Vec::new(),
    };
    let mode = resolve_bridge_mode(wrapped.drm_wrapper, &markers);
    log_unrecorded(app, write_mode_verdict(bridge.store.as_ref(), app, mode));
    if mode == BridgeMode::SteamclientLayer {
        json!({ "drmWrapper": Wrapper::Steamstub.as_str(), "cegMarkers": markers })
    } else {
        Value::Null
    }
}

/// The win64 dead end (D-51-05/D-51-11, 51-REVIEW WR-07): no 64-bit shim was ever built to try, so the bits
/// already downloaded into the per-game bottle are orphaned and the bottle is removed; the bottled fallback is
/// offered through the one `win64-no-shim` frame.
fn win64_no_shim(
    bridge: &BridgeCtx,
    ctx: &InstallCtx,
    args: &InstallArgs,
    forced: bool,
    text: &str,
) -> Value {
    let app = args.app_id.as_str();
    // The forced attempt is spent: clearing the route lets a later install fall through to its ordinary one.
    log_unrecorded(app, set_user_route(bridge.store.as_ref(), app, None));
    // Persisted so the resolver's win64-no-shim row short-circuits the next install.
    log_unrecorded(
        app,
        set_steam_api_prescreen(bridge.store.as_ref(), app, SteamApi::X64),
    );
    if ctx.poll.op(POLL_STOP_OP, json!({ "appId": app })).is_err() {
        log::warn!("steambridge_install: the install poll was not stopped");
    }
    let mctx = crate::maintenance::current();
    remove_bridge_bottle(ctx, mctx.as_deref(), app, &args.removal, "a win64-no-shim");
    let frame = setup_required(app, "win64-no-shim", Some(&["steam_api64.dll"]), forced);
    fail_exit_with(ctx, app, error_result(text), Some(frame))
}

/// The engine's `engine_bottle_remove_bridge` request: the app id and the caller's guard facts only, never a
/// bottle name or a path. The install's dead end and the uninstall op (95.3-07) both build it here, so there is
/// one shape.
pub(crate) fn removal_request(app_id: &str, removal: &RemovalFacts) -> Value {
    json!({
        "appId": app_id,
        "knownInstalls": removal.known_installs.clone().unwrap_or(Value::Null),
        "selfKey": removal.self_key,
        "protectedRoots": removal.protected_roots,
        "protectedNames": removal.protected_names,
    })
}

/// Removes the app's own per-game bridge bottle when it holds nothing but the game. A dead end asks no one, so a
/// bottle with anything else in it, or one that could not be checked, stays and only the game goes (quick
/// 261231-cdj): a bottle the user kept at an uninstall is not lost to the next install. The request carries the app id and the caller's guard facts
/// only, never a bottle name or a path: the engine derives the bottle and runs the guard (T-95.2-14). A refusal
/// or a failure is logged as a word and the dead end carries on.
fn remove_bridge_bottle(
    ctx: &InstallCtx,
    mctx: Option<&MaintenanceCtx>,
    app_id: &str,
    removal: &RemovalFacts,
    why: &str,
) {
    if !scan_bridge_bottle(&ctx.user_home, app_id).is_clean() {
        remove_the_game_from_the_bottle(ctx, mctx, app_id, removal, why);
        return;
    }
    match ctx
        .engine
        .op(REMOVE_BRIDGE_OP, removal_request(app_id, removal))
    {
        Ok(reply) => match reply.get("outcome").and_then(Value::as_str) {
            Some("removed") => {}
            Some(outcome @ ("refused" | "error")) => log::warn!(
                "steambridge_install: the per-game bottle was not removed for {app_id} after {why} ({outcome}, {})",
                log_word(&reply, "reason")
            ),
            _ => log::warn!(
                "steambridge_install: the bottle removal answered nothing readable for {app_id}"
            ),
        },
        Err(_) => log::warn!(
            "steambridge_install: the per-game bottle removal failed for {app_id} after {why}"
        ),
    }
}

/// The dead end over a bottle that stays: only the game goes, held to the same safety check as the sweep's. Without
/// that check the game stays too. Fixed words and the app id only.
fn remove_the_game_from_the_bottle(
    ctx: &InstallCtx,
    mctx: Option<&MaintenanceCtx>,
    app_id: &str,
    removal: &RemovalFacts,
    why: &str,
) {
    let gone: Result<GameGone, &'static str> = mctx.ok_or("no-safety-check").and_then(|mctx| {
        let bottle = bridge_bottle_name_for(app_id).ok_or("unverified")?;
        let root = bottle_steam_root(&ctx.user_home, &bottle);
        let steamapps = bottle_steamapps_dir(&ctx.user_home, &bottle);
        let roots = json!({
            "steamRoot": root.to_str().ok_or("unverified")?,
            "bridgeSteamappsRoot": steamapps.to_str().ok_or("unverified")?,
        });
        remove_only_the_game(ctx, mctx, app_id, removal, &roots, |_| Ok(())).map_err(|stays| {
            match stays {
                GameStays::Gate(word) => word,
                GameStays::Unverified => "unverified",
                GameStays::Unfinished => "unfinished",
                GameStays::PartlyRemoved => "part-way",
            }
        })
    });
    log::warn!(
        "steambridge_install: the bottle of {app_id} may hold more than the game after {why}: it stays, {}",
        what_became_of_the_game(&gone)
    );
}

/// How the log line of a kept bottle ends: what became of its game.
fn what_became_of_the_game(gone: &Result<GameGone, &'static str>) -> String {
    match gone {
        Ok(GameGone::Removed) => "the game is removed".to_string(),
        Ok(GameGone::Absent) => "there was no game to remove".to_string(),
        Err("part-way") => "and part of the game may be left".to_string(),
        Err(word) => format!("and so does the game ({word})"),
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_fakes::{
        bridge_ctx, bridge_ctx_over, bridge_steamapps, home_with_game, install_call,
        write_manifest, DiskPoll, Fake, MemStore,
    };
    use super::super::{install_op_with, InstallArgs};
    use super::*;
    use crate::maintenance::test_fakes::MFake;
    use std::sync::Arc;

    fn args(app: &str) -> InstallArgs {
        serde_json::from_value(install_call(app)).expect("a good payload decodes")
    }

    fn run_one(fake: &Arc<Fake>, app: &str) -> Value {
        install_op_with(&bridge_ctx(), &fake.ctx("darwin"), &args(app)).expect("answered")
    }

    #[test]
    fn the_depot_is_called_in_process_with_the_bottles_steamapps_and_the_install_args_unchanged() {
        let fake = Fake::new();
        let out = run_one(&fake, "700001");
        assert_eq!(
            out,
            json!({ "result": { "status": "done" }, "drmPrefetch": null })
        );
        let calls = fake.depot_calls.lock().unwrap().clone();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0]["appId"], "700001");
        assert_eq!(calls[0]["os"], "windows");
        assert_eq!(calls[0]["pollerSource"], "bridge");
        assert_eq!(
            calls[0]["installArgs"],
            json!({ "path": "/Games", "platformToInstall": "Windows" })
        );
        let target = calls[0]["targetSteamappsDirOverride"].as_str().unwrap();
        assert!(
            Path::new(target).ends_with(
                "CrossOver/Bottles/GameLibSteamBridge-700001/drive_c/Program Files (x86)/Steam/steamapps"
            ),
            "{target}"
        );
        assert_eq!(
            calls[0].as_object().unwrap().len(),
            5,
            "no other member rides along"
        );
    }

    #[test]
    fn the_finalized_marker_is_cleared_before_the_depot_runs() {
        let fake = Fake::new();
        run_one(&fake, "700002");
        assert_eq!(fake.finalized_marks(), vec![false]);
        let poll = fake.poll_calls.lock().unwrap().clone();
        assert_eq!(
            poll,
            vec![(
                "steampoll_bridge_finalized".to_string(),
                json!({ "appId": "700002", "finalized": false })
            )]
        );
    }

    #[test]
    fn a_finished_download_sends_the_finishing_frames_and_owes_the_finish_and_no_toast_yet() {
        let fake = Fake::new();
        let ctx = fake.ctx("darwin");
        let out = install_op_with(&bridge_ctx(), &ctx, &args("700003")).expect("answered");
        assert_eq!(out["result"]["status"], "done");
        assert_eq!(super::super::finish::owed_count_for("700003"), 1);
        assert_eq!(
            fake.statuses(),
            vec!["installing".to_string(), "installing".to_string()],
            "the finishing status is sent before and after the redists"
        );
        for (_, payload) in fake.emits.lock().unwrap().iter() {
            assert_eq!(payload[0]["context"], "steam-bridge-finishing");
        }
        assert_eq!(
            fake.failed.lock().unwrap().clone(),
            vec![("700003".to_string(), false)]
        );
        assert_eq!(
            fake.finalized_marks(),
            vec![false],
            "the marker is set by the finish"
        );
        assert!(fake.toasts.lock().unwrap().is_empty());
        assert!(super::super::finish::finish(&ctx, "700003"));
        assert_eq!(fake.finalized_marks(), vec![false, true]);
        assert_eq!(fake.statuses().last().map(String::as_str), Some("done"));
        assert_eq!(fake.toasts.lock().unwrap().len(), 1);
    }

    #[test]
    fn a_marker_failure_is_never_fatal() {
        let fake = Fake::new();
        fake.poll_fails
            .store(true, std::sync::atomic::Ordering::SeqCst);
        let out = run_one(&fake, "700004");
        assert_eq!(out["result"]["status"], "done");
        assert_eq!(fake.depot_count(), 1);
    }

    #[test]
    fn deferred_to_setup_answers_as_it_is_with_no_frame_and_no_failure_mark() {
        let fake = Fake::new();
        *fake.depot_answer.lock().unwrap() =
            Ok(json!({ "result": { "status": "done", "deferredToSetup": true } }));
        let out = run_one(&fake, "700005");
        assert_eq!(out["result"]["deferredToSetup"], true);
        assert!(fake.statuses().is_empty());
        assert!(fake.failed.lock().unwrap().is_empty());
        assert_eq!(fake.finalized_marks(), vec![false]);
    }

    #[test]
    fn an_abort_answers_as_it_is_with_no_frame_and_no_failure_mark() {
        let fake = Fake::new();
        *fake.depot_answer.lock().unwrap() = Ok(json!({ "result": { "status": "abort" } }));
        let out = run_one(&fake, "700006");
        assert_eq!(out["result"]["status"], "abort");
        assert_eq!(out["drmPrefetch"], Value::Null);
        assert!(fake.statuses().is_empty());
        assert!(fake.failed.lock().unwrap().is_empty());
        assert_eq!(fake.finalized_marks(), vec![false]);
    }

    #[test]
    fn an_error_result_marks_the_app_failed_sets_the_marker_and_sends_one_done() {
        let fake = Fake::new();
        *fake.depot_answer.lock().unwrap() = Ok(
            json!({ "result": { "status": "error", "error": "no space", "errorAction": "none" } }),
        );
        let out = run_one(&fake, "700007");
        assert_eq!(out["result"]["error"], "no space");
        assert_eq!(
            fake.failed.lock().unwrap().clone(),
            vec![("700007".to_string(), true)]
        );
        assert_eq!(fake.finalized_marks(), vec![false, true]);
        assert_eq!(fake.statuses(), vec!["done".to_string()]);
        let emits = fake.emits.lock().unwrap().clone();
        assert_eq!(
            emits,
            vec![(
                "gameStatusUpdate".to_string(),
                json!([{ "appName": "700007", "runner": "steam", "status": "done" }])
            )]
        );
        let bus = fake.bus.lock().unwrap().clone();
        assert_eq!(
            bus,
            vec![(
                "gameStatusUpdate".to_string(),
                json!({ "appName": "700007", "runner": "steam", "status": "done" })
            )]
        );
    }

    #[test]
    fn a_depot_port_failure_and_an_unreadable_reply_read_the_fail_closed_error() {
        for answer in [
            Err("steaminstall_install:not-ready".to_string()),
            Ok(json!({})),
            Ok(json!({ "result": { "status": "weird" } })),
            Ok(json!({ "result": "done" })),
        ] {
            let fake = Fake::new();
            *fake.depot_answer.lock().unwrap() = answer;
            let out = run_one(&fake, "700008");
            assert_eq!(
                out["result"],
                json!({
                    "status": "error",
                    "error": "The Steam download failed.",
                    "errorAction": "retry"
                })
            );
            assert_eq!(fake.statuses(), vec!["done".to_string()]);
            assert_eq!(
                fake.failed.lock().unwrap().clone(),
                vec![("700008".to_string(), true)]
            );
        }
    }

    #[test]
    fn a_cancel_before_the_depot_settles_the_tile_and_answers_abort_without_calling_it() {
        let fake = Fake::new();
        let token = CancelToken::new();
        token.cancel();
        let out = run(
            &bridge_ctx(),
            &fake.ctx("darwin"),
            &args("700009"),
            "GameLibSteamBridge-700009",
            &token,
        );
        assert_eq!(out["result"], json!({ "status": "abort" }));
        assert_eq!(fake.depot_count(), 0);
        assert_eq!(fake.statuses(), vec!["done".to_string()]);
        assert!(fake.failed.lock().unwrap().is_empty());
        assert!(
            fake.poll_calls.lock().unwrap().is_empty(),
            "the marker is untouched"
        );
    }

    #[test]
    fn a_status_with_a_context_carries_it_on_the_frame_and_the_bus() {
        let fake = Fake::new();
        send_status(&fake.ctx("darwin"), "70", "installing", Some("ctx-word"));
        assert_eq!(
            fake.emits.lock().unwrap()[0].1,
            json!([{ "appName": "70", "runner": "steam", "status": "installing", "context": "ctx-word" }])
        );
        assert_eq!(fake.bus.lock().unwrap()[0].1["context"], "ctx-word");
    }

    // ---- 95.2-07: launch exe, install root, placement, its dead ends and the scan verdict ----

    /// A fresh app id per test: one install is in flight per app id, so tests sharing one would join each other.
    fn next_app() -> String {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(700_200);
        NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
            .to_string()
    }

    fn run_over(fake: &Arc<Fake>, store: Arc<MemStore>, payload: Value) -> Value {
        let args: InstallArgs = serde_json::from_value(payload).expect("a good payload decodes");
        install_op_with(&bridge_ctx_over(store), &fake.ctx("darwin"), &args).expect("answered")
    }

    fn forced_call(app: &str) -> Value {
        let mut call = install_call(app);
        call["installArgs"]["steamForceWindowsViaBottle"] = json!(true);
        call
    }

    fn set_place(fake: &Arc<Fake>, answer: Value) {
        *fake.place_answer.lock().unwrap() = answer;
    }

    fn frames(fake: &Arc<Fake>, channel: &str) -> Vec<Value> {
        fake.emits
            .lock()
            .unwrap()
            .iter()
            .filter(|(c, _)| c == channel)
            .map(|(_, p)| p[0].clone())
            .collect()
    }

    fn clean_verdict() -> Value {
        json!({
            "status": "clean", "arch": "x64", "missingSymbols": [],
            "interfaceVersions": { "SteamUser": "SteamUser023" }, "stubbedInterfaces": [],
            "shimExportSetVersion": "3", "scannedAt": "2026-11-29T12:00:00.000Z"
        })
    }

    #[test]
    fn no_launch_exe_sends_the_setup_frame_marks_failed_and_sends_one_done() {
        let app = next_app();
        let app = app.as_str();
        let fake = Fake::new();
        fake.no_exe.store(true, std::sync::atomic::Ordering::SeqCst);
        let out = run_over(&fake, MemStore::with_entries(&[app]), install_call(app));
        assert_eq!(
            out["result"],
            json!({
                "status": "error",
                "error": format!("Could not resolve a Windows launch executable for appId {app}")
            })
        );
        assert_eq!(
            frames(&fake, "steamBridgeSetupRequired"),
            vec![json!({
                "appName": app, "reason": "launch-exe-not-resolved", "fallbackAvailable": true
            })]
        );
        assert_eq!(fake.statuses(), vec!["done".to_string()]);
        assert_eq!(fake.failed.lock().unwrap().len(), 1);
        assert!(
            fake.place_calls.lock().unwrap().is_empty(),
            "nothing was placed"
        );
        let bus = fake.bus.lock().unwrap().clone();
        assert_eq!(bus.len(), 1, "the setup frame has no bus event");
    }

    #[test]
    fn a_forced_install_carries_the_force_flag_on_the_setup_frame() {
        let app = next_app();
        let app = app.as_str();
        let fake = Fake::new();
        fake.no_exe.store(true, std::sync::atomic::Ordering::SeqCst);
        run_over(&fake, MemStore::with_entries(&[app]), forced_call(app));
        let frame = &frames(&fake, "steamBridgeSetupRequired")[0];
        assert_eq!(frame["forceWindowsViaBottle"], true);
        assert_eq!(frame["reason"], "launch-exe-not-resolved");
    }

    #[test]
    fn placement_gets_the_apps_bottle_and_the_install_root_derived_from_the_exe() {
        let app = next_app();
        let app = app.as_str();
        let fake = Fake::new();
        run_over(&fake, MemStore::with_entries(&[app]), install_call(app));
        let calls = fake.place_calls.lock().unwrap().clone();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].app_id, app);
        assert_eq!(
            calls[0].bottle_name.as_deref(),
            Some(format!("GameLibSteamBridge-{app}").as_str())
        );
        assert!(Path::new(&calls[0].game_exe_path).ends_with("steamapps/common/Game/Game.exe"));
        let root = calls[0].game_install_root.as_deref().expect("a root");
        assert!(Path::new(root).ends_with("steamapps/common/Game"), "{root}");
        assert!(calls[0].persisted_interface_versions.is_none());
    }

    #[test]
    fn an_exe_outside_the_bottles_common_folder_passes_no_install_root() {
        let app = next_app();
        let app = app.as_str();
        let fake = Fake::new();
        *fake.exe_override.lock().unwrap() = Some("/elsewhere/Game.exe".to_string());
        run_over(&fake, MemStore::with_entries(&[app]), install_call(app));
        let calls = fake.place_calls.lock().unwrap().clone();
        assert_eq!(calls[0].game_exe_path, "/elsewhere/Game.exe");
        assert!(calls[0].game_install_root.is_none());
    }

    #[test]
    fn a_placement_error_and_an_x86_shim_not_built_take_the_error_exit_with_no_removal() {
        let app = next_app();
        let app = app.as_str();
        for (answer, text) in [
            (
                json!({ "status": "error", "error": "The shim could not be written." }),
                "The shim could not be written.",
            ),
            (
                json!({ "status": "shim-not-built", "arch": "x86" }),
                "Bridge shim has not been built yet (packaging step pending)",
            ),
            (
                json!({ "status": "shim-not-built" }),
                "Bridge shim has not been built yet (packaging step pending)",
            ),
            (
                Value::Null,
                "steambridge_place_shim answered a malformed reply",
            ),
            (
                json!({ "status": "wat" }),
                "steambridge_place_shim answered a malformed reply",
            ),
        ] {
            let fake = Fake::new();
            set_place(&fake, answer);
            let out = run_over(&fake, MemStore::with_entries(&[app]), install_call(app));
            assert_eq!(out["result"], json!({ "status": "error", "error": text }));
            assert_eq!(fake.statuses(), vec!["done".to_string()]);
            assert_eq!(fake.failed.lock().unwrap().len(), 1);
            assert!(frames(&fake, "steamBridgeSetupRequired").is_empty());
            assert!(fake.engine_calls.lock().unwrap().is_empty());
            assert!(fake
                .poll_calls
                .lock()
                .unwrap()
                .iter()
                .all(|(op, _)| op != "steampoll_install_stop"));
        }
    }

    #[test]
    fn the_win64_dead_end_clears_the_route_writes_the_prescreen_removes_the_bottle_and_reports_once(
    ) {
        let app = next_app();
        let app = app.as_str();
        let fake = Fake::new();
        set_place(&fake, json!({ "status": "shim-not-built", "arch": "x64" }));
        let store = MemStore::with_entries(&[app]);
        store.replace_bridge_record_for_test(app, json!({ "userRoute": "bridge" }));
        let out = run_over(&fake, store.clone(), forced_call(app));
        assert_eq!(
            out["result"],
            json!({
                "status": "error",
                "error": "Bridge shim has not been built yet (packaging step pending)"
            })
        );
        assert_eq!(store.record(app), Some(json!({ "steamApi": "x64" })));
        let poll = fake.poll_calls.lock().unwrap().clone();
        assert!(poll.contains(&(
            "steampoll_install_stop".to_string(),
            json!({ "appId": app })
        )));
        assert_eq!(
            fake.engine_calls.lock().unwrap().clone(),
            vec![(
                "engine_bottle_remove_bridge".to_string(),
                json!({
                    "appId": app, "knownInstalls": null, "selfKey": "k",
                    "protectedRoots": ["/Games"], "protectedNames": ["Steam"]
                })
            )],
            "the request names the app and the facts, never a bottle or a path of its own"
        );
        assert_eq!(
            frames(&fake, "steamBridgeSetupRequired"),
            vec![json!({
                "appName": app, "reason": "win64-no-shim", "missingSymbols": ["steam_api64.dll"],
                "fallbackAvailable": true, "forceWindowsViaBottle": true
            })]
        );
        assert_eq!(fake.statuses(), vec!["done".to_string()]);
        assert_eq!(
            fake.failed.lock().unwrap().clone(),
            vec![(app.to_string(), true)]
        );
    }

    #[test]
    fn a_refused_or_failed_removal_is_logged_and_the_dead_end_carries_on() {
        let app = next_app();
        let app = app.as_str();
        for answer in [
            Ok(json!({ "outcome": "refused", "reason": "in-use" })),
            Ok(json!({ "outcome": "error" })),
            Ok(json!({})),
            Err("engine:down".to_string()),
        ] {
            let fake = Fake::new();
            set_place(&fake, json!({ "status": "shim-not-built", "arch": "x64" }));
            *fake.engine_answer.lock().unwrap() = answer;
            let out = run_over(&fake, MemStore::with_entries(&[app]), install_call(app));
            assert_eq!(out["result"]["status"], "error");
            assert_eq!(frames(&fake, "steamBridgeSetupRequired").len(), 1);
            assert_eq!(fake.statuses(), vec!["done".to_string()]);
            assert_eq!(fake.engine_calls.lock().unwrap().len(), 1);
        }
    }

    #[test]
    fn a_failed_poll_stop_never_stops_the_dead_end() {
        let app = next_app();
        let app = app.as_str();
        let fake = Fake::new();
        set_place(&fake, json!({ "status": "shim-not-built", "arch": "x64" }));
        fake.poll_fails
            .store(true, std::sync::atomic::Ordering::SeqCst);
        let out = run_over(&fake, MemStore::with_entries(&[app]), install_call(app));
        assert_eq!(out["result"]["status"], "error");
        assert_eq!(fake.engine_calls.lock().unwrap().len(), 1);
        assert_eq!(frames(&fake, "steamBridgeSetupRequired").len(), 1);
    }

    #[test]
    fn a_placement_with_a_verdict_persists_it_and_one_without_leaves_the_record_alone() {
        let app = next_app();
        let app = app.as_str();
        let fake = Fake::new();
        set_place(
            &fake,
            json!({ "status": "placed", "verdict": clean_verdict() }),
        );
        let store = MemStore::with_entries(&[app]);
        let out = run_over(&fake, store.clone(), install_call(app));
        assert_eq!(out["result"]["status"], "done");
        assert_eq!(
            store.record(app),
            Some(json!({ "scan": clean_verdict(), "mode": "tcp" })),
            "the verdict, then the resolved mode"
        );
        assert!(fake.failed.lock().unwrap().iter().all(|(_, mark)| !mark));

        let fake = Fake::new();
        let store = MemStore::with_entries(&[app]);
        run_over(&fake, store.clone(), install_call(app));
        assert_eq!(
            store.record(app),
            Some(json!({ "mode": "tcp" })),
            "already-placed carries no verdict; only the mode is written"
        );
    }

    #[test]
    fn a_verdict_for_an_app_with_no_entry_is_not_recorded_and_never_a_failure() {
        let app = next_app();
        let app = app.as_str();
        let fake = Fake::new();
        set_place(
            &fake,
            json!({ "status": "placed-miss", "verdict": clean_verdict() }),
        );
        let store = MemStore::with_entries(&[]);
        let out = run_over(&fake, store.clone(), install_call(app));
        assert_eq!(out["result"]["status"], "done");
        assert_eq!(store.record(app), None, "no entry is ever fabricated");
        assert!(fake.failed.lock().unwrap().iter().all(|(_, mark)| !mark));
        assert_eq!(
            fake.statuses().len(),
            2,
            "only the finishing frames, no terminal frame"
        );
    }

    #[test]
    fn the_log_word_passes_a_plain_word_and_nothing_else() {
        assert_eq!(log_word(&json!({ "reason": "in-use" }), "reason"), "in-use");
        for bad in [
            json!({ "reason": "/Users/someone/Library" }),
            json!({ "reason": "Has Spaces" }),
            json!({ "reason": "" }),
            json!({ "reason": 7 }),
            json!({}),
        ] {
            assert_eq!(log_word(&bad, "reason"), "unspecified");
        }
    }

    // ---- quick 261231-cdj: a dead end keeps a bottle that holds anything else ----

    /// The dead end's removal over a real temp home, with or without the safety port.
    fn dead_end_over(
        app: &str,
        home: &std::path::Path,
        with_safety: bool,
    ) -> (Arc<Fake>, Arc<DiskPoll>) {
        let fake = Fake::new();
        let poll = Arc::new(DiskPoll::default());
        let mut ctx = fake.ctx("darwin");
        ctx.user_home = home.to_path_buf();
        ctx.poll = poll.clone();
        let mctx = MFake::new().ctx();
        remove_bridge_bottle(
            &ctx,
            with_safety.then_some(&mctx),
            app,
            &args(app).removal,
            "a test",
        );
        (fake, poll)
    }

    fn game_and_folder(home: &std::path::Path, app: &str) -> (bool, bool, bool) {
        let steamapps = bridge_steamapps(home, app);
        let drive_c = bottle_dir(home, &format!("GameLibSteamBridge-{app}")).join("drive_c");
        (
            steamapps.join("common/Hoard").exists(),
            steamapps.join(format!("appmanifest_{app}.acf")).exists(),
            drive_c.join("Games/a").exists(),
        )
    }

    #[test]
    fn a_dead_end_removes_a_clean_bottle_as_before() {
        let home = home_with_game("810000", &[]);
        let (fake, poll) = dead_end_over("810000", home.path(), true);
        assert_eq!(fake.engine_calls.lock().unwrap().len(), 1);
        assert!(poll.sources("steampoll_acf_remove_copy").is_empty());
    }

    #[test]
    fn a_dead_end_keeps_a_bottle_with_another_folder_and_removes_only_the_game() {
        let home = home_with_game("810001", &["Games"]);
        let (fake, poll) = dead_end_over("810001", home.path(), true);
        assert!(fake.engine_calls.lock().unwrap().is_empty());
        assert_eq!(poll.sources("steampoll_acf_remove_copy"), ["bridge"]);
        assert_eq!(game_and_folder(home.path(), "810001"), (false, false, true));
    }

    #[cfg(unix)]
    #[test]
    fn a_dead_end_keeps_a_bottle_that_could_not_be_checked() {
        use std::os::unix::fs::PermissionsExt;
        let home = home_with_game("810002", &["Locked"]);
        let locked = bottle_dir(home.path(), "GameLibSteamBridge-810002").join("drive_c/Locked");
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
        // Root reads any folder, so there is nothing to test as root.
        if std::fs::read_dir(&locked).is_err() {
            let (fake, _) = dead_end_over("810002", home.path(), true);
            assert!(fake.engine_calls.lock().unwrap().is_empty());
            assert!(!bridge_steamapps(home.path(), "810002")
                .join("common/Hoard")
                .exists());
        }
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o700)).unwrap();
    }

    #[test]
    fn a_dead_end_without_the_safety_check_or_with_a_game_it_cannot_remove_deletes_nothing() {
        let home = home_with_game("810003", &["Games"]);
        let (fake, poll) = dead_end_over("810003", home.path(), false);
        assert!(fake.engine_calls.lock().unwrap().is_empty());
        assert!(poll.sources("steampoll_acf_remove_copy").is_empty());
        assert_eq!(game_and_folder(home.path(), "810003"), (true, true, true));

        let home = home_with_game("810004", &["Games"]);
        write_manifest(
            &bridge_steamapps(home.path(), "810004"),
            "810004",
            "Hoard",
            "1026",
        );
        let (fake, poll) = dead_end_over("810004", home.path(), true);
        assert!(fake.engine_calls.lock().unwrap().is_empty());
        assert!(poll.sources("steampoll_acf_remove_copy").is_empty());
        assert_eq!(game_and_folder(home.path(), "810004"), (true, true, true));
    }

    #[test]
    fn both_dead_ends_never_ask_the_engine_to_remove_a_bottle_with_another_folder() {
        for placement in [
            json!({ "status": "shim-not-built", "arch": "x64" }),
            ceg_placement(json!([".bind"])),
        ] {
            let app = next_app();
            let app = app.as_str();
            let home = home_with_game(app, &["Games"]);
            let fake = Fake::new();
            set_place(&fake, placement);
            let mut ctx = fake.ctx("darwin");
            ctx.user_home = home.path().to_path_buf();
            let out = install_op_with(&bridge_ctx(), &ctx, &args(app)).expect("answered");
            assert_eq!(out["result"]["status"], "error");
            assert!(fake.engine_calls.lock().unwrap().is_empty());
            assert_eq!(frames(&fake, "steamBridgeSetupRequired").len(), 1);
            let (_, _, other) = game_and_folder(home.path(), app);
            assert!(other);
        }
    }

    /// The dead end's log line says what really happened to the game.
    #[test]
    fn the_line_over_a_kept_bottle_is_true_for_each_end() {
        assert_eq!(
            what_became_of_the_game(&Ok(GameGone::Removed)),
            "the game is removed"
        );
        assert_eq!(
            what_became_of_the_game(&Ok(GameGone::Absent)),
            "there was no game to remove"
        );
        assert_eq!(
            what_became_of_the_game(&Err("unverified")),
            "and so does the game (unverified)"
        );
        assert_eq!(
            what_became_of_the_game(&Err("part-way")),
            "and part of the game may be left"
        );
    }

    // ---- 95.2-08: the DRM signal, the CEG dead end, the redists, the mode and the terminal guard ----

    use crate::ports::PeScans;
    use std::sync::atomic::Ordering::SeqCst;

    fn ceg_placement(markers: Value) -> Value {
        json!({
            "status": "placed", "verdict": clean_verdict(),
            "drm": { "kind": "ceg", "markers": markers }
        })
    }

    #[test]
    fn a_ceg_signal_stops_the_install_with_the_recorded_frames_and_no_toast_and_owes_nothing() {
        let app = next_app();
        let app = app.as_str();
        let fake = Fake::new();
        set_place(&fake, ceg_placement(json!([".bind", "x"])));
        let store = MemStore::with_entries(&[app]);
        let out = run_over(&fake, store.clone(), install_call(app));
        assert_eq!(
            out["result"],
            json!({
                "status": "error",
                "error": "Steam CEG DRM detected (.bind, x): this game needs the Windows Steam client"
            })
        );
        assert_eq!(out["drmPrefetch"], Value::Null);
        assert_eq!(
            store.record(app),
            Some(json!({ "scan": clean_verdict(), "drm": "ceg" })),
            "the ceg verdict is stored; no mode is written on a dead end"
        );
        assert_eq!(
            fake.ceg_reports.lock().unwrap().clone(),
            vec![app.to_string()]
        );
        let poll = fake.poll_calls.lock().unwrap().clone();
        assert!(poll.contains(&(
            "steampoll_install_stop".to_string(),
            json!({ "appId": app })
        )));
        assert_eq!(fake.engine_calls.lock().unwrap().len(), 1);
        assert_eq!(
            frames(&fake, "steamBridgeSetupRequired"),
            vec![json!({ "appName": app, "reason": "drm-wrapped", "fallbackAvailable": true })]
        );
        assert_eq!(
            fake.statuses(),
            vec!["done".to_string()],
            "one terminal done"
        );
        assert_eq!(
            fake.failed.lock().unwrap().clone(),
            vec![(app.to_string(), true)]
        );
        assert!(fake.toasts.lock().unwrap().is_empty());
        assert_eq!(super::super::finish::owed_count_for(app), 0);
        assert!(fake.installed.lock().unwrap().is_empty());
        assert!(fake.redist_calls.lock().unwrap().is_empty());
    }

    #[test]
    fn a_forced_install_carries_the_force_flag_on_the_drm_wrapped_frame() {
        let app = next_app();
        let app = app.as_str();
        let fake = Fake::new();
        set_place(&fake, ceg_placement(json!([".bind"])));
        run_over(&fake, MemStore::with_entries(&[app]), forced_call(app));
        assert_eq!(
            frames(&fake, "steamBridgeSetupRequired"),
            vec![json!({
                "appName": app, "reason": "drm-wrapped", "fallbackAvailable": true,
                "forceWindowsViaBottle": true
            })]
        );
    }

    #[test]
    fn a_ceg_removal_that_is_refused_is_logged_and_the_dead_end_carries_on() {
        let app = next_app();
        let app = app.as_str();
        let fake = Fake::new();
        set_place(&fake, ceg_placement(json!([".bind"])));
        *fake.engine_answer.lock().unwrap() =
            Ok(json!({ "outcome": "refused", "reason": "in-use" }));
        let out = run_over(&fake, MemStore::with_entries(&[app]), install_call(app));
        assert_eq!(out["result"]["status"], "error");
        assert_eq!(frames(&fake, "steamBridgeSetupRequired").len(), 1);
        assert_eq!(fake.statuses(), vec!["done".to_string()]);
    }

    #[test]
    fn a_seeded_bridge_route_is_honoured_reported_and_the_install_continues() {
        let app = next_app();
        let app = app.as_str();
        let fake = Fake::new();
        set_place(&fake, ceg_placement(json!([".bind"])));
        let store = MemStore::with_entries(&[app]);
        store.replace_bridge_record_for_test(app, json!({ "userRoute": "bridge" }));
        let out = run_over(&fake, store.clone(), forced_call(app));
        assert_eq!(out["result"]["status"], "done");
        assert_eq!(
            fake.ceg_reports.lock().unwrap().clone(),
            vec![app.to_string()],
            "a forced title still reports"
        );
        assert_eq!(
            store.record(app),
            Some(json!({
                "userRoute": "bridge", "scan": clean_verdict(), "drm": "ceg", "mode": "tcp"
            }))
        );
        assert!(
            fake.engine_calls.lock().unwrap().is_empty(),
            "no bottle is removed"
        );
        assert!(frames(&fake, "steamBridgeSetupRequired").is_empty());
        assert_eq!(super::super::finish::owed_count_for(app), 1);
    }

    #[test]
    fn an_absent_drm_member_changes_nothing_and_a_null_clears_a_stale_ceg() {
        let app = next_app();
        let app = app.as_str();
        let seed = json!({ "drm": "ceg" });
        let fake = Fake::new();
        let store = MemStore::with_entries(&[app]);
        store.replace_bridge_record_for_test(app, seed.clone());
        set_place(
            &fake,
            json!({ "status": "placed", "verdict": clean_verdict() }),
        );
        run_over(&fake, store.clone(), install_call(app));
        assert_eq!(store.record(app).unwrap()["drm"], "ceg", "absent leaves it");
        assert!(fake.ceg_reports.lock().unwrap().is_empty());

        let fake = Fake::new();
        let store = MemStore::with_entries(&[app]);
        store.replace_bridge_record_for_test(app, seed);
        set_place(
            &fake,
            json!({ "status": "placed", "verdict": clean_verdict(), "drm": null }),
        );
        run_over(&fake, store.clone(), install_call(app));
        assert!(
            store.record(app).unwrap().get("drm").is_none(),
            "null clears it"
        );
        assert!(fake.ceg_reports.lock().unwrap().is_empty());
    }

    #[test]
    fn the_prescreen_is_reconciled_with_the_placement_as_the_typescript_did() {
        let app = next_app();
        let app = app.as_str();
        let steam_api = |seed: Option<&str>, place: Value| {
            let fake = Fake::new();
            set_place(&fake, place);
            let store = MemStore::with_entries(&[app]);
            if let Some(seed) = seed {
                store.replace_bridge_record_for_test(app, json!({ "steamApi": seed }));
            }
            run_over(&fake, store.clone(), install_call(app));
            store.record(app).and_then(|r| r.get("steamApi").cloned())
        };
        let no_api = json!({ "status": "no-steam-api", "verdict": clean_verdict() });
        assert_eq!(steam_api(None, no_api.clone()), Some(json!("none")));
        assert_eq!(
            steam_api(Some("unknown"), no_api.clone()),
            Some(json!("none"))
        );
        assert_eq!(
            steam_api(Some("x64"), no_api),
            Some(json!("x64")),
            "a real bitness is never downgraded"
        );
        let placed = json!({ "status": "placed", "verdict": clean_verdict() });
        assert_eq!(
            steam_api(Some("none"), placed.clone()),
            Some(json!("x64")),
            "a stored none is upgraded to the scanned arch"
        );
        assert_eq!(steam_api(Some("x86"), placed.clone()), Some(json!("x86")));
        assert_eq!(steam_api(None, placed), None);
    }

    #[test]
    fn the_game_is_flipped_installed_only_when_its_root_is_known_and_the_failed_flag_is_cleared() {
        let app = next_app();
        let app = app.as_str();
        let fake = Fake::new();
        run_over(&fake, MemStore::with_entries(&[app]), install_call(app));
        let installed = fake.installed.lock().unwrap().clone();
        assert_eq!(installed.len(), 1);
        assert_eq!(installed[0].0, app);
        assert!(
            Path::new(&installed[0].1).ends_with("steamapps/common/Game"),
            "{}",
            installed[0].1
        );
        assert_eq!(
            fake.failed.lock().unwrap().clone(),
            vec![(app.to_string(), false)]
        );

        let fake = Fake::new();
        *fake.exe_override.lock().unwrap() = Some("/elsewhere/Game.exe".to_string());
        run_over(&fake, MemStore::with_entries(&[app]), install_call(app));
        assert!(fake.installed.lock().unwrap().is_empty());
        assert_eq!(
            fake.failed.lock().unwrap().clone(),
            vec![(app.to_string(), false)]
        );
    }

    #[test]
    fn the_redist_call_carries_the_settings_and_the_one_logon_permission() {
        let app = next_app();
        let app = app.as_str();
        let fake = Fake::new();
        let call = install_call(app);
        let out = run_over(&fake, MemStore::with_entries(&[app]), call);
        assert_eq!(out["result"]["status"], "done");
        let calls = fake.redist_calls.lock().unwrap().clone();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].app_id, app);
        assert_eq!(calls[0].allow_logon, Some(true));
        assert_eq!(
            calls[0].runner_bin_dir, None,
            "the registry fills it in the op"
        );
        assert_eq!(
            calls[0].bottle_settings,
            json!({ "wineCrossoverBottle": format!("GameLibSteamBridge-{app}") })
        );
    }

    #[test]
    fn a_redist_that_errs_or_answers_badly_never_fails_the_install() {
        for answer in [
            Err("the redist run failed".to_string()),
            Ok(json!({ "status": "failed", "installed": [], "failed": ["x"] })),
            Ok(json!({})),
        ] {
            let app = next_app();
            let app = app.as_str();
            let fake = Fake::new();
            *fake.redist_answer.lock().unwrap() = answer;
            let out = run_over(&fake, MemStore::with_entries(&[app]), install_call(app));
            assert_eq!(out["result"], json!({ "status": "done" }));
            assert_eq!(super::super::finish::owed_count_for(app), 1);
            assert_eq!(fake.statuses().len(), 2);
        }
    }

    #[test]
    fn a_skipped_redist_pass_makes_no_redist_call_and_still_finishes() {
        let app = next_app();
        let app = app.as_str();
        let fake = Fake::new();
        let mut call = install_call(app);
        call.as_object_mut().unwrap().remove("bottleSettings");
        call["redistSkipped"] = json!("no usable engine");
        let out = run_over(&fake, MemStore::with_entries(&[app]), call);
        assert_eq!(out["result"]["status"], "done");
        assert!(fake.redist_calls.lock().unwrap().is_empty());
        assert_eq!(
            fake.statuses().len(),
            2,
            "the finishing status is sent either way"
        );
        assert_eq!(super::super::finish::owed_count_for(app), 1);
    }

    #[test]
    fn a_skip_reason_and_a_redist_error_reach_a_log_only_as_a_short_word() {
        assert_eq!(skip_word(Some("no usable engine")), "no usable engine");
        assert_eq!(
            skip_word(Some("engine:unavailable_x-1")),
            "engine:unavailable_x-1"
        );
        for bad in [
            Some("/Users/someone/engine"),
            Some("Has Capitals"),
            Some(""),
            Some(&"a".repeat(65)[..]),
            None,
        ] {
            assert_eq!(skip_word(bad), "unknown");
        }
        assert_eq!(
            fixed_word("steambridge_redist_install:bad-args"),
            "steambridge_redist_install:bad-args"
        );
        assert_eq!(fixed_word("the redist run failed"), "failed");
        assert_eq!(fixed_word("secretword failed"), "failed");
        assert_eq!(fixed_word("/Users/someone/x failed"), "failed");
        assert_eq!(fixed_word("Capitals"), "failed");
        assert_eq!(fixed_word(&"a".repeat(65)), "failed");
        assert_eq!(fixed_word(""), "failed");
    }

    /// A PE scanner that answers one wrapper and one set of CEG markers for every exe.
    struct FakeScans {
        wrapper: &'static str,
        markers: Vec<&'static str>,
    }

    impl PeScans for FakeScans {
        fn steam_api_imports(&self, _: &Path, _: &str) -> Result<Value, String> {
            Err("unused".to_string())
        }
        fn pe_imported_dlls(&self, _: &Path) -> Result<Value, String> {
            Err("unused".to_string())
        }
        fn contained_real(&self, path: &Path, _: &Path) -> Result<Value, String> {
            Ok(json!({ "real": path.to_string_lossy(), "reason": null }))
        }
        fn steam_drm(&self, _: &Path) -> Result<Value, String> {
            Ok(json!({
                "parsed": true, "cegMarkers": self.markers, "hasBindSection": false, "readError": null
            }))
        }
        fn steamstub_section(&self, _: &Path) -> Result<Value, String> {
            Ok(json!({ "drmWrapper": self.wrapper, "readError": null }))
        }
    }

    fn run_scanned(wrapper: &'static str, markers: Vec<&'static str>) -> (Value, Option<Value>) {
        let app = next_app();
        let fake = Fake::new();
        let store = MemStore::with_entries(&[app.as_str()]);
        let bridge = BridgeCtx {
            scans: Arc::new(FakeScans { wrapper, markers }),
            ..bridge_ctx_over(store.clone())
        };
        let out = install_op_with(&bridge, &fake.ctx("darwin"), &args(&app)).expect("answered");
        (out, store.record(&app))
    }

    #[test]
    fn only_a_steamstub_exe_with_no_ceg_markers_writes_the_layer_mode_and_answers_a_prefetch() {
        let (out, record) = run_scanned("steamstub", vec![]);
        assert_eq!(
            out["drmPrefetch"],
            json!({ "drmWrapper": "steamstub", "cegMarkers": [] })
        );
        assert_eq!(record, Some(json!({ "mode": "steamclient-layer" })));

        let (out, record) = run_scanned("steamstub", vec![".bind"]);
        assert_eq!(
            out["drmPrefetch"],
            Value::Null,
            "Pitfall 10: CEG stays on tcp, nothing to fetch"
        );
        assert_eq!(record, Some(json!({ "mode": "tcp" })));

        let (out, record) = run_scanned("none", vec![".bind"]);
        assert_eq!(out["drmPrefetch"], Value::Null);
        assert_eq!(record, Some(json!({ "mode": "tcp" })));
    }

    #[test]
    fn a_panic_in_the_flow_still_ends_the_install_with_one_done_no_toast_and_nothing_owed() {
        let app = next_app();
        let app = app.as_str();
        let fake = Fake::new();
        fake.place_panics.store(true, SeqCst);
        let ctx = fake.ctx("darwin");
        let bridge = bridge_ctx_over(MemStore::with_entries(&[app]));
        let out = install_op_with(&bridge, &ctx, &args(app));
        assert_eq!(out, Err("steambridge_install:panic".to_string()));
        assert_eq!(
            fake.statuses(),
            vec!["done".to_string()],
            "exactly one done"
        );
        assert_eq!(fake.finalized_marks(), vec![false, true]);
        assert!(fake.toasts.lock().unwrap().is_empty(), "no toast");
        assert_eq!(super::super::finish::owed_count_for(app), 0, "owes nothing");
        assert!(fake.failed.lock().unwrap().is_empty());
        assert_eq!(
            crate::flight::flight_joiners(app),
            None,
            "the flight is released"
        );

        // The single flight is free: a following call runs the flow again.
        fake.place_panics.store(false, SeqCst);
        let out = install_op_with(&bridge, &ctx, &args(app)).expect("a following call runs");
        assert_eq!(out["result"]["status"], "done");
        assert_eq!(super::super::finish::owed_count_for(app), 1);
    }

    #[test]
    fn every_non_panicking_path_settles_the_guard_and_sends_no_extra_done() {
        let app = next_app();
        let app = app.as_str();
        let fake = Fake::new();
        *fake.depot_answer.lock().unwrap() = Ok(json!({ "result": { "status": "abort" } }));
        run_over(&fake, MemStore::with_entries(&[app]), install_call(app));
        assert!(
            fake.statuses().is_empty(),
            "an abort sends no frame by design"
        );

        let fake = Fake::new();
        set_place(&fake, json!({ "status": "error", "error": "no" }));
        run_over(&fake, MemStore::with_entries(&[app]), install_call(app));
        assert_eq!(fake.statuses(), vec!["done".to_string()]);
    }
}
