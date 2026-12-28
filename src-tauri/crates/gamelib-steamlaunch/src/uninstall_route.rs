//! The uninstall route: the non-bridge half of the uninstall route shell (90.2-18, ruling 1, D-05).
//!
//! What moved here: `uninstallRouteShell.ts` `uninstall()` for the native root, with its terminal
//! (`uninstallNative` over `steaminstall_uninstall_native`) and the unadopted removal
//! (`uninstallUnadoptedNativeDirectly`, ported as [`adoption::uninstall_unadopted`]). The route itself is
//! [`route::uninstall_route`] (platform capture, then the bridge bottle, the unprovisioned Steam bottle and
//! the root `install_path` resolves inside).
//!
//! | Route | What runs here |
//! | --- | --- |
//! | native | the mode the table below gives |
//! | refused (no known root, a non-numeric appId) | `{ stdout: '', stderr, refused: true }` |
//! | bottle (`install_path` inside the `GameLibSteam` bottle's `steamapps/common`) | mode `bottle` (96.3-11, `gamelib-steaminstall`'s `bottle_delete`) |
//! | bottle unprovisioned | the `steamBottleSetupRequired` frame, `{ stdout: '', stderr: '', refused: true }` (96.3-11) |
//! | bridge | nothing: [`UninstallAnswer`] names the route |
//!
//! A game in a native library goes by [`native_rule`], which the renderer's route query asks too.
//! `delegate` is `steam://uninstall` and the uninstall poll, in the install crate.
//!
//! | [`NativeRule`] | macOS | Windows and Linux |
//! | --- | --- | --- |
//! | `GameLib`: "Delete Steam games directly in GameLib" on (Windows and Linux: and Steam closed) | `gamelib` | `gamelib` |
//! | `UnadoptedOrSteam`: a pending record, a GameLib install the running Steam never adopted | `direct` | `gamelib` |
//! | `UnadoptedOrSteam`, the record no longer says so | `delegate` | `delegate` |
//! | `Steam` | `delegate` | `delegate` |
//!
//! On Windows and Linux GameLib deletes only when the call says that the user accepted GameLib's own
//! uninstall box (`confirmed`). Without it the mode is `delegate`, whatever the rule would say. macOS
//! ignores `confirmed`.
//!
//! Each native reply is narrowed as `parseExecReply` did; where it carries `clearPendingAdoption` the
//! pending record is deleted, its signed-in note dropped and the page status pushed (the install crate
//! already stopped the adoption watch). The bottled uninstall runs here since 96.3-11, through the same
//! in-process install op in mode `bottle` (no rustInvoke channel, D-17), and so does the guided-setup request
//! of the unprovisioned bottle (the frame goes out from here). Only the bridge route is answered to the TS.
//!
//! The removal facts (H8). What bounds a delete is read in the TS alone: the native poll roots, whether
//! the bridge copy decides `is_installed`, every other store's installs with their titles and the
//! protected roots. They arrive as [`RemovalFacts`] (unknown members refused, T-90.2-40) and travel to
//! the install crate unchanged. They only narrow a removal: the install crate's safety gate
//! (`gamelib-safety` `check_removal`, the protected roots) still decides, and known installs that could
//! not be read (`null`) are refused there as unknown.
//!
//! Shutdown (D-19): the op holds a Registrant while it runs. Nothing here spawns or sleeps except
//! through the process probe and the adoption read (bounded `Helper` probes).

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::adoption::{self, AdoptionHost};
use crate::install_route::InstallHost;
use crate::ports::LaunchCtx;
use crate::route::{self, UninstallRoute};

/// The native poll roots (`pollRootsFor(appId, 'native')`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RemovalRoots {
    pub steam_root: String,
    #[serde(default)]
    pub bottle_steamapps_root: Option<String>,
    #[serde(default)]
    pub bridge_steamapps_root: Option<String>,
}

/// One installed game of any store (`collectKnownInstalls`) with its title (`titleForKnownKey`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct KnownInstallFact {
    pub key: String,
    pub path: String,
    #[serde(default)]
    pub title: Option<String>,
}

/// The removal inputs only the TS holds (`gatherRemovalFacts`, 90.2-19).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RemovalFacts {
    pub roots: RemovalRoots,
    /// `isBridgeAuthoritativeForInstallState`.
    pub bridge_authoritative: bool,
    /// `None` (absent or `null`): the installs could not be read, which the safety gate refuses.
    #[serde(default)]
    pub known_installs: Option<Vec<KnownInstallFact>>,
    pub protected_roots: Vec<String>,
}

impl RemovalFacts {
    /// Decodes the TS facts; an unknown member, a missing required one or a wrong type is an `Err` naming
    /// no value (T-28-04).
    pub fn from_value(value: &Value) -> Result<RemovalFacts, String> {
        RemovalFacts::deserialize(value).map_err(|_| "steamlaunch:bad-removal-facts".to_string())
    }

    /// The members `steaminstall_uninstall_native` takes beside `appId` and `mode`.
    pub fn to_inputs(&self) -> Map<String, Value> {
        match serde_json::to_value(self) {
            Ok(Value::Object(map)) => map,
            _ => Map::new(),
        }
    }

    /// The roots as the ACF read takes them.
    pub fn roots_value(&self) -> Value {
        serde_json::to_value(&self.roots).unwrap_or(Value::Null)
    }
}

/// What [`uninstall`] answers.
#[derive(Clone, Debug, PartialEq)]
pub enum UninstallAnswer {
    /// The uninstall ran (or was refused) here: the TS `ExecResult`. Since 96.3-11 that includes a title in the
    /// `GameLibSteam` bottle and the unprovisioned bottle's guided-setup request.
    Done(Value),
    /// `uninstallBridgeGame`: the copy sits in this bridge bottle.
    Bridge { bottle: String },
}

impl UninstallAnswer {
    /// The wire answer: `{ result }`, or `{ route: 'bridge', bottle }`.
    pub fn to_json(&self) -> Value {
        match self {
            UninstallAnswer::Done(result) => json!({ "result": result }),
            UninstallAnswer::Bridge { bottle } => json!({ "route": "bridge", "bottle": bottle }),
        }
    }
}

/// Who removes a game in a native Steam library.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NativeRule {
    /// GameLib deletes it, after its own box.
    GameLib,
    /// A pending adoption record: GameLib deletes it if the running Steam never adopted it, else Steam
    /// uninstalls it.
    UnadoptedOrSteam,
    /// Steam uninstalls it, after Steam's own box.
    Steam,
}

/// The one rule of the route query and the uninstall. `native_delete` is the setting "Delete Steam games
/// directly in GameLib". On Windows and Linux it counts only while the Steam client is closed, so that
/// Steam does not go on listing a game whose files are gone. An unknown answer about Steam counts as
/// running, and so does a Steam at its login screen. The process probe runs only when the setting is on,
/// and never on macOS.
pub fn native_rule(
    ctx: &LaunchCtx,
    host: &AdoptionHost,
    app_id: &str,
    native_delete: bool,
) -> NativeRule {
    if native_delete
        && (ctx.platform == "darwin"
            || adoption::list_steam_client_pids(ctx, host).is_some_and(|pids| pids.is_empty()))
    {
        NativeRule::GameLib
    } else if adoption::read_pending(ctx, app_id).is_some() {
        NativeRule::UnadoptedOrSteam
    } else {
        NativeRule::Steam
    }
}

/// `uninstall(game, args)` for the native root (see the module table). `host` is the per-boot host the
/// install op uses (the same enricher, route host and adoption host). `confirmed` says that the user
/// accepted GameLib's own uninstall box for this call.
pub fn uninstall(
    ctx: &LaunchCtx,
    host: &InstallHost,
    app_id: &str,
    facts: &RemovalFacts,
    confirmed: bool,
) -> UninstallAnswer {
    let _work = ctx.register("steam-uninstall");
    match route::uninstall_route(ctx, &host.route, &host.enricher, app_id) {
        UninstallRoute::Bridge { bottle } => UninstallAnswer::Bridge { bottle },
        UninstallRoute::BottleSetupRequired => {
            UninstallAnswer::Done(request_bottle_setup(ctx, app_id))
        }
        UninstallRoute::Bottle => UninstallAnswer::Done(adoption::uninstall_native(
            ctx,
            &host.adoption,
            app_id,
            "bottle",
            facts.to_inputs(),
        )),
        UninstallRoute::Refused { stderr } => UninstallAnswer::Done(json!({
            "stdout": "",
            "stderr": stderr,
            "refused": true,
        })),
        UninstallRoute::Native { gamelib_delete } => UninstallAnswer::Done(uninstall_native(
            ctx,
            host,
            app_id,
            gamelib_delete,
            facts,
            confirmed,
        )),
    }
}

/// `requestBottleSetupForUninstall`: a bottle-eligible title whose CrossOver bottle was never provisioned has
/// nothing installed there to remove, so the guided setup is requested instead of a generic refusal (D-10/D-11):
/// the `steamBottleSetupRequired` frame with `{ appName }`, answered as `{ stdout: '', stderr: '', refused: true }`.
fn request_bottle_setup(ctx: &LaunchCtx, app_id: &str) -> Value {
    log::info!(
        "SteamGame: appId {app_id} is bottle-eligible but the bottle is not yet provisioned \u{2014} requesting guided setup instead of uninstalling"
    );
    ctx.frontend
        .emit(route::SETUP_CHANNEL, json!({ "appName": app_id }));
    json!({ "stdout": "", "stderr": "", "refused": true })
}

/// The native terminal, in the mode the module table gives.
fn uninstall_native(
    ctx: &LaunchCtx,
    host: &InstallHost,
    app_id: &str,
    gamelib_delete: bool,
    facts: &RemovalFacts,
    confirmed: bool,
) -> Value {
    let terminal = |mode: &str| {
        adoption::uninstall_native(ctx, &host.adoption, app_id, mode, facts.to_inputs())
    };
    let mac = ctx.platform == "darwin";
    // Nothing the rule could say would make GameLib delete here, so it is not asked and no process is
    // started.
    if !mac && !confirmed {
        return terminal("delegate");
    }
    match native_rule(ctx, &host.adoption, app_id, gamelib_delete) {
        NativeRule::GameLib => terminal("gamelib"),
        NativeRule::UnadoptedOrSteam => {
            let roots = facts.roots_value();
            let inputs = || facts.to_inputs();
            // `direct` is the macOS removal. Windows and Linux have no helper, so `gamelib` deletes there,
            // after the running-game check that `direct` does not make.
            let mode = if mac { "direct" } else { "gamelib" };
            adoption::uninstall_unadopted(ctx, &host.adoption, app_id, &roots, mode, &inputs)
                .unwrap_or_else(|| terminal("delegate"))
        }
        NativeRule::Steam => terminal("delegate"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts_json() -> Value {
        json!({
            "roots": {
                "steamRoot": "/s",
                "bottleSteamappsRoot": "/b/steamapps",
                "bridgeSteamappsRoot": null,
            },
            "bridgeAuthoritative": false,
            "knownInstalls": [{ "key": "gog:1", "path": "/g/one", "title": "One" }],
            "protectedRoots": ["/home/u"],
        })
    }

    #[test]
    fn uninstall_route_answers_a_result_or_the_bridge_route_and_nothing_else() {
        let exec = json!({ "stdout": "", "stderr": "delete-failed", "failed": true });
        assert_eq!(
            UninstallAnswer::Done(exec.clone()).to_json(),
            json!({ "result": exec })
        );
        assert_eq!(
            UninstallAnswer::Bridge {
                bottle: "GameLibSteamBridge-70".to_string()
            }
            .to_json(),
            json!({ "route": "bridge", "bottle": "GameLibSteamBridge-70" })
        );
    }

    #[test]
    fn uninstall_route_removal_facts_round_trip_to_the_install_crate_inputs() {
        let facts = RemovalFacts::from_value(&facts_json()).expect("valid facts");
        assert_eq!(Value::Object(facts.to_inputs()), facts_json());
        assert_eq!(facts.roots_value(), facts_json()["roots"]);
    }

    #[test]
    fn uninstall_route_removal_facts_refuse_unknown_members() {
        let mut widened = facts_json();
        widened["extraRoot"] = json!("/");
        assert!(RemovalFacts::from_value(&widened).is_err());
        let mut nested = facts_json();
        nested["roots"]["otherRoot"] = json!("/");
        assert!(RemovalFacts::from_value(&nested).is_err());
        let mut install = facts_json();
        install["knownInstalls"][0]["force"] = json!(true);
        assert!(RemovalFacts::from_value(&install).is_err());
        let mut missing = facts_json();
        missing.as_object_mut().map(|m| m.remove("protectedRoots"));
        assert!(RemovalFacts::from_value(&missing).is_err());
        let mut typed = facts_json();
        typed["bridgeAuthoritative"] = json!("false");
        assert!(RemovalFacts::from_value(&typed).is_err());
    }

    #[test]
    fn uninstall_route_unreadable_known_installs_stay_unknown() {
        let mut unread = facts_json();
        unread["knownInstalls"] = Value::Null;
        let facts = RemovalFacts::from_value(&unread).expect("null is allowed");
        assert_eq!(facts.known_installs, None);
        assert_eq!(facts.to_inputs()["knownInstalls"], Value::Null);
    }
}
