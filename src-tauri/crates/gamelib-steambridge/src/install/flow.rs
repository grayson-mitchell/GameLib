//! The install flow's depot leg and its error exit (95.2-06): the Rust twin of the head of
//! `installBridgeGameLeased` (`gameInstallBridge.ts`).
//!
//! The flow clears the finalized marker, runs the depot download in process into the bottle's own `steamapps`
//! (`os: "windows"`, `pollerSource: "bridge"`, the install args unchanged) and reads its result. A
//! `deferredToSetup` result (a dialog owns the next step, nothing was downloaded) and an `abort` (a user cancel,
//! never a bridge failure) answer as they are with no frame. Any other non-`done` result is the error exit
//! ([`fail_exit`]): the app is marked bridge-failed, the finalized marker is set and exactly one
//! `gameStatusUpdate` `done` is sent, as the TypeScript `clearFinishing` did. A `done` answers its result with
//! nothing owed; 95.2-07 continues the flow from there.
//!
//! The wire answer is `{ result, drmPrefetch }`; `drmPrefetch` is `null` until 95.2-09 fills it.
//!
//! Secret hygiene (T-28-04): the log lines name the op and a word, never an argument, a path or a record.

use gamelib_steaminstall::bridge_facts::bottle_steamapps_dir;
use gamelib_steaminstall::plan::CancelToken;
use serde_json::{json, Value};

use super::{InstallArgs, InstallCtx};
use crate::ports::BridgeCtx;

/// The renderer channel a status change goes out on (and the bus event of the same name).
const STATUS_CHANNEL: &str = "gameStatusUpdate";

/// The finalized-marker op on the steampoll host.
const FINALIZED_OP: &str = "steampoll_bridge_finalized";

/// The fail-closed install failure `parseInstallReply` (`installReplies.ts`) gives a depot reply it cannot read:
/// the generic install copy, English, with a retry. What a depot port `Err`, a malformed reply and a bottle path
/// that is not UTF-8 all read.
fn generic_install_error() -> Value {
    json!({
        "status": "error",
        "error": "The Steam download failed.",
        "errorAction": "retry"
    })
}

/// The wire answer of the op.
fn answer(result: Value) -> Value {
    json!({ "result": result, "drmPrefetch": Value::Null })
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
    if ctx.library.bridge_failed(app_id, true).is_err() {
        log::warn!("steambridge_install: the bridge-failed mark was not written");
    }
    set_finalized(ctx, app_id, true);
    send_status(ctx, app_id, "done", None);
    answer(result)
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

/// The depot leg. `_bridge` is the bridge context the later steps read (95.2-07 onward); `cancel` is the op's own
/// token (cancelled by `steaminstall_cancel` by app id and by a quit).
pub(crate) fn run(
    _bridge: &BridgeCtx,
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
    // 95.2-07 continues here: resolve, place, redists and the finish. Nothing is owed yet.
    answer(result)
}

#[cfg(test)]
mod tests {
    use super::super::test_fakes::{bridge_ctx, install_call, Fake};
    use super::super::{install_op_with, InstallArgs};
    use super::*;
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
            target.ends_with(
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
    fn a_finished_download_answers_its_result_with_nothing_owed() {
        let fake = Fake::new();
        let out = run_one(&fake, "700003");
        assert_eq!(out["result"]["status"], "done");
        assert_eq!(super::super::finish::owed_count_for("700003"), 0);
        assert!(
            fake.statuses().is_empty(),
            "no frame on a finished download"
        );
        assert!(fake.failed.lock().unwrap().is_empty());
        assert!(fake.toasts.lock().unwrap().is_empty());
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
}
