//! The remove-all-copies sweep (96.3-12, STM-04): the Rust twin of `removeAllSteamInstallCopies`
//! (`uninstallBottle.ts`) over `removeSteamInstallCopy` (`acfState.ts`), the one action that removes every install
//! copy a Steam title has (the native Steam folder, the shared GameLibSteam bottle and the title's own per-game
//! bridge bottle).
//!
//! The flow, in the TypeScript order:
//!
//! 1. a non-numeric `appName` answers `{ removed: 0, refused: 0, error: 'invalid appId' }` and calls nothing;
//! 2. the copies are enumerated (`steampoll_acf_enumerate_copies`); an enumeration that fails reads as no copies;
//! 3. each copy, in the order enumerated, is removed on its own and never stops the others:
//!    - a copy whose source root the caller could not resolve (a `bottle` or `bridge` copy with a `null` root) is
//!      refused with no call at all (the TypeScript threw there and the sweep counted it refused);
//!    - the safety pre-check: the copy's state is read (`steampoll_acf_read_state`) and, for an installed copy, the
//!      install root is placed as `<steamapps>/common/<one folder>` and asked of `safety_check_removal` over the
//!      caller's known installs, protected roots and this game's own key. A copy that cannot be placed or that the
//!      check does not clear is refused before anything is removed;
//!    - the removal (`steampoll_acf_remove_copy`, which owns the deletion and its own guards): `removed` counts
//!      removed, `absent` counts neither, `refused` or an unreachable op counts refused;
//!    - for a removed `bridge` copy that names this app's own per-game bottle, that bottle is removed through the
//!      engine's guarded op (`engine_bottle_remove_bridge`, the removal facts only, never a bottle name). A bottle
//!      the engine refuses or fails is left in place with one warning and the copy still counts removed. A bottle
//!      name that is not `GameLibSteamBridge-<appId>` is never addressed (the shared bottle cannot be reached);
//! 4. one owner observe at the end (`steamlib_uninstall_observe`, source `native`), so the library entry reconciles
//!    once. An observe that fails answers the counts so far with `error: 'sweep failed'`.
//!
//! The facts only the TypeScript holds (the poll roots, other stores' known installs, the protected roots and
//! names, whether the bridge decides the install state) arrive as the op's arguments, decoded strictly. Rust never
//! reads another store's installs; a `null` known-installs list stays unknown and the safety check refuses on it.
//!
//! Two deliberate differences from the TypeScript, both on the safe side: a removal reply that is not
//! `removed`, `absent` or `refused` counts the copy refused rather than removed, and a sweep takes the app's
//! uninstall flight, so it never runs beside a bridge uninstall of the same app (the second answers
//! `steambridge_uninstall:busy`).
//!
//! Secret hygiene (T-28-04): one log line per outcome, naming the app id (digits only) and a word. Nothing here
//! logs an argument, a path or a record.

use serde::Deserialize;
use serde_json::{json, Value};

use gamelib_steaminstall::bridge_facts::bridge_bottle_name_for;
use gamelib_steaminstall::delete::{copy_install_root, is_numeric_app_id};

use crate::flight::{single_flight, FlightKind};
use crate::install::flow::{log_word, removal_request, REMOVE_BRIDGE_OP};
use crate::install::{self, InstallCtx, RemovalFacts};
use crate::ops::{utf16_len, ID_MAX, NOT_READY, SHUTTING_DOWN};
use crate::ports::BridgeCtx;

use super::uninstall::ObserveFacts;
use super::MaintenanceCtx;

/// `steambridge_remove_all_copies`'s channel name.
pub const REMOVE_ALL_COPIES_OP: &str = "steambridge_remove_all_copies";

/// The `error` word of a sweep whose closing observe failed (the TypeScript's own).
pub const SWEEP_FAILED: &str = "sweep failed";

/// The `error` word of an `appName` that is not a numeric app id (the TypeScript's own).
pub const INVALID_APP_ID: &str = "invalid appId";

/// The owner's observation source of the closing observe.
const OBSERVE_SOURCE: &str = "native";

/// The three sources a copy can be in (`AcfSource`).
const SOURCE_NATIVE: &str = "native";
const SOURCE_BOTTLE: &str = "bottle";
const SOURCE_BRIDGE: &str = "bridge";

/// `steambridge_remove_all_copies`'s one argument object. The bottle is not an argument: the engine derives the
/// per-game bottle from the app id. `removal` is the guard facts the safety pre-check and the engine removal both
/// read; `observe` holds the poll roots every copy's ops use and the closing observe's `bridgeAuthoritative`.
///
/// The `Debug` derive is deliberately absent (T-28-04): the facts hold paths.
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RemoveAllCopiesArgs {
    pub app_name: String,
    /// The removal's guard facts, as the bridge uninstall takes them.
    pub removal: RemovalFacts,
    /// The poll roots (`steamRoot` and the two optional steamapps roots) and `bridgeAuthoritative`.
    pub observe: ObserveFacts,
}

impl RemoveAllCopiesArgs {
    /// The app name within [`ID_MAX`] (UTF-16 code units, as zod counts), the removal facts within their bounds and
    /// the roots an object.
    pub fn within_bounds(&self) -> bool {
        utf16_len(&self.app_name) <= ID_MAX
            && self.removal.within_bounds()
            && self.observe.roots.is_object()
    }
}

/// `steambridge_remove_all_copies` over the installed install and maintenance contexts (`NOT_READY` while either is
/// missing, before the shell's boot).
pub fn remove_all_copies_op(
    _bridge: &BridgeCtx,
    args: &RemoveAllCopiesArgs,
) -> Result<Value, String> {
    let ictx = install::current().ok_or_else(|| NOT_READY.to_string())?;
    let mctx = super::current().ok_or_else(|| NOT_READY.to_string())?;
    remove_all_copies(&ictx, &mctx, args)
}

/// The sweep over explicit contexts (a test's own).
pub fn remove_all_copies(
    ictx: &InstallCtx,
    mctx: &MaintenanceCtx,
    args: &RemoveAllCopiesArgs,
) -> Result<Value, String> {
    if !args.within_bounds() {
        return Err(format!("{REMOVE_ALL_COPIES_OP}:bad-args"));
    }
    if ictx.shutdown.token().is_cancelled() {
        return Err(SHUTTING_DOWN.to_string());
    }
    if !is_numeric_app_id(&args.app_name) {
        log::warn!("{REMOVE_ALL_COPIES_OP}: rejected a non-numeric appName");
        return Ok(tally(0, 0, Some(INVALID_APP_ID)));
    }
    single_flight(FlightKind::Uninstall, &args.app_name, || {
        Ok(sweep(ictx, mctx, args))
    })
}

/// `{ removed, refused, error? }`.
fn tally(removed: u32, refused: u32, error: Option<&str>) -> Value {
    let mut out = json!({ "removed": removed, "refused": refused });
    if let Some(error) = error {
        out["error"] = json!(error);
    }
    out
}

/// What one copy's removal came to.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Removed,
    Absent,
    Refused,
}

/// The sweep, once the flight is led. Never fails: a failure is a count or the `sweep failed` word.
fn sweep(ictx: &InstallCtx, mctx: &MaintenanceCtx, args: &RemoveAllCopiesArgs) -> Value {
    let app = args.app_name.as_str();
    let (mut removed, mut refused) = (0u32, 0u32);
    for source in enumerate_sources(ictx, args) {
        match remove_copy(ictx, mctx, args, &source) {
            Outcome::Removed => removed += 1,
            Outcome::Refused => refused += 1,
            Outcome::Absent => {}
        }
    }
    match mctx.library.uninstall_observe(
        app,
        OBSERVE_SOURCE,
        &args.observe.roots,
        args.observe.bridge_authoritative,
    ) {
        Ok(()) => {
            log::info!("{REMOVE_ALL_COPIES_OP}: {app} swept, removed {removed}, refused {refused}");
            tally(removed, refused, None)
        }
        Err(_) => {
            log::warn!("{REMOVE_ALL_COPIES_OP}: the observation failed for {app}");
            tally(removed, refused, Some(SWEEP_FAILED))
        }
    }
}

/// The `{ roots, appId }` of the enumeration.
fn enumerate_args(args: &RemoveAllCopiesArgs) -> Value {
    json!({ "roots": args.observe.roots, "appId": args.app_name })
}

/// The `{ roots, appId, source }` of the per-copy ops.
fn copy_args(args: &RemoveAllCopiesArgs, source: &str) -> Value {
    json!({ "roots": args.observe.roots, "appId": args.app_name, "source": source })
}

/// The source of every copy the app has, in the order enumerated. A failed or unreadable enumeration reads as no
/// copies (`enumerateSteamInstallCopies` caught its own rejection).
fn enumerate_sources(ictx: &InstallCtx, args: &RemoveAllCopiesArgs) -> Vec<String> {
    let reply = match ictx
        .poll
        .op("steampoll_acf_enumerate_copies", enumerate_args(args))
    {
        Ok(reply) => reply,
        Err(_) => {
            log::warn!(
                "{REMOVE_ALL_COPIES_OP}: the copies of {} could not be enumerated",
                args.app_name
            );
            return Vec::new();
        }
    };
    reply
        .as_array()
        .map(|copies| {
            copies
                .iter()
                .filter_map(|c| c.get("source").and_then(Value::as_str).map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// Whether the caller resolved the steamapps root `source` reads from. A `native` copy always has its root; a
/// `bottle` or `bridge` copy whose root is `null` or absent is one the TypeScript threw on (`getBottleSteamappsRoot`,
/// `getBridgeBottleSteamappsRoot`). An unknown source word has no root at all.
fn root_resolved(args: &RemoveAllCopiesArgs, source: &str) -> bool {
    let named = |member: &str| {
        args.observe
            .roots
            .get(member)
            .and_then(Value::as_str)
            .is_some_and(|root| !root.is_empty())
    };
    match source {
        SOURCE_NATIVE => true,
        SOURCE_BOTTLE => named("bottleSteamappsRoot"),
        SOURCE_BRIDGE => named("bridgeSteamappsRoot"),
        _ => false,
    }
}

/// `removeSteamInstallCopy` for one source: the safety pre-check, the removal, and for a bridge copy the per-game
/// bottle.
fn remove_copy(
    ictx: &InstallCtx,
    mctx: &MaintenanceCtx,
    args: &RemoveAllCopiesArgs,
    source: &str,
) -> Outcome {
    let app = args.app_name.as_str();
    if !root_resolved(args, source) {
        log::warn!("{REMOVE_ALL_COPIES_OP}: {app} has no root for the {source} copy, refused");
        return Outcome::Refused;
    }
    if let Some(reason) = refuse_unsafe_copy(ictx, mctx, args, source) {
        log::warn!("{REMOVE_ALL_COPIES_OP}: {app} {source} copy refused ({reason})");
        return Outcome::Refused;
    }
    let Ok(reply) = ictx
        .poll
        .op("steampoll_acf_remove_copy", copy_args(args, source))
    else {
        log::warn!(
            "{REMOVE_ALL_COPIES_OP}: {app} {source} copy could not reach the remover, refused"
        );
        return Outcome::Refused;
    };
    match reply.get("status").and_then(Value::as_str) {
        Some("absent") => return Outcome::Absent,
        Some("refused") => {
            log::warn!(
                "{REMOVE_ALL_COPIES_OP}: {app} {source} copy refused by the remover ({})",
                log_word(&reply, "reason")
            );
            return Outcome::Refused;
        }
        Some("removed") => {}
        _ => {
            log::warn!(
                "{REMOVE_ALL_COPIES_OP}: {app} {source} copy answered nothing readable, refused"
            );
            return Outcome::Refused;
        }
    }
    log::info!("{REMOVE_ALL_COPIES_OP}: {app} {source} copy removed");
    let manifest_only = reply.get("manifestOnly") == Some(&json!(true));
    let Some(bottle) = reply
        .get("bridgeBottle")
        .and_then(Value::as_str)
        .filter(|_| !manifest_only)
    else {
        return Outcome::Removed;
    };
    // The caller-side bottle step: the remover returns only the per-game candidate. A name that is not this app's
    // own `GameLibSteamBridge-<appId>` is never removed.
    if bridge_bottle_name_for(app).as_deref() == Some(bottle) {
        remove_bridge_bottle(ictx, args);
    }
    Outcome::Removed
}

/// `refuseUnsafeCopy`: `Some(reason)` when the copy must not be removed. A copy that is absent, mid-download or
/// unreadable is left to the remover to report; an installed copy this cannot place is refused
/// `canonicalize-failed`.
fn refuse_unsafe_copy(
    ictx: &InstallCtx,
    mctx: &MaintenanceCtx,
    args: &RemoveAllCopiesArgs,
    source: &str,
) -> Option<String> {
    let acf = match ictx
        .poll
        .op("steampoll_acf_read_state", copy_args(args, source))
    {
        Ok(acf) => acf,
        Err(_) => {
            log::warn!(
                "{REMOVE_ALL_COPIES_OP}: the {source} manifests of {} could not be read, state unknown",
                args.app_name
            );
            return None;
        }
    };
    if acf.get("state").and_then(Value::as_str) != Some("installed") {
        return None;
    }
    let install_path = acf
        .get("installPath")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let Some((root, common_root)) = copy_install_root(install_path) else {
        return Some("canonicalize-failed".to_string());
    };
    let request = safety_request(ictx, args, &root, &common_root);
    check_removal(mctx, request).err()
}

/// The protected roots of a request: the caller's list, then any of `<home>`, `Desktop`, `Documents`, `Downloads`
/// and `Applications` it lacks (`protectedRootsFor`'s home-derived floor), de-duplicated.
fn protected_roots(ictx: &InstallCtx, given: &[String]) -> Vec<String> {
    let home = ictx.user_home.to_string_lossy().into_owned();
    let floor = std::iter::once(home).chain(
        ["Desktop", "Documents", "Downloads", "Applications"]
            .iter()
            .map(|name| ictx.user_home.join(name).to_string_lossy().into_owned()),
    );
    let mut roots: Vec<String> = Vec::new();
    for root in given.iter().cloned().chain(floor) {
        if !root.is_empty() && !roots.contains(&root) {
            roots.push(root);
        }
    }
    roots
}

/// `steamSafetyRequest` for one copy: the known installs without this game's own entry (`null` when the caller
/// could not read them, which the guard answers `unknown` and refuses), this game's key and the protected roots.
fn safety_request(
    ictx: &InstallCtx,
    args: &RemoveAllCopiesArgs,
    root: &str,
    common_root: &str,
) -> Value {
    let self_key = &args.removal.self_key;
    let known = match args.removal.known_installs.as_ref() {
        Some(Value::Array(installs)) => Value::Array(
            installs
                .iter()
                .filter(|k| k.get("key").and_then(Value::as_str) != Some(self_key.as_str()))
                .cloned()
                .collect(),
        ),
        _ => Value::Null,
    };
    json!({
        "targets": [{
            "id": "copy",
            "path": root,
            "kind": "game-install",
            "trustRoot": common_root,
        }],
        "knownInstalls": known,
        "selfKey": self_key,
        "protectedRoots": protected_roots(ictx, &args.removal.protected_roots),
    })
}

/// `checkRemoval`: `Ok(())` for an overall `yes`; `Err(reason)` is the first blocking item's reason, or
/// `rust-invoke-failed` for an unreachable guard and `bad-reply` for a reply that does not answer the one target.
fn check_removal(mctx: &MaintenanceCtx, request: Value) -> Result<(), String> {
    let Ok(reply) = mctx.safety.op("safety_check_removal", request) else {
        return Err("rust-invoke-failed".to_string());
    };
    let items = reply.get("items").and_then(Value::as_array);
    let answers = items.is_some_and(|items| {
        items.len() == 1 && items[0].get("id").and_then(Value::as_str) == Some("copy")
    });
    let overall = reply.get("overall").and_then(Value::as_str);
    if !answers || !matches!(overall, Some("yes" | "no" | "unknown")) {
        return Err("bad-reply".to_string());
    }
    if overall == Some("yes") {
        return Ok(());
    }
    Err(items
        .and_then(|items| {
            items
                .iter()
                .find(|i| i.get("verdict").and_then(Value::as_str) != Some("yes"))
        })
        .and_then(|item| item.get("reason").and_then(Value::as_str))
        .filter(|r| {
            !r.is_empty() && r.len() <= 40 && r.bytes().all(|b| b.is_ascii_lowercase() || b == b'-')
        })
        .unwrap_or("bad-reply")
        .to_string())
}

/// Removes this app's own per-game bridge bottle through the engine's guarded op. The request carries the app id
/// and the caller's guard facts only; the engine derives the bottle and runs its guard, so the shared bottle cannot
/// be addressed. A refusal or a failure is one warning and the bottle stays; it never changes the copy's count.
fn remove_bridge_bottle(ictx: &InstallCtx, args: &RemoveAllCopiesArgs) {
    let app = args.app_name.as_str();
    match ictx
        .engine
        .op(REMOVE_BRIDGE_OP, removal_request(app, &args.removal))
    {
        Ok(reply) => match reply.get("outcome").and_then(Value::as_str) {
            Some("removed" | "absent") => {}
            Some(outcome @ ("refused" | "invalid" | "failed" | "error")) => log::warn!(
                "{REMOVE_ALL_COPIES_OP}: the per-game bottle of {app} was left in place ({outcome}, {})",
                log_word(&reply, "reason")
            ),
            _ => log::warn!(
                "{REMOVE_ALL_COPIES_OP}: the per-game bottle of {app} was left in place (unreadable answer)"
            ),
        },
        Err(_) => log::warn!(
            "{REMOVE_ALL_COPIES_OP}: the per-game bottle of {app} was left in place (the engine was unreachable)"
        ),
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::super::test_fakes::MFake;
    use super::*;
    use crate::install::ports::InstallPollOps;
    use crate::install::test_fakes::{bridge_ctx, Fake};
    use crate::ports::BridgeEngine;
    use gamelib_steaminstall::ports::SafetyOps;
    use std::collections::{BTreeMap, VecDeque};
    use std::sync::atomic::Ordering;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    const HOME: &str = "/gamelib-steambridge-test-home";

    fn locked<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
        m.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// One scripted world for the three ports the sweep reaches by name: the steampoll ops, the engine and the
    /// safety guard. Every call is logged as `(channel, arguments)` in order across the three.
    struct Rig {
        calls: Mutex<Vec<(String, Value)>>,
        enumerate: Mutex<Result<Value, String>>,
        state: Mutex<BTreeMap<String, Result<Value, String>>>,
        remove: Mutex<BTreeMap<String, Result<Value, String>>>,
        safety: Mutex<VecDeque<Result<Value, String>>>,
        engine: Mutex<Result<Value, String>>,
    }

    fn installed(path: &str) -> Value {
        json!({ "state": "installed", "stateFlags": 4, "installPath": path })
    }

    fn removed(bridge_bottle: Value, manifest_only: bool) -> Value {
        json!({
            "status": "removed", "manifestOnly": manifest_only, "bridgeBottle": bridge_bottle
        })
    }

    fn yes() -> Value {
        json!({
            "overall": "yes",
            "items": [{ "id": "copy", "verdict": "yes", "reason": "ok" }]
        })
    }

    impl Rig {
        /// A world with the three sources enumerated, every copy installed under its own `common/Hoard`, every
        /// safety check `yes` and every removal `removed` (the bridge one naming its own bottle).
        fn new(app: &str) -> Arc<Rig> {
            let rig = Rig {
                calls: Mutex::new(Vec::new()),
                enumerate: Mutex::new(Ok(json!([
                    { "source": "native" }, { "source": "bottle" }, { "source": "bridge" }
                ]))),
                state: Mutex::new(BTreeMap::new()),
                remove: Mutex::new(BTreeMap::new()),
                safety: Mutex::new(VecDeque::new()),
                engine: Mutex::new(Ok(json!({ "outcome": "removed" }))),
            };
            for source in ["native", "bottle", "bridge"] {
                locked(&rig.state).insert(
                    source.to_string(),
                    Ok(installed(&format!("/{source}/steamapps/common/Hoard"))),
                );
                let bottle = if source == "bridge" {
                    json!(format!("GameLibSteamBridge-{app}"))
                } else {
                    Value::Null
                };
                locked(&rig.remove).insert(source.to_string(), Ok(removed(bottle, false)));
            }
            Arc::new(rig)
        }

        fn names(&self) -> Vec<String> {
            locked(&self.calls).iter().map(|(c, _)| c.clone()).collect()
        }

        fn calls_of(&self, channel: &str) -> Vec<Value> {
            locked(&self.calls)
                .iter()
                .filter(|(c, _)| c == channel)
                .map(|(_, a)| a.clone())
                .collect()
        }
    }

    impl InstallPollOps for Rig {
        fn op(&self, op: &str, args: Value) -> Result<Value, String> {
            locked(&self.calls).push((op.to_string(), args.clone()));
            let source = args["source"].as_str().unwrap_or_default().to_string();
            match op {
                "steampoll_acf_enumerate_copies" => locked(&self.enumerate).clone(),
                "steampoll_acf_read_state" => locked(&self.state)
                    .get(&source)
                    .cloned()
                    .unwrap_or_else(|| Err("unscripted".to_string())),
                "steampoll_acf_remove_copy" => locked(&self.remove)
                    .get(&source)
                    .cloned()
                    .unwrap_or_else(|| Err("unscripted".to_string())),
                _ => Err("unscripted".to_string()),
            }
        }
    }

    impl BridgeEngine for Rig {
        fn op(&self, op: &str, args: Value) -> Result<Value, String> {
            locked(&self.calls).push((op.to_string(), args));
            locked(&self.engine).clone()
        }
    }

    impl SafetyOps for Rig {
        fn op(&self, op: &str, args: Value) -> Result<Value, String> {
            locked(&self.calls).push((op.to_string(), args));
            locked(&self.safety)
                .pop_front()
                .unwrap_or_else(|| Ok(yes()))
        }
    }

    fn call(app: &str) -> Value {
        json!({
            "appName": app,
            "removal": {
                "knownInstalls": [
                    { "key": "gog:x", "path": "/Games/X" },
                    { "key": format!("steam:{app}"), "path": "/steam/steamapps/common/Hoard" }
                ],
                "selfKey": format!("steam:{app}"),
                "protectedRoots": ["/protected"],
                "protectedNames": ["GameLib"]
            },
            "observe": {
                "roots": {
                    "steamRoot": "/native",
                    "bottleSteamappsRoot": "/bottle/steamapps",
                    "bridgeSteamappsRoot": "/bridge/steamapps"
                },
                "bridgeAuthoritative": false
            }
        })
    }

    fn args(v: Value) -> RemoveAllCopiesArgs {
        serde_json::from_value(v).expect("a good payload decodes")
    }

    /// Every world sweeps an app of its own: the flight table is process-wide and the tests run side by side.
    static NEXT_APP: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(910_000);

    struct World {
        app: String,
        rig: Arc<Rig>,
        m: Arc<MFake>,
        ictx: InstallCtx,
        mctx: MaintenanceCtx,
    }

    impl World {
        fn new() -> World {
            let app = NEXT_APP.fetch_add(1, Ordering::SeqCst).to_string();
            let rig = Rig::new(&app);
            let fake = Fake::new();
            let m = MFake::new();
            let mut ictx = fake.ctx("darwin");
            ictx.poll = rig.clone();
            ictx.engine = rig.clone();
            let mut mctx = m.ctx();
            mctx.safety = rig.clone();
            World {
                app,
                rig,
                m,
                ictx,
                mctx,
            }
        }

        fn run(&self, payload: Value) -> Result<Value, String> {
            remove_all_copies(&self.ictx, &self.mctx, &args(payload))
        }

        /// The payload for this world's app.
        fn call(&self) -> Value {
            call(&self.app)
        }

        fn sweep(&self) -> Value {
            self.run(self.call()).expect("the sweep answered")
        }
    }

    fn counts(answer: &Value) -> (u64, u64) {
        (
            answer["removed"].as_u64().unwrap(),
            answer["refused"].as_u64().unwrap(),
        )
    }

    #[test]
    fn a_full_sweep_runs_each_copy_in_the_typescript_order_then_one_observe() {
        let w = World::new();
        let out = w.sweep();
        assert_eq!(out, json!({ "removed": 3, "refused": 0 }));
        assert_eq!(
            w.rig.names(),
            [
                "steampoll_acf_enumerate_copies",
                "steampoll_acf_read_state",
                "safety_check_removal",
                "steampoll_acf_remove_copy",
                "steampoll_acf_read_state",
                "safety_check_removal",
                "steampoll_acf_remove_copy",
                "steampoll_acf_read_state",
                "safety_check_removal",
                "steampoll_acf_remove_copy",
                "engine_bottle_remove_bridge",
            ]
        );
        assert_eq!(
            locked(&w.m.observes).clone(),
            vec![(
                w.app.clone(),
                "native".to_string(),
                w.call()["observe"]["roots"].clone(),
                false
            )]
        );
    }

    #[test]
    fn every_per_copy_call_carries_the_roots_the_app_and_the_copys_own_source() {
        let w = World::new();
        w.sweep();
        let roots = w.call()["observe"]["roots"].clone();
        assert_eq!(
            w.rig.calls_of("steampoll_acf_enumerate_copies"),
            vec![json!({ "roots": roots, "appId": w.app })]
        );
        for channel in ["steampoll_acf_read_state", "steampoll_acf_remove_copy"] {
            let sources: Vec<Value> = w
                .rig
                .calls_of(channel)
                .iter()
                .map(|a| {
                    assert_eq!(a["roots"], roots);
                    assert_eq!(a["appId"], json!(w.app));
                    a["source"].clone()
                })
                .collect();
            assert_eq!(sources, [json!("native"), json!("bottle"), json!("bridge")]);
        }
    }

    #[test]
    fn the_safety_request_places_the_copy_drops_this_games_own_entry_and_floors_the_roots() {
        let w = World::new();
        w.sweep();
        let requests = w.rig.calls_of("safety_check_removal");
        assert_eq!(requests.len(), 3);
        assert_eq!(
            requests[0],
            json!({
                "targets": [{
                    "id": "copy",
                    "path": "/native/steamapps/common/Hoard",
                    "kind": "game-install",
                    "trustRoot": "/native/steamapps/common"
                }],
                "knownInstalls": [{ "key": "gog:x", "path": "/Games/X" }],
                "selfKey": format!("steam:{}", w.app),
                "protectedRoots": [
                    "/protected",
                    HOME,
                    Path::new(HOME).join("Desktop").to_string_lossy(),
                    Path::new(HOME).join("Documents").to_string_lossy(),
                    Path::new(HOME).join("Downloads").to_string_lossy(),
                    Path::new(HOME).join("Applications").to_string_lossy(),
                ]
            })
        );
    }

    #[test]
    fn unreadable_known_installs_stay_unknown_on_the_wire_and_never_become_an_empty_list() {
        let w = World::new();
        let mut payload = w.call();
        payload["removal"]["knownInstalls"] = Value::Null;
        w.run(payload).expect("answered");
        for request in w.rig.calls_of("safety_check_removal") {
            assert_eq!(request["knownInstalls"], Value::Null);
        }
        // A facts object that omits the member is the same: unknown.
        let w = World::new();
        let mut payload = w.call();
        payload["removal"]
            .as_object_mut()
            .unwrap()
            .remove("knownInstalls");
        w.run(payload).expect("answered");
        for request in w.rig.calls_of("safety_check_removal") {
            assert_eq!(request["knownInstalls"], Value::Null);
        }
        // And what the engine's own request carries is the bridge uninstall's: null, never `[]`.
        assert_eq!(
            w.rig.calls_of("engine_bottle_remove_bridge")[0]["knownInstalls"],
            Value::Null
        );
    }

    #[test]
    fn a_non_numeric_app_name_answers_invalid_app_id_and_calls_nothing() {
        for app in ["../70", "7x", "", " 70", "70 "] {
            let w = World::new();
            let out = w.run(call(app)).expect("answered");
            assert_eq!(
                out,
                json!({ "removed": 0, "refused": 0, "error": "invalid appId" }),
                "{app:?}"
            );
            assert!(w.rig.names().is_empty(), "{app:?}");
            assert_eq!(w.m.observe_count(), 0, "{app:?}");
        }
    }

    #[test]
    fn a_failed_enumeration_reads_as_no_copies_and_the_observe_still_runs() {
        let w = World::new();
        *locked(&w.rig.enumerate) = Err("steampoll unreachable".to_string());
        assert_eq!(w.sweep(), json!({ "removed": 0, "refused": 0 }));
        assert_eq!(w.rig.names(), ["steampoll_acf_enumerate_copies"]);
        assert_eq!(w.m.observe_count(), 1);
        // An enumeration that answers something that is not a list reads the same.
        let w = World::new();
        *locked(&w.rig.enumerate) = Ok(json!({ "copies": [] }));
        assert_eq!(w.sweep(), json!({ "removed": 0, "refused": 0 }));
        assert_eq!(w.m.observe_count(), 1);
    }

    #[test]
    fn a_failed_closing_observe_answers_the_counts_so_far_with_sweep_failed() {
        let w = World::new();
        w.m.observe_fails.store(true, Ordering::SeqCst);
        assert_eq!(
            w.sweep(),
            json!({ "removed": 3, "refused": 0, "error": "sweep failed" })
        );
        assert_eq!(w.m.observe_count(), 1);
    }

    #[test]
    fn a_bridge_copy_removes_only_the_apps_own_per_game_bottle_through_the_engine() {
        let w = World::new();
        w.sweep();
        let engine = w.rig.calls_of("engine_bottle_remove_bridge");
        assert_eq!(engine.len(), 1);
        assert_eq!(
            engine[0],
            json!({
                "appId": w.app,
                "knownInstalls": [
                    { "key": "gog:x", "path": "/Games/X" },
                    { "key": format!("steam:{}", w.app), "path": "/steam/steamapps/common/Hoard" }
                ],
                "selfKey": format!("steam:{}", w.app),
                "protectedRoots": ["/protected"],
                "protectedNames": ["GameLib"]
            })
        );
        let mut keys: Vec<&str> = engine[0]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            [
                "appId",
                "knownInstalls",
                "protectedNames",
                "protectedRoots",
                "selfKey"
            ],
            "the request never names a bottle"
        );
    }

    #[test]
    fn a_bottle_name_that_is_not_this_apps_own_is_never_addressed() {
        for name in [
            json!("GameLibSteam"),
            json!("GameLibSteamBridge-71"),
            json!("GameLibSteamBridge"),
            json!("../GameLibSteamBridge-70"),
            json!(70),
        ] {
            let w = World::new();
            locked(&w.rig.remove).insert("bridge".to_string(), Ok(removed(name.clone(), false)));
            assert_eq!(counts(&w.sweep()), (3, 0), "{name}");
            assert!(
                w.rig.calls_of("engine_bottle_remove_bridge").is_empty(),
                "{name}"
            );
        }
        // A manifest-only removal leaves the bottle alone too.
        let w = World::new();
        locked(&w.rig.remove).insert(
            "bridge".to_string(),
            Ok(removed(json!("GameLibSteamBridge-70"), true)),
        );
        assert_eq!(counts(&w.sweep()), (3, 0));
        assert!(w.rig.calls_of("engine_bottle_remove_bridge").is_empty());
    }

    #[test]
    fn a_bottle_the_engine_refuses_or_fails_is_left_and_the_copy_still_counts_removed() {
        let answers: Vec<Result<Value, String>> = vec![
            Ok(json!({ "outcome": "refused", "reason": "in-use" })),
            Ok(json!({ "outcome": "failed", "reason": "delete-failed" })),
            Ok(json!({ "outcome": "invalid" })),
            Ok(json!("removed")),
            Ok(Value::Null),
            Err("engine-unreachable".to_string()),
        ];
        for answer in answers {
            let w = World::new();
            *locked(&w.rig.engine) = answer.clone();
            assert_eq!(counts(&w.sweep()), (3, 0), "{answer:?}");
            assert_eq!(w.rig.calls_of("engine_bottle_remove_bridge").len(), 1);
            assert_eq!(w.m.observe_count(), 1);
        }
    }

    #[test]
    fn a_copy_the_safety_check_does_not_clear_is_refused_before_its_removal_and_the_others_go_on() {
        let blocked: Vec<Result<Value, String>> = vec![
            Ok(json!({
                "overall": "no",
                "items": [{ "id": "copy", "verdict": "no", "reason": "inside-known-install" }]
            })),
            Ok(json!({
                "overall": "unknown",
                "items": [{ "id": "copy", "verdict": "unknown", "reason": "unknown-installs" }]
            })),
            Err("rust-invoke-failed".to_string()),
            Ok(json!({ "overall": "yes", "items": [] })),
            Ok(json!({ "overall": "yes", "items": [{ "id": "other", "verdict": "yes" }] })),
            Ok(json!({ "overall": "maybe", "items": [{ "id": "copy", "verdict": "yes" }] })),
            Ok(json!("yes")),
        ];
        for verdict in blocked {
            let w = World::new();
            // The bottle copy (the second check) is the blocked one.
            *locked(&w.rig.safety) = VecDeque::from(vec![Ok(yes()), verdict.clone(), Ok(yes())]);
            assert_eq!(counts(&w.sweep()), (2, 1), "{verdict:?}");
            let removed: Vec<Value> = w
                .rig
                .calls_of("steampoll_acf_remove_copy")
                .iter()
                .map(|a| a["source"].clone())
                .collect();
            assert_eq!(removed, [json!("native"), json!("bridge")], "{verdict:?}");
            assert_eq!(w.rig.calls_of("engine_bottle_remove_bridge").len(), 1);
            assert_eq!(w.m.observe_count(), 1);
        }
    }

    #[test]
    fn an_installed_copy_that_cannot_be_placed_is_refused_without_a_safety_call() {
        for path in [
            "/native/steamapps/Hoard",
            "/native/steamapps/common/Hoard/nested/Deep",
            "/native/steamapps/common/..",
            "",
        ] {
            let w = World::new();
            locked(&w.rig.state).insert("native".to_string(), Ok(installed(path)));
            assert_eq!(counts(&w.sweep()), (2, 1), "{path:?}");
            let checked = w.rig.calls_of("safety_check_removal").len();
            assert_eq!(
                checked, 2,
                "{path:?}: only the two placeable copies are asked"
            );
            let removed = w.rig.calls_of("steampoll_acf_remove_copy");
            assert!(
                removed.iter().all(|a| a["source"] != "native"),
                "{path:?}: the unplaced copy is never removed"
            );
        }
    }

    #[test]
    fn a_copy_that_is_not_installed_or_unreadable_is_left_to_the_remover_with_no_safety_call() {
        for state in [
            Ok(json!({ "state": "downloading", "stateFlags": 1026 })),
            Ok(json!({ "state": "absent" })),
            Ok(json!({ "state": "unknown" })),
            Ok(json!("installed")),
            Err("steampoll unreachable".to_string()),
        ] {
            let w = World::new();
            locked(&w.rig.state).insert("native".to_string(), state.clone());
            assert_eq!(counts(&w.sweep()), (3, 0), "{state:?}");
            assert_eq!(w.rig.calls_of("safety_check_removal").len(), 2, "{state:?}");
            assert_eq!(w.rig.calls_of("steampoll_acf_remove_copy").len(), 3);
        }
    }

    #[test]
    fn an_absent_copy_counts_neither_and_a_refused_or_unreadable_removal_counts_refused() {
        let cases: Vec<(Result<Value, String>, (u64, u64))> = vec![
            (Ok(json!({ "status": "absent" })), (2, 0)),
            (
                Ok(json!({ "status": "refused", "reason": "install in progress" })),
                (2, 1),
            ),
            (Err("steampoll unreachable".to_string()), (2, 1)),
            (Ok(json!({ "status": "wat" })), (2, 1)),
            (Ok(json!("removed")), (2, 1)),
            (Ok(Value::Null), (2, 1)),
        ];
        for (reply, want) in cases {
            let w = World::new();
            locked(&w.rig.remove).insert("bottle".to_string(), reply.clone());
            assert_eq!(counts(&w.sweep()), want, "{reply:?}");
            assert_eq!(w.m.observe_count(), 1, "{reply:?}");
        }
    }

    #[test]
    fn a_copy_whose_root_the_caller_could_not_resolve_is_refused_with_no_call_for_it() {
        for (member, source) in [
            ("bottleSteamappsRoot", "bottle"),
            ("bridgeSteamappsRoot", "bridge"),
        ] {
            for root in [Value::Null, json!("")] {
                let w = World::new();
                let mut payload = w.call();
                payload["observe"]["roots"][member] = root.clone();
                assert_eq!(counts(&w.run(payload).unwrap()), (2, 1), "{member} {root}");
                assert!(
                    w.rig
                        .calls_of("steampoll_acf_read_state")
                        .iter()
                        .all(|a| a["source"] != source),
                    "{member}: no read for the unresolved root"
                );
                assert!(w
                    .rig
                    .calls_of("steampoll_acf_remove_copy")
                    .iter()
                    .all(|a| a["source"] != source));
            }
        }
        // A member the facts omit is the same as a null one.
        let w = World::new();
        let mut payload = w.call();
        payload["observe"]["roots"]
            .as_object_mut()
            .unwrap()
            .remove("bridgeSteamappsRoot");
        assert_eq!(counts(&w.run(payload).unwrap()), (2, 1));
        assert!(w.rig.calls_of("engine_bottle_remove_bridge").is_empty());
        // An enumerated source this op does not know has no root either.
        let w = World::new();
        *locked(&w.rig.enumerate) = Ok(json!([{ "source": "native" }, { "source": "shared" }]));
        assert_eq!(counts(&w.sweep()), (1, 1));
        assert_eq!(w.rig.calls_of("steampoll_acf_remove_copy").len(), 1);
    }

    #[test]
    fn the_op_decodes_strictly_and_answers_bad_args_for_a_bad_bound() {
        let with = |path: &[&str], value: Value| {
            let mut v = call("70");
            let mut slot = &mut v;
            for key in path {
                slot = &mut slot[*key];
            }
            *slot = value;
            v
        };
        let undecodable = vec![
            with(&["bottle"], json!("../x")),
            with(&["bottleName"], json!("GameLibSteamBridge")),
            with(&["removal", "bottle"], json!("x")),
            with(&["observe", "source"], json!("native")),
            with(&["observe", "bridgeAuthoritative"], json!("yes")),
            with(&["appName"], json!(70)),
            with(&["appId"], json!("70")),
            with(&["observe"], json!(null)),
        ];
        for v in undecodable {
            assert!(
                serde_json::from_value::<RemoveAllCopiesArgs>(v.clone()).is_err(),
                "{v}"
            );
        }
        let mut missing = call("70");
        missing.as_object_mut().unwrap().remove("observe");
        assert!(serde_json::from_value::<RemoveAllCopiesArgs>(missing).is_err());
        for v in [
            with(&["appName"], json!("9".repeat(ID_MAX + 1))),
            with(&["observe", "roots"], json!("/steam")),
            with(&["observe", "roots"], json!(["/steam"])),
            with(&["removal", "selfKey"], json!("k".repeat(4097))),
        ] {
            let a = args(v.clone());
            assert!(!a.within_bounds(), "{v}");
            let w = World::new();
            assert_eq!(
                remove_all_copies(&w.ictx, &w.mctx, &a),
                Err("steambridge_remove_all_copies:bad-args".to_string())
            );
            assert!(w.rig.names().is_empty());
        }
    }

    #[test]
    fn after_shutdown_began_the_op_answers_shutting_down_and_touches_nothing() {
        use gamelib_core::shutdown::Shutdown;
        let w = World::new();
        let shutdown = Shutdown::new();
        assert!(shutdown.drain(Duration::ZERO).is_empty());
        let mut ictx = w.ictx.clone();
        ictx.shutdown = shutdown;
        assert_eq!(
            remove_all_copies(&ictx, &w.mctx, &args(call("70"))),
            Err(SHUTTING_DOWN.to_string())
        );
        assert!(w.rig.names().is_empty());
        assert_eq!(w.m.observe_count(), 0);
    }

    #[test]
    fn the_op_answers_not_ready_while_either_context_is_missing() {
        let _i = install::SLOT_TURN.lock().unwrap_or_else(|e| e.into_inner());
        let _m = super::super::SLOT_TURN
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        install::reset_for_test();
        super::super::reset_for_test();
        let bridge = bridge_ctx();
        let a = args(call("70"));
        assert_eq!(
            remove_all_copies_op(&bridge, &a),
            Err(NOT_READY.to_string())
        );
        let w = World::new();
        install::install_for_test(Arc::new(w.ictx.clone()));
        assert_eq!(
            remove_all_copies_op(&bridge, &a),
            Err(NOT_READY.to_string())
        );
        install::reset_for_test();
        super::super::install_for_test(Arc::new(w.mctx.clone()));
        assert_eq!(
            remove_all_copies_op(&bridge, &a),
            Err(NOT_READY.to_string())
        );
        super::super::reset_for_test();
        assert!(w.rig.names().is_empty());
    }

    #[test]
    fn a_sweep_shares_the_uninstall_flight_so_it_never_runs_beside_an_uninstall_of_the_same_app() {
        let w = World::new();
        let inner = single_flight(FlightKind::Uninstall, &w.app, || Ok(json!(w.run(w.call()))))
            .expect("the outer flight ran");
        assert_eq!(
            inner,
            json!({ "Err": "steambridge_uninstall:busy" }),
            "the second is refused"
        );
        assert!(w.rig.names().is_empty(), "the refused sweep ran nothing");
        // Another app is not held up by it.
        let other = single_flight(FlightKind::Uninstall, "919999", || {
            Ok(json!(w.run(w.call())))
        })
        .expect("the outer flight ran");
        assert_eq!(other, json!({ "Ok": { "removed": 3, "refused": 0 } }));
    }
}
