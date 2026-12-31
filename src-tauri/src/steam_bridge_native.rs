//! The three small Steam bridge channels, native (98.3-03, RET-01): `getSteamInstallSize`, `setSteamBridgeUserRoute` and
//! `steamRemoveAllCopies`.
//!
//! Each channel decodes the renderer's arguments strictly, then runs one body on a plain thread that holds a `Shutdown`
//! registrant. Every call into the rest of the shell goes through [`SteamBridgeShell`], so a test drives the bodies with
//! a recording fake. The bodies are held to the `small_channels` goldens, recorded from the TypeScript handlers they
//! replaced (`gamelib-steambridge/tests/fixtures/golden/small_channels`).
//!
//! A call with no argument or a second one is refused as invalid arguments, as the sidecar's tuple schemas refused it.
//! Everything inside the one argument is answered in the channel's own words.
//!
//! `steamRemoveAllCopies` is "Remove all Steam installs" (quick 261230-l5r). Its second argument is the list its
//! confirmation named. It claims the game, reads the facts, builds the list again and keeps only the entries that
//! are equal, member for member, to a confirmed one. A confirmed install that is not listed any more counts as gone
//! only when its own manifest reads absent; otherwise nothing at all is removed. It then asks whether the game
//! runs, removes the bottle and bridge installs through `steambridge_remove_all_copies`, then the Steam library's
//! install the way Uninstall does, and settles the entry without a message of its own. A bridge bottle that could
//! not be deleted is said in a notice, after everything else.
//!
//! Recorded differences from the TypeScript, all on the side that deletes less:
//!
//! - an unreadable census of known installs refuses the whole sweep and calls nothing, where the TypeScript sent
//!   `knownInstalls: null` and left each copy to the Rust guard;
//! - only an install the user was shown is removed, a game that runs (or may run) refuses the whole removal, and
//!   the Steam library's install is removed by the uninstall route's own rule, not by deleting it here;
//! - a second removal, move or uninstall of the game answers `busy` with a notice;
//! - a `setSteamBridgeUserRoute` payload with a member it does not know answers `invalid-payload`, as the boundary's
//!   strict schema refused it before the TypeScript body ran.
//!
//! Secret hygiene (T-28-04): a log line names the op, a numeric app id and a fixed word, never an argument or a path.

use super::*;

use std::path::PathBuf;

use gamelib_app::uninstall::Runner;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::EngineCtx;
use gamelib_info::sysinfo::format::filesize;
use gamelib_log::{Level, Prefix};
use gamelib_safety::census::known_install_key;
use gamelib_safety::wire::Known;
use gamelib_steambridge::ports::BridgeStore;
use gamelib_steambridge::prod::OwnerBridgeStore;
use gamelib_steambridge::verdict::{set_notice_acknowledged, set_user_route, UserRoute};
use gamelib_steaminstall::bridge_contents::BottleContents;
use gamelib_steamlaunch::route::NOTICE_REASONS;
use gamelib_steamlaunch::uninstall_route::{NativeCopyEnd, RemovalFacts, SteamInstall};
use gamelib_steampoll::acf_state::{
    copy_confirmed_gone, read_acf_state, AcfSource, AcfState, PollRoots,
};
use gamelib_store::json::Json;
use serde_json::{json, Value};

use crate::game_in_flight::GamesInFlight;

use crate::native_router::{invalid_args, on_plain_thread, NativeCtx, NativeFuture};
use crate::settings_native::settings_barrier;

/// The registrant one channel's body holds from before its thread starts until it returns.
const REGISTRANT: &str = "app-steam-bridge";

const INSTALL_SIZE: &str = "getSteamInstallSize";
const USER_ROUTE: &str = "setSteamBridgeUserRoute";
const REMOVE_ALL: &str = "steamRemoveAllCopies";

/// The install size no figure can be given for (D-03).
const UNKNOWN_SIZE: &str = "?? MB";

/// The `error` words of a removal's answer. The first two are also the sweep op's.
const INVALID_APP_ID: &str = "invalid appId";
const SWEEP_FAILED: &str = "sweep failed";
const BUSY: &str = "busy";
const GAME_RUNNING: &str = "game running";
const CHECK_FAILED: &str = "running check failed";

/// The most installs a confirmation can have listed: native, bottle and bridge.
const CONFIRMED_MAX: usize = 3;

/// What these channels call in the rest of the shell. Production is [`ProdShell`].
pub(crate) trait SteamBridgeShell: Send + Sync {
    /// The `steamcm_store_appdetails` reply for `app_id`. Blocking, from a plain thread.
    fn store_appdetails(&self, app_id: &str) -> Result<Value, String>;
    /// Creates the minimal `steam_metadata` entry of an app that has none, so a route the user picks for a game the
    /// library has not enriched yet is not lost (the TypeScript's `getOrCreateEntryForWrite`).
    fn ensure_metadata_entry(&self, app_id: &str) -> Result<(), String>;
    /// The `.bridge` records the verdict writers go through.
    fn verdict_store(&self) -> &dyn BridgeStore;
    /// Every other installed game, this Steam title left out; `None` when a store could not be read.
    fn known_installs(&self, app_id: &str) -> Option<Vec<Known>>;
    /// The folders no removal may touch; `None` before the settings can be read.
    fn protected_roots(&self) -> Option<Vec<String>>;
    /// The bottle names no removal may touch.
    fn protected_bottle_names(&self) -> Vec<String>;
    /// The Steam poll roots of `app_id`; `None` when they cannot be resolved.
    fn poll_roots(&self, app_id: &str) -> Option<Value>;
    /// Whether the bridge copy decides this game's installed state.
    fn bridge_authoritative(&self, app_id: &str) -> bool;
    /// Every Steam install of `app_id` as it is now ([`steam_installs`'s own list]); `None` when it cannot be read.
    ///
    /// [`steam_installs`'s own list]: gamelib_steamlaunch::uninstall_route::steam_installs
    fn steam_installs(&self, app_id: &str) -> Option<Vec<SteamInstall>>;
    /// Whether the game runs, asked over every one of `installs`; `None` when it cannot be told.
    fn running(&self, app_id: &str, installs: &[SteamInstall]) -> Option<bool>;
    /// The request notice `kind`, with no status update (a `done` would wipe `playing`).
    fn notify_refused(&self, app_id: &str, kind: &str);
    /// The notice that the bridge bottle `bottle` could not be deleted.
    fn notify_bottle_left(&self, app_id: &str, bottle: &str);
    /// The notice that the bridge bottle `bottle` was kept for what it holds.
    fn notify_bottle_changed(&self, app_id: &str, bottle: &str);
    /// Whether `source`'s install of the game is shown to be gone ([`manifest_absent`]).
    fn install_absent(&self, app_id: &str, source: AcfSource, roots: &Value) -> bool;
    /// `steambridge_remove_all_copies`: the sweep of the listed bottle and bridge installs.
    fn remove_all_copies(&self, args: &Value) -> Result<Value, String>;
    /// Removes the Steam library's install the way Uninstall does, and refuses when it is not at `expected_path`.
    fn uninstall_native_copy(
        &self,
        app_id: &str,
        facts: &RemovalFacts,
        expected_path: &str,
    ) -> NativeCopyEnd;
    /// Drops the forced Windows-via-bottle flag of a game whose bottle or bridge install went.
    fn forget_forced_windows(&self, app_id: &str);
    /// Settles the library entry over what is on disk now, with no message.
    fn settle(&self);
    /// One line of `gamelib.log`.
    fn log(&self, level: Level, message: &str);
}

/// What one channel runs over.
pub(crate) struct SteamBridgeEnv {
    pub(crate) shell: Arc<dyn SteamBridgeShell>,
    /// The native context the settings barrier waits on; without one there is nothing to wait for.
    pub(crate) native: Option<Arc<NativeCtx>>,
    /// Where the registrant is held: `global()` in the app.
    pub(crate) shutdown: Shutdown,
    /// The games with a move, uninstall or removal running: `global()` in the app.
    pub(crate) in_flight: GamesInFlight,
}

impl SteamBridgeEnv {
    /// The env over the running app.
    fn production(native: Arc<NativeCtx>) -> SteamBridgeEnv {
        SteamBridgeEnv {
            shell: Arc::new(ProdShell {
                engine: engine_dispatch::engine_ctx().cloned(),
                records: OwnerBridgeStore,
            }),
            native: Some(native),
            shutdown: gamelib_core::shutdown::global().clone(),
            in_flight: GamesInFlight::global(),
        }
    }

    /// Runs `body` on a plain thread (the store fetch and the sweep drive runtimes of their own) holding a registrant
    /// until it returns. Nothing starts once exit has begun.
    async fn run<T, F>(self, channel: &'static str, body: F) -> Result<T, String>
    where
        T: Send + 'static,
        F: FnOnce(&dyn SteamBridgeShell) -> T + Send + 'static,
    {
        let registrant = self.shutdown.register(REGISTRANT);
        if self.shutdown.token().is_cancelled() {
            return Err(format!("{channel}:shutting-down"));
        }
        let shell = self.shell;
        on_plain_thread(channel, move || {
            let _held = registrant;
            body(shell.as_ref())
        })
        .await
    }
}

/// A numeric app id of at most `max` digits.
fn numeric_id(value: &Value, max: usize) -> Option<&str> {
    value
        .as_str()
        .filter(|id| !id.is_empty() && id.len() <= max && id.bytes().all(|b| b.is_ascii_digit()))
}

/// The one positional argument of `channel`.
fn one_argument<'a>(channel: &str, args: &'a [Value]) -> Result<&'a Value, String> {
    match args {
        [value] => Ok(value),
        [] => Err(invalid_args(channel, &["0"], &["invalid_type"])),
        _ => Err(invalid_args(channel, &["(args)"], &["too_big"])),
    }
}

// ---------------------------------------------------------------------------------------------
// getSteamInstallSize
// ---------------------------------------------------------------------------------------------

/// The store's size figure for `app_id`, formatted as `filesize(n, { base: 2 })`, or `?? MB`.
fn install_size(shell: &dyn SteamBridgeShell, app_id: &str) -> String {
    let failed = |kind: &str| {
        shell.log(
            Level::Warning,
            &format!("getSteamInstallSize: store appdetails failed for appId {app_id}: {kind}"),
        );
    };
    match shell.store_appdetails(app_id) {
        Ok(reply) if reply.get("ok") == Some(&Value::Bool(true)) => {
            let bytes = reply
                .pointer("/result/storageBytes")
                .and_then(Value::as_f64);
            if let Some(bytes) = bytes.filter(|bytes| *bytes > 0.0) {
                return filesize(bytes, true);
            }
        }
        Ok(reply) => failed(
            reply
                .get("kind")
                .and_then(Value::as_str)
                .unwrap_or("unknown"),
        ),
        Err(_) => failed("no-answer"),
    }
    UNKNOWN_SIZE.to_string()
}

/// `getSteamInstallSize` over `env`. Only the app id arrives over IPC, so there is no installed fast path (D-10).
async fn install_size_channel(env: SteamBridgeEnv, args: &[Value]) -> Result<Value, String> {
    let value = one_argument(INSTALL_SIZE, args)?;
    let Some(app_id) = numeric_id(value, 10).map(str::to_string) else {
        env.shell.log(
            Level::Warning,
            "getSteamInstallSize: rejected an appId that is not a numeric string (T-06-01)",
        );
        return Ok(json!(UNKNOWN_SIZE));
    };
    let size = env
        .run(INSTALL_SIZE, move |shell| install_size(shell, &app_id))
        .await?;
    Ok(json!(size))
}

// ---------------------------------------------------------------------------------------------
// setSteamBridgeUserRoute
// ---------------------------------------------------------------------------------------------

/// The members of the renderer's route object.
const ROUTE_MEMBERS: [&str; 3] = ["acknowledgeReason", "appId", "userRoute"];

/// One checked `setSteamBridgeUserRoute` payload.
struct RouteRequest {
    app_id: String,
    user_route: Option<UserRoute>,
    reason: Option<&'static str>,
}

/// Decodes the route object; `Err` is the refusal word the renderer is answered with (T-98.3-06).
fn route_request(payload: &Value) -> Result<RouteRequest, &'static str> {
    let object = match payload {
        Value::Object(object) => object,
        // The TypeScript's `typeof` check took an array for an object, and then found no appId in it.
        Value::Array(_) => return Err("invalid-appId"),
        _ => return Err("invalid-payload"),
    };
    if object
        .keys()
        .any(|key| !ROUTE_MEMBERS.contains(&key.as_str()))
    {
        return Err("invalid-payload");
    }
    let app_id = object
        .get("appId")
        .and_then(|value| numeric_id(value, 10))
        .ok_or("invalid-appId")?
        .to_string();
    let user_route = match object.get("userRoute") {
        Some(Value::Null) => None,
        Some(Value::String(route)) if route == "bottle" => Some(UserRoute::Bottle),
        Some(Value::String(route)) if route == "bridge" => Some(UserRoute::Bridge),
        _ => return Err("invalid-userRoute"),
    };
    let reason = match object.get("acknowledgeReason") {
        None => None,
        Some(value) => Some(
            NOTICE_REASONS
                .iter()
                .map(|reason| reason.as_str())
                .find(|reason| value.as_str() == Some(reason))
                .ok_or("invalid-acknowledgeReason")?,
        ),
    };
    Ok(RouteRequest {
        app_id,
        user_route,
        reason,
    })
}

/// Persists the override (or removes it) and, when a notice was acknowledged, which one.
fn write_route(shell: &dyn SteamBridgeShell, request: &RouteRequest) -> Result<(), String> {
    shell.ensure_metadata_entry(&request.app_id)?;
    set_user_route(shell.verdict_store(), &request.app_id, request.user_route)?;
    if let Some(reason) = request.reason {
        set_notice_acknowledged(shell.verdict_store(), &request.app_id, reason)?;
    }
    Ok(())
}

/// `setSteamBridgeUserRoute` over `env`: every refusal is answered before anything is written.
async fn user_route_channel(env: SteamBridgeEnv, args: &[Value]) -> Result<Value, String> {
    let request = match route_request(one_argument(USER_ROUTE, args)?) {
        Ok(request) => request,
        Err(word) => {
            env.shell.log(
                Level::Warning,
                &format!("setSteamBridgeUserRoute: rejected a payload, {word} (T-51-30)"),
            );
            return Ok(json!({ "ok": false, "error": word }));
        }
    };
    env.run(USER_ROUTE, move |shell| write_route(shell, &request))
        .await??;
    Ok(json!({ "ok": true }))
}

// ---------------------------------------------------------------------------------------------
// steamRemoveAllCopies
// ---------------------------------------------------------------------------------------------

/// `{ removed, refused, error? }`.
fn tally(removed: u64, refused: u64, error: Option<&str>) -> Value {
    let mut out = json!({ "removed": removed, "refused": refused });
    if let Some(error) = error {
        out["error"] = json!(error);
    }
    out
}

/// Whether `source`'s manifest of the game reads absent and can be believed. A library on an unplugged drive and
/// a manifest that does not parse read absent too, so the manifest file must also be missing from every folder that
/// could hold it, and for the Steam library every listed folder must be there.
fn manifest_absent(roots: &Value, app_id: &str, source: AcfSource) -> bool {
    let Ok(roots) = serde_json::from_value::<PollRoots>(roots.clone()) else {
        return false;
    };
    if !matches!(read_acf_state(&roots, app_id, source), AcfState::Absent) {
        return false;
    }
    let bottled = match source {
        AcfSource::Native => return copy_confirmed_gone(&roots, app_id, source, None),
        AcfSource::Bottle => &roots.bottle_steamapps_root,
        AcfSource::Bridge => &roots.bridge_steamapps_root,
    };
    bottled.as_deref().is_some_and(|root| {
        let manifest = PathBuf::from(root).join(format!("appmanifest_{app_id}.acf"));
        matches!(manifest.try_exists(), Ok(false))
    })
}

/// What the sweep op came to. Its reply when it is a tally; anything else is a sweep that did not complete,
/// never a clean one.
struct Swept {
    removed: u64,
    refused: u64,
    /// A listed bridge bottle stayed, though that install's files went.
    bottle_left: bool,
    /// It stayed because it holds more than was shown, not because its removal failed.
    bottle_changed: bool,
    /// An entry was refused, with nothing of it gone, because its bottle holds more than was shown.
    contents_changed: bool,
    error: Option<&'static str>,
}

fn read_tally(reply: &Value) -> Swept {
    let count = |name: &str| reply.get(name).and_then(Value::as_u64);
    let failed = Swept {
        removed: 0,
        refused: 0,
        bottle_left: false,
        bottle_changed: false,
        contents_changed: false,
        error: Some(SWEEP_FAILED),
    };
    let (Some(removed), Some(refused)) = (count("removed"), count("refused")) else {
        return failed;
    };
    let error = match reply.get("error").map(Value::as_str) {
        None => None,
        Some(Some(INVALID_APP_ID)) => Some(INVALID_APP_ID),
        Some(Some(SWEEP_FAILED)) => Some(SWEEP_FAILED),
        Some(_) => return failed,
    };
    Swept {
        removed,
        refused,
        bottle_left: reply.get("bottleLeft") == Some(&Value::Bool(true)),
        bottle_changed: reply.get("bottleChanged") == Some(&Value::Bool(true)),
        contents_changed: reply.get("contentsChanged") == Some(&Value::Bool(true)),
        error,
    }
}

/// The confirmed list: one to three installs, decoded strictly, no source twice, and a bottle report only for a
/// bottle and within its bounds.
fn confirmed_installs(value: &Value) -> Option<Vec<SteamInstall>> {
    let installs: Vec<SteamInstall> = serde_json::from_value(value.clone()).ok()?;
    let distinct = installs
        .iter()
        .enumerate()
        .all(|(at, install)| installs[..at].iter().all(|o| o.source != install.source));
    let reports = installs.iter().all(|install| {
        install
            .bottle_contents
            .as_ref()
            .is_none_or(|report| install.bottle.is_some() && report.within_bounds())
    });
    ((1..=CONFIRMED_MAX).contains(&installs.len()) && distinct && reports).then_some(installs)
}

/// Whether the two say the same of an install, the bottle report apart: that one has its own rule.
fn same_install(a: &SteamInstall, b: &SteamInstall) -> bool {
    let bare = |install: &SteamInstall| SteamInstall {
        bottle_contents: None,
        ..install.clone()
    };
    bare(a) == bare(b)
}

/// The report the sweep may delete `current`'s bottle under: what the box showed of it. `Ok(None)` keeps the bottle,
/// because none goes with this install or the user keeps it. `Err` is a bottle that holds more than was shown.
fn bottle_to_delete(
    current: &SteamInstall,
    confirmed: &SteamInstall,
    keep_bottle: bool,
) -> Result<Option<BottleContents>, ()> {
    if keep_bottle || current.bottle.is_none() {
        return Ok(None);
    }
    let shown = confirmed
        .bottle_contents
        .clone()
        .unwrap_or_else(BottleContents::nothing);
    let now = current
        .bottle_contents
        .clone()
        .unwrap_or_else(BottleContents::unchecked);
    if shown.allows_deleting(&now) {
        Ok(Some(shown))
    } else {
        Err(())
    }
}

/// Removes the confirmed installs that are still what was confirmed. Nothing is removed unless every fact was read:
/// an unknown census of the other installs refuses the whole removal (T-98.3-07).
fn remove_all(
    shell: &dyn SteamBridgeShell,
    app_id: &str,
    confirmed: &[SteamInstall],
    keep_bottle: bool,
) -> Value {
    let line = |level: Level, word: &str| {
        shell.log(
            level,
            &format!("steamRemoveAllCopies: {word} for appId {app_id}"),
        );
    };
    let failed = |word: &str| {
        line(Level::Warning, &format!("{word}, nothing removed"));
        tally(0, 0, Some(SWEEP_FAILED))
    };
    let Some(roots) = shell.poll_roots(app_id) else {
        return failed("the poll roots could not be read");
    };
    let bridge_authoritative = shell.bridge_authoritative(app_id);
    let Some(known_installs) = shell.known_installs(app_id) else {
        return failed("the known installs could not be read");
    };
    let Some(protected_roots) = shell.protected_roots() else {
        return failed("the protected folders could not be read");
    };
    let Some(now) = shell.steam_installs(app_id) else {
        return failed("the installs could not be read");
    };

    // Only what is equal, member for member, to what was confirmed is removed, and a bottle only when it holds
    // nothing beyond what was shown (quick 261231-cdj). One that differs counts refused, one that is gone counts
    // neither way, and one that appeared since is in neither list.
    let mut refused = 0u64;
    // A bridge install was left for what its bottle holds: said at the end, so that it is not overwritten.
    let mut contents_refused = false;
    let say_contents = |refused: bool| {
        if refused {
            shell.notify_refused(app_id, "uninstall-refused-bottle-contents");
        }
    };
    let mut bottled = Vec::new();
    let mut native = None;
    // Confirmed installs that are not listed now and are not shown to be gone: updating, or unreadable.
    let mut unclear = 0u64;
    // The running check looks under what is there now and under what was confirmed and is not gone. A confirmed
    // path is only ever looked under, never deleted.
    let mut watched = now.clone();
    for install in confirmed {
        match now.iter().find(|current| current.source == install.source) {
            Some(current) if same_install(current, install) => match current.source {
                AcfSource::Native => native = Some(current),
                AcfSource::Bottle | AcfSource::Bridge => {
                    match bottle_to_delete(current, install, keep_bottle) {
                        Ok(report) => bottled.push((current, report)),
                        Err(()) => {
                            line(
                                Level::Warning,
                                "a bridge bottle holds more than was shown, that install is left",
                            );
                            refused += 1;
                            contents_refused = true;
                        }
                    }
                }
            },
            Some(current) => {
                refused += 1;
                if current.install_path != install.install_path {
                    watched.push(install.clone());
                }
            }
            None if shell.install_absent(app_id, install.source, &roots) => {}
            None => unclear += 1,
        }
    }
    let there = refused + unclear + bottled.len() as u64 + u64::from(native.is_some());
    // Nothing at all is removed then: the closing observation does not count an install it cannot read, so it
    // would clear the entry over one that is still there.
    if unclear > 0 {
        line(
            Level::Warning,
            "a confirmed install cannot be read, nothing removed",
        );
        say_contents(contents_refused);
        return tally(0, there, None);
    }
    if bottled.is_empty() && native.is_none() {
        line(Level::Info, "nothing confirmed is left to remove");
        say_contents(contents_refused);
        return tally(0, refused, None);
    }

    match shell.running(app_id, &watched) {
        Some(false) => {}
        Some(true) => {
            line(Level::Warning, "the game is running, nothing removed");
            shell.notify_refused(app_id, "uninstall-refused-running");
            return tally(0, 0, Some(GAME_RUNNING));
        }
        None => {
            line(Level::Warning, "the running check failed, nothing removed");
            shell.notify_refused(app_id, "uninstall-check-failed");
            return tally(0, 0, Some(CHECK_FAILED));
        }
    }

    let mut removed = 0u64;
    let mut files_went = false;
    let mut left_bottle = None;
    let mut error = None;
    if !bottled.is_empty() {
        let copies: Vec<Value> = bottled
            .iter()
            .map(|(install, report)| {
                json!({
                    "source": install.source,
                    "installPath": install.install_path,
                    "bottleContents": report,
                })
            })
            .collect();
        let args = json!({
            "appName": app_id,
            "removal": {
                "knownInstalls": &known_installs,
                "selfKey": known_install_key("steam", app_id),
                "protectedRoots": &protected_roots,
                "protectedNames": shell.protected_bottle_names(),
            },
            "observe": { "roots": &roots, "bridgeAuthoritative": bridge_authoritative },
            "copies": copies,
            "nativeFollows": native.is_some(),
        });
        let swept = match shell.remove_all_copies(&args) {
            Ok(reply) => read_tally(&reply),
            Err(_) => {
                line(Level::Warning, "the sweep did not answer");
                read_tally(&Value::Null)
            }
        };
        // An install whose bottle stayed counts refused, and its files are gone all the same.
        files_went = swept.removed > 0 || swept.bottle_left;
        if swept.bottle_left {
            left_bottle = bottled
                .iter()
                .find_map(|(install, _)| install.bottle.as_deref())
                .map(|bottle| (bottle, swept.bottle_changed));
        }
        contents_refused |= swept.contents_changed;
        removed += swept.removed;
        refused += swept.refused;
        error = swept.error;
    }

    // The Steam library's install goes last, and only after a sweep that completed.
    let mut handed_to_steam = false;
    if let (Some(native), None) = (native, error) {
        // The facts already read; the known installs carry no titles.
        let facts = RemovalFacts::from_value(&json!({
            "roots": &roots,
            "bridgeAuthoritative": bridge_authoritative,
            "knownInstalls": &known_installs,
            "protectedRoots": &protected_roots,
        }));
        let end = facts.map_or(NativeCopyEnd::Refused, |facts| {
            shell.uninstall_native_copy(app_id, &facts, &native.install_path)
        });
        match end {
            NativeCopyEnd::Removed => removed += 1,
            NativeCopyEnd::HandedToSteam => handed_to_steam = true,
            NativeCopyEnd::Refused => refused += 1,
        }
    }

    if files_went {
        shell.forget_forced_windows(app_id);
    }
    shell.settle();
    // Last, so that no notice of the native leg takes its place.
    match left_bottle {
        Some((bottle, true)) => shell.notify_bottle_changed(app_id, bottle),
        Some((bottle, false)) => shell.notify_bottle_left(app_id, bottle),
        None => {}
    }
    say_contents(contents_refused);

    line(
        Level::Info,
        &format!(
            "removed {removed}, refused {refused}{}{}",
            if handed_to_steam { ", Steam asked" } else { "" },
            if error.is_some() {
                ", the sweep failed"
            } else {
                ""
            },
        ),
    );
    let mut out = tally(removed, refused, error);
    if handed_to_steam {
        out["handedToSteam"] = json!(true);
    }
    if left_bottle.is_some() {
        out["bottleLeft"] = json!(true);
    }
    out
}

/// `steamRemoveAllCopies` over `env`: the app name, the installs its confirmation listed, and whether the user keeps
/// the bridge bottle.
async fn remove_all_channel(env: SteamBridgeEnv, args: &[Value]) -> Result<Value, String> {
    let (name, copies, keep) = match args {
        [name, copies, keep] => (name, copies, keep),
        [] => return Err(invalid_args(REMOVE_ALL, &["0"], &["invalid_type"])),
        [_] => return Err(invalid_args(REMOVE_ALL, &["1"], &["invalid_type"])),
        [_, _] => return Err(invalid_args(REMOVE_ALL, &["2"], &["invalid_type"])),
        _ => return Err(invalid_args(REMOVE_ALL, &["(args)"], &["too_big"])),
    };
    let confirmed = confirmed_installs(copies)
        .ok_or_else(|| invalid_args(REMOVE_ALL, &["1"], &["invalid_type"]))?;
    let keep_bottle = keep
        .as_bool()
        .ok_or_else(|| invalid_args(REMOVE_ALL, &["2"], &["invalid_type"]))?;
    let Some(app_id) = numeric_id(name, 64).map(str::to_string) else {
        env.shell.log(
            Level::Warning,
            "steamRemoveAllCopies: rejected non-string or non-numeric appName",
        );
        return Ok(tally(0, 0, Some(INVALID_APP_ID)));
    };
    let Some(claim) = env.in_flight.claim(Runner::Steam, &app_id) else {
        return env
            .run(REMOVE_ALL, move |shell| {
                shell.log(
                    Level::Warning,
                    &format!("steamRemoveAllCopies: the game is busy for appId {app_id}, nothing removed"),
                );
                shell.notify_refused(&app_id, "uninstall-refused-installing");
                tally(0, 0, Some(BUSY))
            })
            .await;
    };
    // The protected folders come from the settings, so the settings writes already sent are waited for.
    if let Some(native) = &env.native {
        settings_barrier(native).await?;
    }
    env.run(REMOVE_ALL, move |shell| {
        let _claim = claim;
        remove_all(shell, &app_id, &confirmed, keep_bottle)
    })
    .await
}

// ---------------------------------------------------------------------------------------------
// The renderer channels
// ---------------------------------------------------------------------------------------------

/// `getSteamInstallSize`: the size shown before an install.
pub(crate) fn get_steam_install_size(ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move { install_size_channel(SteamBridgeEnv::production(ctx), &args).await })
}

/// `setSteamBridgeUserRoute`: the user's own bridge or bottle override and notice acknowledgement.
pub(crate) fn set_steam_bridge_user_route(ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move { user_route_channel(SteamBridgeEnv::production(ctx), &args).await })
}

/// `steamRemoveAllCopies`: removes the confirmed Steam installs of one title.
pub(crate) fn steam_remove_all_copies(ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move { remove_all_channel(SteamBridgeEnv::production(ctx), &args).await })
}

// ---------------------------------------------------------------------------------------------
// The production shell
// ---------------------------------------------------------------------------------------------

/// The shell's own bodies, called in process. Every method here runs on the channel's plain thread.
struct ProdShell {
    engine: Option<Arc<EngineCtx>>,
    records: OwnerBridgeStore,
}

impl SteamBridgeShell for ProdShell {
    fn store_appdetails(&self, app_id: &str) -> Result<Value, String> {
        gamelib_steamcm::dispatch("steamcm_store_appdetails", &[json!({ "appId": app_id })])
    }

    fn ensure_metadata_entry(&self, app_id: &str) -> Result<(), String> {
        let owner = gamelib_steamlib::dispatch::facade::current()
            .ok_or_else(|| gamelib_steambridge::prod::NOT_READY.to_string())?;
        if owner.metadata_entry(app_id).is_some() {
            return Ok(());
        }
        self.log(
            Level::Info,
            &format!("bridgeVerdict: appId {app_id} -- no metadata entry exists yet; creating a minimal one to record a bridge verdict"),
        );
        let base =
            json!({ "art_cover": "", "art_square": "", "extra": { "reqs": [] }, "bridge": {} });
        owner
            .write_metadata_entry_or_subkeys(app_id, Json::from(base), Vec::new())
            .map(|_| ())
            .map_err(|_| gamelib_steambridge::prod::STORE_WRITE.to_string())
    }

    fn verdict_store(&self) -> &dyn BridgeStore {
        &self.records
    }

    fn known_installs(&self, app_id: &str) -> Option<Vec<Known>> {
        crate::safety_dispatch::census_for("steam", app_id)
    }

    fn protected_roots(&self) -> Option<Vec<String>> {
        self.engine
            .as_deref()
            .map(crate::safety_native::protected_roots_now)
    }

    fn protected_bottle_names(&self) -> Vec<String> {
        let user_data: PathBuf = match &self.engine {
            Some(engine) => engine.paths.user_data.clone(),
            None => return Vec::new(),
        };
        crate::steambridge_dispatch::bridge_protected_names(&user_data)
    }

    fn poll_roots(&self, app_id: &str) -> Option<Value> {
        crate::steamlaunch_dispatch::poll_roots_in_process(app_id)
    }

    fn bridge_authoritative(&self, app_id: &str) -> bool {
        gamelib_steamlib::dispatch::facade::current().is_some_and(|owner| {
            owner.is_bridge_authoritative(
                app_id,
                gamelib_steamlaunch::route::allowlist_is_seed(app_id),
            )
        })
    }

    fn steam_installs(&self, app_id: &str) -> Option<Vec<SteamInstall>> {
        crate::steamlaunch_dispatch::steam_installs_in_process(app_id)
    }

    fn running(&self, app_id: &str, installs: &[SteamInstall]) -> Option<bool> {
        let ctx = crate::steaminstall_dispatch::op_ctx()?;
        let folders: Vec<String> = installs.iter().map(|i| i.install_path.clone()).collect();
        let native = gamelib_steaminstall::delete::game_running(&ctx, app_id, &folders).ok();
        if native == Some(true) {
            return Some(true);
        }
        let bottled: Vec<PathBuf> = installs
            .iter()
            .filter(|i| i.source != AcfSource::Native)
            .map(|i| PathBuf::from(&i.install_path))
            .collect();
        let open = if bottled.is_empty() {
            Some(false)
        } else {
            gamelib_steambridge::session::ops::installs_open(app_id, &bottled)
        };
        // Any yes is yes; a "no" needs both to say so.
        match (native, open) {
            (_, Some(true)) => Some(true),
            (Some(false), Some(false)) => Some(false),
            _ => None,
        }
    }

    fn notify_refused(&self, app_id: &str, kind: &str) {
        if let Some(ctx) = crate::steaminstall_dispatch::op_ctx() {
            gamelib_steaminstall::delete::push_request_notice(&ctx, app_id, kind, None);
        }
    }

    fn notify_bottle_left(&self, app_id: &str, bottle: &str) {
        if let Some(ctx) = crate::steaminstall_dispatch::op_ctx() {
            gamelib_steaminstall::delete::push_bottle_left_notice(&ctx, app_id, bottle);
        }
    }

    fn notify_bottle_changed(&self, app_id: &str, bottle: &str) {
        if let Some(ctx) = crate::steaminstall_dispatch::op_ctx() {
            gamelib_steaminstall::delete::push_bottle_kept_notice(&ctx, app_id, bottle);
        }
    }

    fn install_absent(&self, app_id: &str, source: AcfSource, roots: &Value) -> bool {
        manifest_absent(roots, app_id, source)
    }

    fn remove_all_copies(&self, args: &Value) -> Result<Value, String> {
        crate::steambridge_dispatch::rpc_steambridge_remove_all_copies(std::slice::from_ref(args))
    }

    fn uninstall_native_copy(
        &self,
        app_id: &str,
        facts: &RemovalFacts,
        expected_path: &str,
    ) -> NativeCopyEnd {
        crate::steamlaunch_dispatch::uninstall_native_copy_in_process(app_id, facts, expected_path)
    }

    fn forget_forced_windows(&self, app_id: &str) {
        if let Some(owner) = gamelib_steamlib::dispatch::facade::current() {
            owner.forget_forced_windows(app_id);
        }
    }

    fn settle(&self) {
        crate::steam_reconcile::refresh_install_state_in_process();
    }

    fn log(&self, level: Level, message: &str) {
        gamelib_log::log(Prefix::Steam, level, message);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::collections::BTreeMap;

    /// The floor the recorder carries (`steamSmallChannelsOracle.test.ts`).
    const FLOOR: usize = 35;

    /// The app every recorded case is about.
    const APP: &str = "730";

    fn family_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("crates/gamelib-steambridge/tests/fixtures/golden/small_channels")
    }

    /// Every case whose id starts with `prefix`, sorted.
    fn cases(prefix: &str) -> Vec<(String, Value)> {
        let mut out: Vec<(String, Value)> = std::fs::read_dir(family_dir())
            .expect("the family folder")
            .filter_map(|entry| {
                let path = entry.ok()?.path();
                let id = path.file_stem()?.to_str()?.to_string();
                if !id.starts_with(prefix) {
                    return None;
                }
                let text = std::fs::read_to_string(&path).expect("a case");
                Some((id, serde_json::from_str(&text).expect("case json")))
            })
            .collect();
        out.sort_by(|a, b| a.0.cmp(&b.0));
        assert!(!out.is_empty(), "no {prefix} cases");
        out
    }

    /// A shell that answers what a case recorded and keeps what it was asked.
    #[derive(Default)]
    struct Fake {
        appdetails: Option<Result<Value, String>>,
        entries: Mutex<BTreeMap<String, Value>>,
        known: Option<Vec<Known>>,
        roots: Option<Value>,
        authoritative: bool,
        protected_roots: Option<Vec<String>>,
        protected_names: Vec<String>,
        sweep: Option<Result<Value, String>>,
        /// The installs as they are now; `None`: the list cannot be read.
        installs: Option<Vec<SteamInstall>>,
        /// The running check's answer; the default is "cannot tell".
        running: Option<bool>,
        /// What the native removal comes to; the default is refused.
        native_end: Option<NativeCopyEnd>,
        /// The sources whose own manifest reads absent.
        absent: Vec<AcfSource>,
        /// The path each native removal was told to expect.
        expected: Mutex<Vec<String>>,
        /// The folders each running check was given.
        checked: Mutex<Vec<Vec<String>>>,
        /// Every call that reached past the arguments, in order.
        calls: Mutex<Vec<String>>,
        /// The arguments of each sweep.
        swept: Mutex<Vec<Value>>,
    }

    impl Fake {
        fn called(&self, what: &str) {
            self.calls.lock().unwrap().push(what.to_string());
        }

        fn calls(&self) -> Vec<String> {
            self.calls.lock().unwrap().clone()
        }
    }

    impl BridgeStore for Fake {
        fn bridge_record(&self, app_id: &str) -> Option<Value> {
            self.entries
                .lock()
                .unwrap()
                .get(app_id)?
                .get("bridge")
                .cloned()
        }

        fn replace_bridge_record(
            &self,
            app_id: &str,
            record: Option<Value>,
        ) -> Result<bool, String> {
            self.called("write");
            let mut entries = self.entries.lock().unwrap();
            let Some(entry) = entries.get_mut(app_id).and_then(Value::as_object_mut) else {
                return Ok(false);
            };
            match record {
                Some(record) => entry.insert("bridge".to_string(), record),
                None => entry.remove("bridge"),
            };
            Ok(true)
        }
    }

    impl SteamBridgeShell for Fake {
        fn store_appdetails(&self, _app_id: &str) -> Result<Value, String> {
            self.called("appdetails");
            self.appdetails.clone().expect("a scripted store answer")
        }
        fn ensure_metadata_entry(&self, app_id: &str) -> Result<(), String> {
            self.called("ensure");
            self.entries
                .lock()
                .unwrap()
                .entry(app_id.to_string())
                .or_insert_with(
                    || json!({ "art_cover": "", "art_square": "", "extra": { "reqs": [] }, "bridge": {} }),
                );
            Ok(())
        }
        fn verdict_store(&self) -> &dyn BridgeStore {
            self
        }
        fn known_installs(&self, _app_id: &str) -> Option<Vec<Known>> {
            self.called("census");
            self.known.clone()
        }
        fn protected_roots(&self) -> Option<Vec<String>> {
            self.protected_roots.clone()
        }
        fn protected_bottle_names(&self) -> Vec<String> {
            self.protected_names.clone()
        }
        fn poll_roots(&self, _app_id: &str) -> Option<Value> {
            self.called("roots");
            self.roots.clone()
        }
        fn bridge_authoritative(&self, _app_id: &str) -> bool {
            self.authoritative
        }
        fn steam_installs(&self, _app_id: &str) -> Option<Vec<SteamInstall>> {
            self.called("installs");
            self.installs.clone()
        }
        fn running(&self, _app_id: &str, installs: &[SteamInstall]) -> Option<bool> {
            self.called("running");
            self.checked
                .lock()
                .unwrap()
                .push(installs.iter().map(|i| i.install_path.clone()).collect());
            self.running
        }
        fn notify_refused(&self, app_id: &str, kind: &str) {
            self.called(&format!("notice {app_id} {kind}"));
        }
        fn notify_bottle_left(&self, app_id: &str, bottle: &str) {
            self.called(&format!("bottle left {app_id} {bottle}"));
        }
        fn notify_bottle_changed(&self, app_id: &str, bottle: &str) {
            self.called(&format!("bottle changed {app_id} {bottle}"));
        }
        fn install_absent(&self, _app_id: &str, source: AcfSource, roots: &Value) -> bool {
            assert!(roots.is_object());
            self.absent.contains(&source)
        }
        fn remove_all_copies(&self, args: &Value) -> Result<Value, String> {
            self.called("sweep");
            self.swept.lock().unwrap().push(args.clone());
            self.sweep.clone().expect("a scripted sweep answer")
        }
        fn uninstall_native_copy(
            &self,
            _app_id: &str,
            facts: &RemovalFacts,
            expected_path: &str,
        ) -> NativeCopyEnd {
            self.called("native");
            self.expected
                .lock()
                .unwrap()
                .push(expected_path.to_string());
            assert!(facts
                .known_installs
                .as_ref()
                .is_some_and(|known| known.iter().all(|k| k.title.is_none())));
            self.native_end.unwrap_or(NativeCopyEnd::Refused)
        }
        fn forget_forced_windows(&self, _app_id: &str) {
            self.called("forget");
        }
        fn settle(&self) {
            self.called("settle");
        }
        fn log(&self, _level: Level, _message: &str) {}
    }

    fn env(shell: &Arc<Fake>, shutdown: &Shutdown) -> SteamBridgeEnv {
        SteamBridgeEnv {
            shell: shell.clone(),
            native: None,
            shutdown: shutdown.clone(),
            in_flight: GamesInFlight::default(),
        }
    }

    /// One install of `source` as the list holds it.
    fn install(source: AcfSource) -> SteamInstall {
        let (word, bottle) = match source {
            AcfSource::Native => ("native", None),
            AcfSource::Bottle => ("bottle", None),
            AcfSource::Bridge => ("bridge", Some(format!("GameLibSteamBridge-{APP}"))),
        };
        SteamInstall {
            source,
            install_path: format!("/{word}/steamapps/common/Game"),
            bottle_contents: bottle.as_ref().map(|_| BottleContents::nothing()),
            bottle,
            folder_shared: false,
            steam_asks: source == AcfSource::Native,
        }
    }

    fn installs(sources: &[AcfSource]) -> Vec<SteamInstall> {
        sources.iter().copied().map(install).collect()
    }

    /// The channel's arguments for a box that deletes the bottle it lists.
    fn call(confirmed: &[SteamInstall]) -> [Value; 3] {
        [json!(APP), json!(confirmed), json!(false)]
    }

    const ALL: [AcfSource; 3] = [AcfSource::Native, AcfSource::Bottle, AcfSource::Bridge];

    /// Every fact readable, the game not running, three installs, a clean sweep and a native removal.
    fn readable() -> Fake {
        Fake {
            known: Some(vec![serde_json::from_value(
                json!({ "key": "gog:1", "path": "/Games/One" }),
            )
            .unwrap()]),
            roots: Some(json!({ "steamRoot": "/steam" })),
            protected_roots: Some(vec!["/home/tester".to_string()]),
            sweep: Some(Ok(json!({ "removed": 2, "refused": 0 }))),
            installs: Some(installs(&ALL)),
            running: Some(false),
            native_end: Some(NativeCopyEnd::Removed),
            ..Fake::default()
        }
    }

    /// `fake` asked to remove `confirmed`: the answer and every call, in order.
    async fn removal(fake: Fake, confirmed: &[SteamInstall]) -> (Value, Vec<String>, Arc<Fake>) {
        let fake = Arc::new(fake);
        let answer = remove_all_channel(env(&fake, &Shutdown::new()), &call(confirmed))
            .await
            .expect("an answer");
        let calls = fake.calls();
        (answer, calls, fake)
    }

    /// The reads every removal makes before it decides anything.
    const READS: [&str; 3] = ["roots", "census", "installs"];

    fn after_reads(rest: &[&str]) -> Vec<String> {
        READS.iter().chain(rest).map(|s| s.to_string()).collect()
    }

    fn script(value: &Value) -> Result<Value, String> {
        match value.get("reject").and_then(Value::as_str) {
            Some(message) => Err(message.to_string()),
            None => Ok(value["reply"].clone()),
        }
    }

    fn strings(value: &Value) -> Vec<String> {
        serde_json::from_value(value.clone()).expect("a list of strings")
    }

    #[test]
    fn every_case_of_the_family_is_replayed() {
        let manifest: Value = serde_json::from_str(
            &std::fs::read_to_string(family_dir().join("MANIFEST.json")).expect("the manifest"),
        )
        .expect("manifest json");
        let replayed = cases("size--").len() + cases("route--").len() + cases("removeall--").len();
        assert!(replayed >= FLOOR, "{replayed} cases");
        assert_eq!(manifest["count"], json!(replayed));
    }

    #[tokio::test]
    async fn the_install_size_answers_as_recorded() {
        for (id, case) in cases("size--") {
            let step = &case["steps"][0];
            let fake = Arc::new(Fake {
                appdetails: Some(script(&step["input"]["store"])),
                ..Fake::default()
            });
            let answer = install_size_channel(
                env(&fake, &Shutdown::new()),
                std::slice::from_ref(&step["input"]["appId"]),
            )
            .await;
            assert_eq!(answer, Ok(step["result"].clone()), "{id}");
            // A refused id reaches no store.
            let asked = !step["rust"].as_array().expect("rust").is_empty();
            assert_eq!(!fake.calls().is_empty(), asked, "{id}");
        }
    }

    #[tokio::test]
    async fn the_user_route_writes_and_refuses_as_recorded() {
        for (id, case) in cases("route--") {
            let step = &case["steps"][0];
            let fake = Arc::new(Fake::default());
            if let Some(entry) = case["seed"]["stores"]["steam_metadata"].get(APP) {
                fake.entries
                    .lock()
                    .unwrap()
                    .insert(APP.to_string(), entry.clone());
            }
            let answer = user_route_channel(
                env(&fake, &Shutdown::new()),
                std::slice::from_ref(&step["input"]["args"]),
            )
            .await;
            assert_eq!(answer, Ok(step["result"]["answer"].clone()), "{id}");
            let after = fake.entries.lock().unwrap().get(APP).cloned();
            assert_eq!(
                after.unwrap_or(Value::Null),
                step["result"]["entry"],
                "{id}"
            );
            if step["result"]["answer"]["ok"] == json!(false) {
                assert_eq!(fake.calls(), Vec::<String>::new(), "{id}");
            }
        }
    }

    #[tokio::test]
    async fn the_sweep_answers_and_sends_what_was_recorded() {
        for (id, case) in cases("removeall--") {
            let step = &case["steps"][0];
            let facts = &step["input"]["facts"];
            let removal = &facts["removal"];
            // A string is the reader that threw in the recording: here, the census that could not be read.
            let known: Option<Vec<Known>> = removal
                .get("knownInstalls")
                .filter(|known| !known.is_null())
                .map(|known| serde_json::from_value(known.clone()).expect("known installs"));
            let census_read = known.is_some();
            // The recordings are of a title with a bottle and a bridge install.
            let confirmed = installs(&[AcfSource::Bottle, AcfSource::Bridge]);
            let fake = Arc::new(Fake {
                known,
                roots: Some(facts["roots"].clone()).filter(Value::is_object),
                authoritative: facts["bridgeAuthoritative"] == json!(true),
                protected_roots: removal.get("protectedRoots").map(strings),
                protected_names: removal
                    .get("protectedNames")
                    .map(strings)
                    .unwrap_or_default(),
                sweep: Some(script(&step["input"]["sweep"])),
                installs: Some(confirmed.clone()),
                running: Some(false),
                ..Fake::default()
            });
            let answer = remove_all_channel(
                env(&fake, &Shutdown::new()),
                &[
                    step["input"]["appName"].clone(),
                    json!(confirmed),
                    json!(false),
                ],
            )
            .await;
            let swept = fake.swept.lock().unwrap().clone();
            let recorded = step["rust"].as_array().expect("rust");
            if !census_read && !recorded.is_empty() {
                // The one recorded difference: the TypeScript sent `knownInstalls: null`; Rust refuses the sweep.
                assert_eq!(
                    recorded[0]["args"][0]["removal"]["knownInstalls"],
                    Value::Null
                );
                assert_eq!(answer, Ok(tally(0, 0, Some(SWEEP_FAILED))), "{id}");
                assert!(swept.is_empty(), "{id}: nothing may be removed");
                continue;
            }
            assert_eq!(answer, Ok(step["result"].clone()), "{id}");
            // The recorded arguments, plus the two members the sweep gained.
            let sent: Vec<Value> = recorded
                .iter()
                .map(|call| {
                    let mut args = call["args"][0].clone();
                    args["copies"] = json!([
                        { "source": "bottle", "installPath": confirmed[0].install_path, "bottleContents": null },
                        { "source": "bridge", "installPath": confirmed[1].install_path,
                          "bottleContents": { "found": [], "complete": true } },
                    ]);
                    args["nativeFollows"] = json!(false);
                    args
                })
                .collect();
            assert_eq!(swept, sent, "{id}");
        }
    }

    /// The census, the roots, the protected folders and the list are each needed: without any one of them nothing is
    /// removed.
    #[tokio::test]
    async fn a_missing_fact_refuses_the_whole_sweep() {
        for missing in ["census", "roots", "protected", "installs"] {
            let mut fake = readable();
            match missing {
                "census" => fake.known = None,
                "roots" => fake.roots = None,
                "protected" => fake.protected_roots = None,
                _ => fake.installs = None,
            }
            let (answer, calls, fake) = removal(fake, &installs(&ALL)).await;
            assert_eq!(answer, tally(0, 0, Some(SWEEP_FAILED)), "{missing}");
            assert!(fake.swept.lock().unwrap().is_empty(), "{missing}");
            for effect in ["running", "native", "settle", "forget"] {
                assert!(!calls.iter().any(|c| c == effect), "{missing}: {effect}");
            }
        }
    }

    #[tokio::test]
    async fn a_running_game_or_a_check_that_cannot_tell_removes_nothing() {
        for (running, word, kind) in [
            (Some(true), GAME_RUNNING, "uninstall-refused-running"),
            (None, CHECK_FAILED, "uninstall-check-failed"),
        ] {
            let fake = Fake {
                running,
                ..readable()
            };
            let (answer, calls, _) = removal(fake, &installs(&ALL)).await;
            assert_eq!(answer, tally(0, 0, Some(word)));
            let notice = format!("notice {APP} {kind}");
            assert_eq!(calls, after_reads(&["running", &notice]), "{word}");
        }
    }

    /// The check looks under every install the game has now, also one that was not listed.
    #[tokio::test]
    async fn the_running_check_gets_every_install_the_game_has() {
        let (_, _, fake) = removal(readable(), &installs(&[AcfSource::Bridge])).await;
        let every: Vec<String> = installs(&ALL).into_iter().map(|i| i.install_path).collect();
        assert_eq!(*fake.checked.lock().unwrap(), [every]);
    }

    #[tokio::test]
    async fn three_installs_are_swept_then_the_native_one_then_settled() {
        let (answer, calls, fake) = removal(readable(), &installs(&ALL)).await;
        assert_eq!(answer, tally(3, 0, None));
        assert_eq!(
            calls,
            after_reads(&["running", "sweep", "native", "forget", "settle"])
        );
        let swept = fake.swept.lock().unwrap().clone();
        assert_eq!(swept.len(), 1);
        assert_eq!(swept[0]["nativeFollows"], json!(true));
        let sources: Vec<&Value> = swept[0]["copies"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| &c["source"])
            .collect();
        assert_eq!(sources, [&json!("bottle"), &json!("bridge")]);
    }

    #[tokio::test]
    async fn without_a_native_install_there_is_no_native_call_and_alone_no_sweep() {
        let fake = readable();
        let (_, calls, fake) =
            removal(fake, &installs(&[AcfSource::Bottle, AcfSource::Bridge])).await;
        assert_eq!(
            calls,
            after_reads(&["running", "sweep", "forget", "settle"])
        );
        assert_eq!(fake.swept.lock().unwrap()[0]["nativeFollows"], json!(false));

        let (answer, calls, _) = removal(readable(), &installs(&[AcfSource::Native])).await;
        assert_eq!(answer, tally(1, 0, None));
        assert_eq!(calls, after_reads(&["running", "native", "settle"]));
    }

    #[tokio::test]
    async fn an_entry_that_changed_is_refused_and_neither_leg_gets_it() {
        for changed in ["path", "bottle", "shared", "asks"] {
            let mut now = installs(&ALL);
            let at = if changed == "asks" { 0 } else { 2 };
            match changed {
                "path" => now[at].install_path.push_str(" moved"),
                "bottle" => now[at].bottle = None,
                "shared" => now[at].folder_shared = true,
                _ => now[at].steam_asks = false,
            }
            let fake = Fake {
                installs: Some(now),
                sweep: Some(Ok(json!({ "removed": 1, "refused": 0 }))),
                ..readable()
            };
            let (answer, calls, fake) = removal(fake, &installs(&ALL)).await;
            let swept = fake.swept.lock().unwrap().clone();
            let sent = swept[0]["copies"].as_array().unwrap().len();
            if changed == "asks" {
                assert_eq!(answer, tally(1, 1, None), "{changed}");
                assert!(!calls.iter().any(|c| c == "native"), "{changed}");
                assert_eq!(sent, 2, "{changed}");
            } else {
                assert_eq!(answer, tally(2, 1, None), "{changed}");
                assert_eq!(sent, 1, "{changed}");
                assert_eq!(swept[0]["copies"][0]["source"], "bottle", "{changed}");
            }
        }
    }

    #[tokio::test]
    async fn a_gone_entry_counts_neither_way_and_a_new_one_is_in_no_leg() {
        // The bridge install went and nothing else was confirmed: no running check, nothing called.
        let fake = Fake {
            installs: Some(installs(&[AcfSource::Native, AcfSource::Bottle])),
            absent: vec![AcfSource::Bridge],
            ..readable()
        };
        let (answer, calls, _) = removal(fake, &installs(&[AcfSource::Bridge])).await;
        assert_eq!(answer, tally(0, 0, None));
        assert_eq!(calls, after_reads(&[]));

        // Confirmed: native alone. The bottle and bridge installs appeared since.
        let (answer, calls, fake) = removal(readable(), &installs(&[AcfSource::Native])).await;
        assert_eq!(answer, tally(1, 0, None));
        assert!(fake.swept.lock().unwrap().is_empty(), "{calls:?}");
    }

    /// An install that is missing from the list but whose manifest does not read absent may be updating or
    /// unreadable. Nothing at all is removed then, so no closing observation clears the entry over it.
    #[tokio::test]
    async fn a_confirmed_install_that_cannot_be_read_removes_nothing() {
        for unclear in ALL {
            let left: Vec<AcfSource> = ALL.into_iter().filter(|s| *s != unclear).collect();
            let fake = Fake {
                installs: Some(installs(&left)),
                ..readable()
            };
            let (answer, calls, _) = removal(fake, &installs(&ALL)).await;
            assert_eq!(answer, tally(0, 3, None), "{unclear:?}");
            assert_eq!(calls, after_reads(&[]), "{unclear:?}");
        }
        // One gone and one unclear: the gone one is not counted.
        let fake = Fake {
            installs: Some(installs(&[AcfSource::Bridge])),
            absent: vec![AcfSource::Bottle],
            ..readable()
        };
        let (answer, calls, _) = removal(fake, &installs(&ALL)).await;
        assert_eq!(answer, tally(0, 2, None));
        assert_eq!(calls, after_reads(&[]));
    }

    /// A confirmed folder that is now somewhere else is looked under for processes too.
    #[tokio::test]
    async fn the_running_check_also_gets_the_confirmed_folders_that_are_not_gone() {
        let mut now = installs(&ALL);
        now[2].install_path = "/bridge/steamapps/common/Moved".to_string();
        let fake = Fake {
            installs: Some(now.clone()),
            sweep: Some(Ok(json!({ "removed": 1, "refused": 0 }))),
            ..readable()
        };
        let (_, _, fake) = removal(fake, &installs(&ALL)).await;
        let mut every: Vec<String> = now.into_iter().map(|i| i.install_path).collect();
        every.push(install(AcfSource::Bridge).install_path);
        assert_eq!(*fake.checked.lock().unwrap(), [every]);
    }

    #[tokio::test]
    async fn the_native_removal_is_told_the_confirmed_path() {
        let (_, _, fake) = removal(readable(), &installs(&ALL)).await;
        assert_eq!(
            *fake.expected.lock().unwrap(),
            [install(AcfSource::Native).install_path]
        );
    }

    /// The box promised that the bottle goes. When it stays, a notice says so after everything else, and the answer
    /// marks it. The install's files went, so the forced-Windows flag goes too.
    #[tokio::test]
    async fn a_bottle_that_was_left_is_said_and_drops_the_forced_windows_flag() {
        let bottle = format!("bottle left {APP} GameLibSteamBridge-{APP}");
        for (confirmed, legs) in [
            (
                installs(&ALL),
                vec!["running", "sweep", "native", "forget", "settle"],
            ),
            (
                installs(&[AcfSource::Bridge]),
                vec!["running", "sweep", "forget", "settle"],
            ),
        ] {
            let fake = Fake {
                sweep: Some(Ok(
                    json!({ "removed": 0, "refused": 1, "bottleLeft": true }),
                )),
                ..readable()
            };
            let (answer, calls, _) = removal(fake, &confirmed).await;
            assert_eq!(answer["bottleLeft"], json!(true), "{answer}");
            assert_eq!(answer["refused"], json!(1), "{answer}");
            let mut want = after_reads(&legs);
            want.push(bottle.clone());
            assert_eq!(calls, want);
        }
        // Anything but `true` is no bottle left.
        let fake = Fake {
            sweep: Some(Ok(
                json!({ "removed": 0, "refused": 1, "bottleLeft": "yes" }),
            )),
            ..readable()
        };
        let (answer, calls, _) = removal(fake, &installs(&ALL)).await;
        assert!(answer.get("bottleLeft").is_none(), "{answer}");
        assert!(!calls.iter().any(|c| c.starts_with("bottle left")));
    }

    #[test]
    fn a_manifest_reads_absent_only_when_every_folder_that_could_hold_it_says_so() {
        let home = gamelib_testutil::FakeHome::new("remove-all-absent-");
        let steam = home.root().join("Steam");
        let library = home.root().join("Library");
        let bottle = home.root().join("Bottle/steamapps");
        for dir in [
            steam.join("steamapps"),
            library.join("steamapps"),
            bottle.clone(),
        ] {
            std::fs::create_dir_all(dir).expect("a steamapps folder");
        }
        std::fs::write(
            steam.join("steamapps/libraryfolders.vdf"),
            format!(
                "\"libraryfolders\"\n{{\n \"1\"\n {{\n  \"path\"  \"{}\"\n }}\n}}\n",
                library.display()
            ),
        )
        .expect("the library list");
        let roots = json!({
            "steamRoot": steam.to_string_lossy(),
            "bottleSteamappsRoot": bottle.to_string_lossy(),
            "bridgeSteamappsRoot": home.root().join("Gone/steamapps").to_string_lossy(),
        });
        for source in ALL {
            assert!(manifest_absent(&roots, APP, source), "{source:?}");
        }
        // A manifest that does not parse reads `absent`, but it is a file that is there.
        for (dir, source) in [
            (&library.join("steamapps"), AcfSource::Native),
            (&bottle, AcfSource::Bottle),
        ] {
            let manifest = dir.join(format!("appmanifest_{APP}.acf"));
            std::fs::write(&manifest, "not a manifest").expect("a manifest");
            assert!(!manifest_absent(&roots, APP, source), "{source:?}");
            std::fs::remove_file(&manifest).expect("removed");
        }
        // A library that is not there (an unplugged drive) cannot say that the native install is gone.
        std::fs::remove_dir_all(&library).expect("the drive goes");
        assert!(!manifest_absent(&roots, APP, AcfSource::Native));
        assert!(!manifest_absent(&json!({}), APP, AcfSource::Bottle));
    }

    #[tokio::test]
    async fn a_sweep_that_fails_leaves_the_native_install() {
        for reply in [
            Ok(json!({ "removed": 1, "refused": 0, "error": "sweep failed" })),
            Ok(json!({ "removed": 0, "refused": 0, "error": "invalid appId" })),
            Ok(json!({ "removed": 1 })),
            Ok(Value::Null),
            Err("steambridge_uninstall:busy".to_string()),
        ] {
            let fake = Fake {
                sweep: Some(reply.clone()),
                ..readable()
            };
            let (answer, calls, _) = removal(fake, &installs(&ALL)).await;
            assert!(answer["error"].is_string(), "{reply:?}: {answer}");
            assert!(!calls.iter().any(|c| c == "native"), "{reply:?}");
            assert_eq!(
                calls.last().map(String::as_str),
                Some("settle"),
                "{reply:?}"
            );
        }
    }

    #[tokio::test]
    async fn the_native_end_decides_the_answer() {
        for (end, want) in [
            (
                NativeCopyEnd::HandedToSteam,
                json!({ "removed": 2, "refused": 0, "handedToSteam": true }),
            ),
            (
                NativeCopyEnd::Refused,
                json!({ "removed": 2, "refused": 1 }),
            ),
        ] {
            let fake = Fake {
                native_end: Some(end),
                ..readable()
            };
            let (answer, calls, _) = removal(fake, &installs(&ALL)).await;
            assert_eq!(answer, want, "{end:?}");
            assert_eq!(calls.last().map(String::as_str), Some("settle"));
        }
    }

    /// The flag is forgotten only when the sweep removed something.
    #[tokio::test]
    async fn a_sweep_that_removed_nothing_keeps_the_forced_windows_flag() {
        let fake = Fake {
            sweep: Some(Ok(json!({ "removed": 0, "refused": 2 }))),
            ..readable()
        };
        let (_, calls, _) = removal(fake, &installs(&ALL)).await;
        assert!(!calls.iter().any(|c| c == "forget"), "{calls:?}");
        assert_eq!(calls.last().map(String::as_str), Some("settle"));
    }

    #[tokio::test]
    async fn a_held_game_answers_busy_and_the_claim_is_free_after_every_answer() {
        let fake = Arc::new(readable());
        let shutdown = Shutdown::new();
        let held = GamesInFlight::default();
        let env_over = || SteamBridgeEnv {
            in_flight: held.clone(),
            ..env(&fake, &shutdown)
        };
        let claim = held.claim(Runner::Steam, APP).expect("a free game");
        assert_eq!(
            remove_all_channel(env_over(), &call(&installs(&ALL))).await,
            Ok(tally(0, 0, Some(BUSY)))
        );
        assert_eq!(
            fake.calls(),
            [format!("notice {APP} uninstall-refused-installing")]
        );
        drop(claim);

        for _ in 0..2 {
            let answer = remove_all_channel(env_over(), &call(&installs(&ALL))).await;
            assert_eq!(answer, Ok(tally(3, 0, None)));
            assert!(!held.is_held(Runner::Steam, APP));
        }
    }

    /// A report naming `found` under `drive_c`.
    fn report(found: &[&str]) -> BottleContents {
        BottleContents {
            found: found.iter().map(|name| format!("drive_c/{name}")).collect(),
            complete: true,
        }
    }

    /// Removes the three installs where the bridge bottle holds `now` and the box showed `shown`.
    async fn removal_over(now: &[&str], shown: &[&str], keep_bottle: bool) -> (Value, Vec<Value>) {
        let mut listed = installs(&ALL);
        listed[2].bottle_contents = Some(report(now));
        let mut confirmed = installs(&ALL);
        confirmed[2].bottle_contents = Some(report(shown));
        let fake = Arc::new(Fake {
            installs: Some(listed),
            ..readable()
        });
        let args = [json!(APP), json!(confirmed), json!(keep_bottle)];
        let answer = remove_all_channel(env(&fake, &Shutdown::new()), &args)
            .await
            .expect("an answer");
        let swept = fake.swept.lock().unwrap().clone();
        let sent = swept
            .iter()
            .flat_map(|args| args["copies"].as_array().cloned().unwrap_or_default())
            .collect();
        (answer, sent)
    }

    fn sources(sent: &[Value]) -> Vec<&str> {
        sent.iter().filter_map(|c| c["source"].as_str()).collect()
    }

    /// quick 261231-cdj: a bridge bottle that holds more than the box showed is not sent to the sweep; one that
    /// holds as much or less is, with the report the box showed.
    #[tokio::test]
    async fn a_bridge_bottle_that_holds_more_than_was_shown_is_not_sent_to_the_sweep() {
        let (answer, sent) = removal_over(&["A", "B"], &["A"], false).await;
        assert_eq!(sources(&sent), ["bottle"]);
        assert_eq!(answer["refused"], json!(1));
        for now in [&["A"][..], &[][..]] {
            let (answer, sent) = removal_over(now, &["A"], false).await;
            assert_eq!(sources(&sent), ["bottle", "bridge"], "{now:?}");
            assert_eq!(sent[1]["bottleContents"], json!(report(&["A"])), "{now:?}");
            assert_eq!(answer["refused"], json!(0), "{now:?}");
        }
    }

    /// WR-04: a bottle the sweep kept for what it holds is not said to have failed to delete.
    #[tokio::test]
    async fn a_bottle_kept_for_what_it_holds_gets_its_own_notice() {
        let fake = Fake {
            sweep: Some(Ok(json!({
                "removed": 0, "refused": 1, "bottleLeft": true, "bottleChanged": true
            }))),
            ..readable()
        };
        let (answer, calls, _) = removal(fake, &installs(&ALL)).await;
        assert_eq!(answer["bottleLeft"], json!(true), "{answer}");
        let bottle = format!("{APP} GameLibSteamBridge-{APP}");
        assert!(
            calls.contains(&format!("bottle changed {bottle}")),
            "{calls:?}"
        );
        assert!(
            !calls.contains(&format!("bottle left {bottle}")),
            "{calls:?}"
        );
    }

    /// IN-03: a bridge install left for what its bottle holds says so, whether the shell or the sweep saw it,
    /// and says it after the other legs, so that no notice of theirs takes its place.
    #[tokio::test]
    async fn a_refusal_over_bottle_contents_gets_the_uninstall_notice() {
        let notice = format!("notice {APP} uninstall-refused-bottle-contents");
        let swept = Fake {
            sweep: Some(Ok(json!({
                "removed": 0, "refused": 1, "contentsChanged": true
            }))),
            ..readable()
        };
        let (_, calls, _) = removal(swept, &installs(&ALL)).await;
        assert_eq!(calls.last(), Some(&notice), "{calls:?}");

        for confirmed_sources in [&ALL[..], &[AcfSource::Bridge][..]] {
            let mut listed = installs(&ALL);
            listed[2].bottle_contents = Some(report(&["A"]));
            let confirmed = installs(confirmed_sources);
            let fake = Fake {
                installs: Some(listed),
                ..readable()
            };
            let (answer, calls, _) = removal(fake, &confirmed).await;
            assert_eq!(answer["refused"], json!(1), "{answer}");
            assert_eq!(calls.last(), Some(&notice), "{calls:?}");
        }
    }

    /// With the bottle kept nothing of it can be lost, so what it holds does not matter and no report is sent.
    #[tokio::test]
    async fn a_kept_bottle_is_sent_with_no_report_whatever_it_holds() {
        let (answer, sent) = removal_over(&["A", "B"], &[], true).await;
        assert_eq!(sources(&sent), ["bottle", "bridge"]);
        assert_eq!(sent[1]["bottleContents"], Value::Null);
        assert_eq!(answer["refused"], json!(0));
        assert_eq!(answer.get("bottleLeft"), None);
    }

    /// The boundary the sidecar's schemas held: exactly one argument, and no unknown member in the route object.
    #[tokio::test]
    async fn a_wrong_argument_count_and_unknown_members_are_refused_unread() {
        let fake = Arc::new(Fake::default());
        let shutdown = Shutdown::new();
        for args in [Vec::new(), vec![json!(APP), json!(APP)]] {
            for refused in [
                install_size_channel(env(&fake, &shutdown), &args).await,
                user_route_channel(env(&fake, &shutdown), &args).await,
                remove_all_channel(env(&fake, &shutdown), &args).await,
            ] {
                let error = refused.expect_err("a wrong argument count");
                assert!(
                    error.starts_with(crate::ipc_contract::IPC_INVALID_ARGS_MARKER),
                    "{error}"
                );
            }
        }
        // `steamRemoveAllCopies` takes exactly three: a list of one to three installs with no source twice, and
        // whether the bottle stays. A report needs a bottle and stays within its bounds.
        let listed = json!(installs(&ALL));
        let mut four = installs(&ALL);
        four.push(install(AcfSource::Bridge));
        let mut widened = listed.clone();
        widened[0]["force"] = json!(true);
        let mut unknown_source = listed.clone();
        unknown_source[0]["source"] = json!("shared");
        let mut report_without_bottle = listed.clone();
        report_without_bottle[0]["bottleContents"] = json!({ "found": [], "complete": true });
        let mut report_too_long = listed.clone();
        report_too_long[2]["bottleContents"]["found"] = json!(vec!["drive_c/A"; 51]);
        let mut report_widened = listed.clone();
        report_widened[2]["bottleContents"]["path"] = json!("/x");
        let keep = || json!(false);
        for args in [
            vec![json!(APP)],
            vec![json!(APP), listed.clone()],
            vec![json!(APP), listed.clone(), json!("no")],
            vec![json!(APP), listed.clone(), Value::Null],
            vec![json!(APP), listed.clone(), keep(), keep()],
            vec![json!(APP), json!([]), keep()],
            vec![json!(APP), json!(four), keep()],
            vec![
                json!(APP),
                json!(installs(&[AcfSource::Bridge, AcfSource::Bridge])),
                keep(),
            ],
            vec![json!(APP), widened, keep()],
            vec![json!(APP), unknown_source, keep()],
            vec![json!(APP), json!({ "source": "native" }), keep()],
            vec![json!(APP), report_without_bottle, keep()],
            vec![json!(APP), report_too_long, keep()],
            vec![json!(APP), report_widened, keep()],
        ] {
            let error = remove_all_channel(env(&fake, &shutdown), &args)
                .await
                .expect_err("invalid arguments");
            assert!(
                error.starts_with(crate::ipc_contract::IPC_INVALID_ARGS_MARKER),
                "{args:?}: {error}"
            );
        }
        for name in [json!("../730"), json!(730)] {
            assert_eq!(
                remove_all_channel(env(&fake, &shutdown), &[name, listed.clone(), keep()]).await,
                Ok(tally(0, 0, Some(INVALID_APP_ID)))
            );
        }
        let extra = [json!({ "appId": APP, "userRoute": "bridge", "path": "/x" })];
        assert_eq!(
            user_route_channel(env(&fake, &shutdown), &extra).await,
            Ok(json!({ "ok": false, "error": "invalid-payload" }))
        );
        assert_eq!(fake.calls(), Vec::<String>::new());
    }

    #[tokio::test]
    async fn nothing_starts_once_exit_has_begun() {
        let fake = Arc::new(Fake::default());
        let shutdown = Shutdown::new();
        shutdown.token().cancel();
        assert_eq!(
            remove_all_channel(env(&fake, &shutdown), &call(&installs(&ALL))).await,
            Err("steamRemoveAllCopies:shutting-down".to_string())
        );
        assert_eq!(fake.calls(), Vec::<String>::new());
    }
}
