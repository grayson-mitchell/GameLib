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
//! The native leg of a several-installs removal (quick 261230-l5r) is [`uninstall_native_copy`]: the
//! same terminals, confirmed, with `nativeCopy` so that the install crate reads the native install's own
//! path instead of the library entry's.
//!
//! Shutdown (D-19): the op holds a Registrant while it runs. Nothing here spawns or sleeps except
//! through the process probe and the adoption read (bounded `Helper` probes).

use std::path::{Component, Path};

use gamelib_steaminstall::bridge_contents::{scan_bridge_bottle, BottleContents};
use gamelib_steaminstall::bridge_facts::{bottle_dir, bridge_bottle_name_for};
use gamelib_steaminstall::delete::copy_install_root;
use gamelib_steampoll::acf_state::AcfSource;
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

/// One Steam install of a title, as [`steam_installs`] found it.
///
/// `Debug` is written by hand: the path holds the user's name (T-28-04).
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SteamInstall {
    /// Which of the three: the Steam library, the shared `GameLibSteam` bottle or the title's bridge bottle.
    pub source: AcfSource,
    /// The folder, as the manifest places it: what the confirmation names and what the sweep compares.
    pub install_path: String,
    /// The bottle's name when the whole bottle goes with this install. Only for a `bridge` install whose
    /// folder is not shared and lies inside the title's own bottle; the shared Steam bottle always stays.
    pub bottle: Option<String>,
    /// What that bottle holds beyond the game (quick 261231-cdj): set exactly when `bottle` is.
    pub bottle_contents: Option<BottleContents>,
    /// Another manifest of the same library uses the folder: only Steam's record of this game goes, and the
    /// folder and any bottle stay.
    pub folder_shared: bool,
    /// Steam removes this install, after its own box (`native` only).
    pub steam_asks: bool,
}

impl std::fmt::Debug for SteamInstall {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SteamInstall")
            .field("source", &self.source)
            .field("bottle", &self.bottle)
            .field("bottle_contents", &self.bottle_contents.is_some())
            .field("folder_shared", &self.folder_shared)
            .field("steam_asks", &self.steam_asks)
            .finish_non_exhaustive()
    }
}

/// The one list of the Steam installs of a title: the button, its confirmation and the sweep all use it, so
/// that what is shown and what is deleted cannot drift apart. It reads and starts no process (on macOS,
/// which is the only place with anything to list).
///
/// Off macOS there are no bottles, so the answer is empty before anything is read. `None` when the list
/// could not be read at all (no poll roots, a failed or unreadable enumeration): that is never "no
/// installs". An entry that cannot be read, that is not `<steamapps>/common/<one folder>`, or whose
/// shared-folder question fails is left out: an unreadable fact never adds an install and never widens a
/// deletion.
pub fn steam_installs(
    ctx: &LaunchCtx,
    host: &InstallHost,
    app_id: &str,
) -> Option<Vec<SteamInstall>> {
    if ctx.platform != "darwin" {
        return Some(Vec::new());
    }
    let roots = route::poll_roots(ctx, &host.route, app_id)?;
    let reply = ctx
        .poll
        .op(
            "steampoll_acf_enumerate_copies",
            json!({ "roots": roots, "appId": app_id }),
        )
        .ok()?;
    let mut installs = Vec::new();
    for entry in reply.as_array()? {
        match steam_install(ctx, host, app_id, entry) {
            Ok(install) => installs.push(install),
            Err(why) => log::warn!("steam-installs: {app_id} one install left out ({why})"),
        }
    }
    Some(installs)
}

/// One enumerated entry as a [`SteamInstall`], or a fixed word saying why it is left out.
fn steam_install(
    ctx: &LaunchCtx,
    host: &InstallHost,
    app_id: &str,
    entry: &Value,
) -> Result<SteamInstall, &'static str> {
    let source = entry
        .get("source")
        .and_then(|source| AcfSource::deserialize(source).ok())
        .ok_or("source")?;
    let install_path = entry
        .get("installPath")
        .and_then(Value::as_str)
        .filter(|path| !path.is_empty())
        .ok_or("path")?;
    // The same placement the remover's pre-check demands: what cannot be removed is not listed.
    copy_install_root(install_path).ok_or("placement")?;
    let folder = Path::new(install_path);
    let (Some(steamapps), Some(name)) = (
        folder.parent().and_then(Path::parent),
        folder.file_name().and_then(|name| name.to_str()),
    ) else {
        return Err("placement");
    };
    let others = ctx
        .poll
        .op(
            "steampoll_acf_find_other_manifests",
            json!({
                "steamappsDir": steamapps.to_string_lossy(),
                "installdir": name,
                "appId": app_id,
            }),
        )
        .map_err(|_| "shared-folder")?;
    let folder_shared = !others.as_array().ok_or("shared-folder")?.is_empty();
    let bottle = (source == AcfSource::Bridge && !folder_shared)
        .then(|| bridge_bottle_name_for(app_id))
        .flatten()
        .filter(|own| {
            // Component by component: a sibling bottle's name may start with this one's, and a `..` would
            // leave the bottle.
            !folder.components().any(|c| c == Component::ParentDir)
                && folder.starts_with(bottle_dir(&ctx.paths.home, own))
        });
    // Read only for a bottle that would go: what the box must name, and the removal hold it to.
    let bottle_contents = bottle
        .as_ref()
        .map(|_| scan_bridge_bottle(&ctx.paths.home, app_id));
    let steam_asks = source == AcfSource::Native
        && native_rule(
            ctx,
            &host.adoption,
            app_id,
            route::native_delete_enabled(ctx),
        ) == NativeRule::Steam;
    Ok(SteamInstall {
        source,
        install_path: install_path.to_string(),
        bottle,
        bottle_contents,
        folder_shared,
        steam_asks,
    })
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
            None,
        )),
    }
}

/// How the native leg of a several-installs removal ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NativeCopyEnd {
    Removed,
    /// Steam was asked, so whether the files go is decided in Steam's own window.
    HandedToSteam,
    Refused,
}

impl NativeCopyEnd {
    /// A narrowed `ExecResult`. An unreadable one already says `failed`; anything that is not an object
    /// is refused too, never a removal.
    fn from_reply(reply: &Value) -> Self {
        let flag = |name: &str| reply.get(name) == Some(&Value::Bool(true));
        if !reply.is_object()
            || flag("refused")
            || flag("failed")
            || flag("abort")
            || reply.get("error").is_some()
        {
            Self::Refused
        } else if flag("handedOffToSteam") {
            Self::HandedToSteam
        } else {
            Self::Removed
        }
    }
}

/// Removes the install in the Steam library, the way Uninstall removes a game there, whatever other
/// installs the title has. It does not ask [`route::uninstall_route`]: with a bridge install that answers
/// Bridge. [`native_rule`] stays the only rule. The caller holds the user's confirmation and has made the
/// running-game check over every install. `expected_path` is where that confirmation saw the install: the
/// terminal refuses when the manifest names another folder, and never deletes by this path.
pub fn uninstall_native_copy(
    ctx: &LaunchCtx,
    host: &InstallHost,
    app_id: &str,
    facts: &RemovalFacts,
    expected_path: &str,
) -> NativeCopyEnd {
    let _work = ctx.register("steam-uninstall");
    let reply = uninstall_native(
        ctx,
        host,
        app_id,
        route::native_delete_enabled(ctx),
        facts,
        true,
        Some(expected_path),
    );
    NativeCopyEnd::from_reply(&reply)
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

/// The native terminal, in the mode the module table gives. `native_copy` is the path the user saw a
/// native install at: it adds `nativeCopy` and `expectedPath` to the terminal's inputs in every branch.
fn uninstall_native(
    ctx: &LaunchCtx,
    host: &InstallHost,
    app_id: &str,
    gamelib_delete: bool,
    facts: &RemovalFacts,
    confirmed: bool,
    native_copy: Option<&str>,
) -> Value {
    let inputs = || {
        let mut inputs = facts.to_inputs();
        if let Some(expected) = native_copy {
            inputs.insert("nativeCopy".to_string(), Value::Bool(true));
            inputs.insert("expectedPath".to_string(), json!(expected));
        }
        inputs
    };
    let terminal =
        |mode: &str| adoption::uninstall_native(ctx, &host.adoption, app_id, mode, inputs());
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
    fn native_copy_end_is_a_removal_only_for_a_clean_reply() {
        let clean = json!({ "stdout": "", "stderr": "" });
        assert_eq!(NativeCopyEnd::from_reply(&clean), NativeCopyEnd::Removed);
        let mut handed = clean.clone();
        handed["handedOffToSteam"] = json!(true);
        assert_eq!(
            NativeCopyEnd::from_reply(&handed),
            NativeCopyEnd::HandedToSteam
        );
        for (key, value) in [
            ("refused", json!(true)),
            ("failed", json!(true)),
            ("abort", json!(true)),
            ("error", json!("unreadable")),
        ] {
            let mut reply = handed.clone();
            reply[key] = value;
            assert_eq!(
                NativeCopyEnd::from_reply(&reply),
                NativeCopyEnd::Refused,
                "{key}"
            );
        }
        assert_eq!(
            NativeCopyEnd::from_reply(&Value::Null),
            NativeCopyEnd::Refused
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
