//! The update route: the non-bridge half of a Steam update (90.2-18, ruling 1, D-05).
//!
//! What moved here: `SteamGame.update(overwrites)` (`games.ts`), in its order:
//!
//! | Step | What runs here |
//! | --- | --- |
//! | a user-started update | the `user-install` auth trigger (an unattended one may only use a session already unlocked) |
//! | an opt-in DLC change | non-digit ids dropped, the rest parsed to u32 (T-90.2-62); a bridge copy answers the bridge route with the ids, any other copy the "Steam manages this copy" error |
//! | a bridge copy | the bridge route (with `unattended`): the delta update is bridge TS (D-04) |
//! | a Steam-registered native copy | unattended: `{ status: 'abort' }` (D-02); a user update: `steaminstall_update_native`, narrowed as `parseInstallResult` did |
//! | neither | the "Steam updates this game inside its bottle" error |
//!
//! The bridge-install-bottle read is the one the uninstall route uses
//! ([`gamelib_steaminstall::bridge_facts::find_bridge_install_bottle`]); the native copy is the one the ACF
//! update read finds over the native poll roots (`readAcfUpdateState(appId, 'native')`, a non-numeric appId,
//! unset roots or a failed read being "not registered").
//!
//! What stays TS: the per-boot auto-update attempt marker (`clearAutoUpdateAttempt` on a user update,
//! `noteAutoUpdateAttempt` before an unattended bridge run), and the bridge run itself.
//!
//! Shutdown (D-19): the op holds a Registrant while it runs; the hand-off to Steam is the install crate's op
//! (its own cancel registry). Nothing here spawns or sleeps.

use serde_json::{json, Value};

use crate::install_route::{error_result, generic_error, narrow_install_result};
use crate::ports::LaunchCtx;
use crate::route::{self, RouteHost};

/// The poll crate's ACF update read.
pub const ACF_READ_UPDATE: &str = "steampoll_acf_read_update";

/// The opt-in DLC change on a copy GameLib does not manage.
pub const ERROR_OPT_IN_STEAM_MANAGED: &str = "gamelib:steam.optInDlc.steamManaged";
const OPT_IN_STEAM_MANAGED_DEFAULT: &str =
    "Steam manages this copy's optional content. Turn it on or off in Steam.";
/// An update of a copy that is neither a bridge install nor Steam-registered.
pub const ERROR_NOT_BRIDGE_OR_NATIVE: &str = "gamelib:steam.update.notBridgeOrNative";
const NOT_BRIDGE_OR_NATIVE_DEFAULT: &str = "Steam updates this game inside its bottle.";

/// What [`update`] answers.
#[derive(Clone, Debug, PartialEq)]
pub enum UpdateAnswer {
    /// The update ran (or was refused) here: the TS `InstallResult`.
    Done(Value),
    /// `updateBridgeGame`: `{ unattended: true }` for an unattended update, `{ optInDlc }` for an opt-in
    /// DLC change (never unattended), nothing for a user update.
    Bridge {
        unattended: bool,
        opt_in_dlc: Option<Vec<u32>>,
    },
}

impl UpdateAnswer {
    /// The wire answer: `{ result }`, or `{ route: 'bridge', unattended, optInDlc }` (`optInDlc` the ids as
    /// strings, or `null`).
    pub fn to_json(&self) -> Value {
        match self {
            UpdateAnswer::Done(result) => {
                let mut result = result.clone();
                if let Some(members) = result.as_object_mut() {
                    members.remove("timedOut");
                }
                json!({ "result": result })
            }
            UpdateAnswer::Bridge {
                unattended,
                opt_in_dlc,
            } => json!({
                "route": "bridge",
                "unattended": unattended,
                "optInDlc": opt_in_dlc
                    .as_ref()
                    .map(|ids| ids.iter().map(u32::to_string).collect::<Vec<_>>()),
            }),
        }
    }
}

/// The opt-in DLC ids: every string of ASCII digits (`/^\d+$/`) that fits a u32, in order, once each (the
/// TS `Set`). Anything else in the list is dropped. `None` when the member is not a list.
pub fn opt_in_dlc_ids(list: &Value) -> Option<Vec<u32>> {
    let mut ids: Vec<u32> = Vec::new();
    for id in list.as_array()? {
        let Some(id) = id.as_str().filter(|s| route::numeric_app_id(s)) else {
            continue;
        };
        if let Ok(id) = id.parse::<u32>() {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
    }
    Some(ids)
}

/// `readAcfUpdateState(appId, 'native') !== null`.
fn steam_registered(ctx: &LaunchCtx, host: &RouteHost, app_id: &str) -> bool {
    if !route::numeric_app_id(app_id) {
        return false;
    }
    let Some(roots) = route::poll_roots(ctx, host, app_id) else {
        return false;
    };
    let args = json!({ "roots": roots, "appId": app_id, "source": "native" });
    matches!(ctx.poll.op(ACF_READ_UPDATE, args), Ok(fields) if !fields.is_null())
}

/// `update(overwrites)` (see the module table). `args` is the renderer's update overwrites; only
/// `unattended` (exactly `true`) and `steamOptInDlc` are read.
pub fn update(ctx: &LaunchCtx, host: &RouteHost, app_id: &str, args: &Value) -> UpdateAnswer {
    let _work = ctx.register("steam-update");
    let unattended = args.get("unattended") == Some(&Value::Bool(true));
    if !unattended {
        if let Err(reason) = ctx.auth.note("user-install") {
            log::warn!("SteamGame: the user-install auth trigger was refused: {reason}");
        }
    }
    let bridge =
        || gamelib_steaminstall::bridge_facts::find_bridge_install_bottle(&ctx.paths.home, app_id);

    if let Some(list) = args.get("steamOptInDlc").filter(|v| !v.is_null()) {
        let Some(ids) = opt_in_dlc_ids(list) else {
            return UpdateAnswer::Done(generic_error(ctx));
        };
        if bridge().is_some() {
            return UpdateAnswer::Bridge {
                unattended: false,
                opt_in_dlc: Some(ids),
            };
        }
        return UpdateAnswer::Done(error_result(
            ctx,
            ERROR_OPT_IN_STEAM_MANAGED,
            OPT_IN_STEAM_MANAGED_DEFAULT,
        ));
    }
    if bridge().is_some() {
        return UpdateAnswer::Bridge {
            unattended,
            opt_in_dlc: None,
        };
    }
    if steam_registered(ctx, host, app_id) {
        if unattended {
            log::info!("SteamGame: not auto-updating Steam-registered appId {app_id} (D-02)");
            return UpdateAnswer::Done(json!({ "status": "abort" }));
        }
        let request = json!({
            "appId": app_id,
            "experimentalInstallApp": route::experimental_install_app(ctx),
        });
        let result = ctx
            .install
            .update_native(request)
            .ok()
            .and_then(|reply| narrow_install_result(&reply))
            .unwrap_or_else(|| generic_error(ctx));
        return UpdateAnswer::Done(result);
    }
    UpdateAnswer::Done(error_result(
        ctx,
        ERROR_NOT_BRIDGE_OR_NATIVE,
        NOT_BRIDGE_OR_NATIVE_DEFAULT,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_route_opt_in_dlc_keeps_only_u32_digit_ids_once() {
        let list = json!([
            "900301",
            "x900302",
            "9003a3",
            "-900304",
            "",
            "900305",
            900306,
            null,
            "900301",
            "4294967295",
            "4294967296",
            "+7"
        ]);
        assert_eq!(
            opt_in_dlc_ids(&list),
            Some(vec![900301, 900305, 4_294_967_295])
        );
        assert_eq!(opt_in_dlc_ids(&json!([])), Some(vec![]));
        assert_eq!(opt_in_dlc_ids(&json!("900301")), None);
        assert_eq!(opt_in_dlc_ids(&json!({ "0": "900301" })), None);
    }

    #[test]
    fn update_route_answer_wire_shape() {
        assert_eq!(
            UpdateAnswer::Bridge {
                unattended: false,
                opt_in_dlc: Some(vec![900301, 7])
            }
            .to_json(),
            json!({ "route": "bridge", "unattended": false, "optInDlc": ["900301", "7"] })
        );
        assert_eq!(
            UpdateAnswer::Bridge {
                unattended: true,
                opt_in_dlc: None
            }
            .to_json(),
            json!({ "route": "bridge", "unattended": true, "optInDlc": null })
        );
        assert_eq!(
            UpdateAnswer::Done(json!({ "status": "abort" })).to_json(),
            json!({ "result": { "status": "abort" } })
        );
    }
}
