//! Verify for a Steam-registered game (90.1-13), ported from `validateNative.ts`
//! `validateRegisteredSteamGame` and replayed from golden/validate.
//!
//! The running Mac Steam is asked to StartValidatingApp through the bridge helper (silent, spike 069),
//! and the op holds until Steam's own app state says the validation finished: a validate never moves
//! the ACF, so the helper's wait is the only completion signal. When the helper cannot reach Steam
//! (closed, Intel Mac, not macOS, helper missing or crashed) the game's `steam://validate/<appId>` link
//! is opened instead and the reply says `handedOffToSteam`, so no "Finished Repairing" toast claims a
//! repair. A stop during the wait answers `abort`.
//!
//! The abort registry is the shell's (the TS `deps.aborts` until the download manager moves): the
//! caller hands in the game's [`CancelToken`], reusing a live one as the TS reused a live controller.

use serde_json::{json, Map, Value};

use crate::delete::{exec_ok, title_of};
use crate::helper::{request_validate_app, ValidateAppOutcome};
use crate::plan::CancelToken;
use crate::ports::InstallCtx;

/// EAppState bits that mean Steam still reports a problem with the files.
const STATE_FILES_MISSING: i64 = 0x20;
const STATE_FILES_CORRUPT: i64 = 0x80;

/// `steaminstall_validate`'s argument.
#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ValidateArgs {
    pub app_id: String,
}

fn reply(stdout: String, handed_off: bool) -> Value {
    let mut out: Map<String, Value> = exec_ok();
    out.insert("stdout".into(), json!(stdout));
    if handed_off {
        out.insert("handedOffToSteam".into(), json!(true));
    }
    Value::Object(out)
}

/// `validateRegisteredSteamGame`. `Ok` is the `ExecResult`; `Err` is the message the TS threw (a
/// running game, files Steam still reports bad, a refusal, an invalid appId, a failed URL open), which
/// the shell surfaces as the rejected op.
pub fn validate(
    ctx: &InstallCtx,
    args: &ValidateArgs,
    cancel: &CancelToken,
) -> Result<Value, String> {
    let app_id = args.app_id.as_str();
    // The id is checked first, before any op, as every other op does (90.5-01). The recorded
    // TypeScript read the running game first and refused a bad id only when it built the URL.
    if !crate::delete::is_numeric_app_id(app_id) {
        return Err(format!("Invalid Steam appId {app_id}"));
    }
    let title = title_of(ctx, app_id);

    // `readRunningAppId` (not strict): an unreadable registry reads as nothing running. It asks about this game, since
    // macOS otherwise answers the lowest of the games running.
    let running = ctx
        .poll
        .op(
            "steampoll_read_running_app_id",
            json!({ "strict": false, "appId": app_id }),
        )
        .ok()
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    if running != 0.0 && format_running(running) == app_id {
        return Err(format!("Quit {title} before verifying it."));
    }

    match request_validate_app(ctx, app_id, true, Some(cancel)) {
        ValidateAppOutcome::Ok {
            tracked: true,
            finished: true,
            install_state,
            ..
        } => {
            if install_state.is_some_and(|s| s & (STATE_FILES_MISSING | STATE_FILES_CORRUPT) != 0) {
                return Err(format!(
                    "Steam reports files still missing or corrupt for {title}"
                ));
            }
            let state = install_state.map_or_else(|| "null".to_string(), |s| s.to_string());
            log::info!(
                "SteamGame: Steam finished validating appId {app_id} (installState {state})"
            );
            Ok(reply(
                format!("Steam finished verifying {title} (installState {state})"),
                false,
            ))
        }
        ValidateAppOutcome::Ok { reason, .. } => {
            log::info!(
                "SteamGame: validate of appId {app_id} handed to Steam ({})",
                reason.as_deref().unwrap_or("untracked")
            );
            Ok(reply(format!("Steam is verifying {title}"), true))
        }
        ValidateAppOutcome::Refused => Err(format!("Steam refused to verify {title}")),
        ValidateAppOutcome::Unavailable { reason } => {
            if cancel.is_cancelled() {
                let mut out = exec_ok();
                out.insert("abort".into(), json!(true));
                return Ok(Value::Object(out));
            }
            let url = format!("steam://validate/{app_id}");
            log::info!(
                "SteamGame: validate helper unavailable for appId {app_id} ({reason}); opening {url}"
            );
            ctx.opener.open(&url)?;
            if reason == "helper-failed" {
                // The hand-off is unchanged, but the user is told the helper failed (todo 11): the
                // reply's stdout is not shown, so the notice (copy keyed in the renderer) is what
                // makes it visible.
                log::warn!(
                    "SteamGame: verify helper failed for appId {app_id}; handed the verify to Steam via {url}"
                );
                crate::delete::push_request_notice(ctx, app_id, "verify-helper-failed", None);
                return Ok(reply(
                    format!("Steam's verify helper failed, so GameLib asked Steam to verify {title} instead"),
                    true,
                ));
            }
            Ok(reply(format!("Asked Steam to verify {title}"), true))
        }
    }
}

/// `String(runningAppId)` for the integer the running read answers.
fn format_running(running: f64) -> String {
    if running.fract() == 0.0 && running.abs() < 1e15 {
        format!("{}", running as i64)
    } else {
        running.to_string()
    }
}
