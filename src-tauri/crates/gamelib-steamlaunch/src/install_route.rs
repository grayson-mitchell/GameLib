//! The install route: the non-bridge half of the install route shell (90.2-18, ruling 1, D-05).
//!
//! What moved here: `installRouteShell.ts` `install()` for every route that is not the bridge or the Steam
//! bottle, with its native terminal (`installNative` over `installFlight.ts` `installDepotDownload`) and the
//! Mac Steam adoption tail that follows it (`adoptionTail`, ported as [`adoption::adoption_tail`]). In the
//! TS order: the `user-install` auth trigger, the stale-verdict clear, the resume pre-step, platform
//! capture, then [`route::install_route`] and the terminal it names.
//!
//! | Route | What runs here |
//! | --- | --- |
//! | native | `steaminstall_install` (the host's depot OS), then on a done reply with a manifest the adoption tail and the delegated poll (`steampoll_install_start`, `isNativeHandoff = !adopted`) |
//! | hand-off | `steaminstall_handoff` with the experimental InstallApp setting (read by the route, its one reader) |
//! | setup required | the `steamBottleSetupRequired` frame carrying the install to resume (`{ appName, resumeInstall: { forceWindowsViaBottle, optInDlc } }`, quick 261223-ujg), `{ status: 'done', deferredToSetup: true }` |
//! | CrossOver required | `{ status: 'error', error: <gamelib:steam.install.crossoverRequired> }` |
//! | prescreen lease refused | `{ status: 'error', error: <gamelib:steam.download.error.notSignedIn> }` |
//! | bottle | `steaminstall_install` for the Windows depot into the `GameLibSteam` bottle's own `steamapps` (`pollerSource: bottle`, no adoption tail), then, when the install was forced and finished, the forced-Windows mark on the existing metadata entry (96.3-13) |
//! | notice owed (bridge or bottle) | the `steamBridgeRouteNotice` frame with the route's payload, `{ status: 'done', deferredToSetup: true }` (PD-09) |
//! | bridge (no notice) | nothing: [`InstallAnswer::Route`] |
//!
//! The bridge stays bridge TS until 95 (D-04): for it this op answers `{ route: 'bridge', forceWindowsViaBottle }`
//! and runs no install step. The bridge install with its forced mark is the TS half's (`installBottleOrBridge`,
//! 90.2-19). The bottle's terminal and the notice run here since 96.3-13.
//!
//! The demoted native copy (`removeDemotedNativeOrphan`). Its removal needs the removal facts only the shell
//! holds (the known installs and protected roots that bound a delete), so the route only finds it and every
//! answer carries `nativeOrphan`; the shell's download runner removes the copy, only for an answer that
//! installs (96.3 review WR-05). A finding never changes the route.
//!
//! Shutdown (D-19). The op holds a Registrant for its whole run. The depot install runs in the install
//! crate's run registry, so the existing `steaminstall_cancel` reaches it;
//! the adoption tail holds its own registrant while it works. Nothing here spawns or sleeps.
//!
//! Secret hygiene (T-28-04): log lines carry an appId or a reason word, never an argument or a path.

use std::path::Path;
use std::sync::Arc;

use serde_json::{json, Map, Value};

use crate::adoption::{self, AdoptionHost};
use crate::enrich::Enricher;
use crate::ports::{LaunchCtx, LaunchStore};
use crate::route::{self, InstallRoute, Route, RouteHost};

/// The `steampoll_install_start` channel (`startInstallPolling`).
const INSTALL_START: &str = "steampoll_install_start";

/// `installResultForRefusal`'s copy.
const NOT_SIGNED_IN_DEFAULT: &str =
    "You are not signed in to Steam, so this download could not start.";
/// `crossoverRequiredError`'s copy.
const CROSSOVER_REQUIRED_DEFAULT: &str =
    "CrossOver is required to install Windows games on macOS. Install it from codeweavers.com, then try again.";
/// `genericInstallError`: what an install reads when the install crate's reply could not be read.
pub const ERROR_GENERIC: &str = "gamelib:steam.download.error.genericV2";
const GENERIC_DEFAULT: &str = "The Steam download failed.";

/// What an install reads beyond the [`LaunchCtx`]. The shell builds one per boot (90.2-20) over the same
/// `Enricher`, `RouteHost` and `AdoptionHost` the other ops use.
#[derive(Clone)]
pub struct InstallHost {
    pub enricher: Arc<Enricher>,
    pub route: Arc<RouteHost>,
    pub adoption: AdoptionHost,
}

/// The bridge half the TS runs (D-04): the bridge install, and for a forced install its mark.
#[derive(Clone, Debug, PartialEq)]
pub struct RouteAnswer {
    /// The Windows-via-bottle override was requested and accepted.
    pub force_windows_via_bottle: bool,
}

/// What [`install`] answers.
#[derive(Clone, Debug, PartialEq)]
pub enum InstallAnswer {
    /// The install ran (or was refused) here: the TS `InstallResult`.
    Done { result: Value, native_orphan: bool },
    /// A bridge route with no notice owed: nothing ran; the TS half runs the bridge install.
    Route {
        answer: RouteAnswer,
        native_orphan: bool,
    },
}

impl InstallAnswer {
    /// Whether the route found a demoted native copy for the TS to remove (`removeDemotedNativeOrphan`).
    pub fn native_orphan(&self) -> bool {
        match self {
            InstallAnswer::Done { native_orphan, .. }
            | InstallAnswer::Route { native_orphan, .. } => *native_orphan,
        }
    }

    /// The wire answer: `{ result, nativeOrphan }`, or `{ route: 'bridge', forceWindowsViaBottle,
    /// nativeOrphan }`. `timedOut` is for an in-process reader of [`InstallAnswer::Done`] and is left out:
    /// the TypeScript reads the result with a strict schema.
    pub fn to_json(&self) -> Value {
        match self {
            InstallAnswer::Done {
                result,
                native_orphan,
            } => {
                let mut result = result.clone();
                if let Some(members) = result.as_object_mut() {
                    members.remove("timedOut");
                }
                json!({ "result": result, "nativeOrphan": native_orphan })
            }
            InstallAnswer::Route {
                answer,
                native_orphan,
            } => json!({
                "route": "bridge",
                "forceWindowsViaBottle": answer.force_windows_via_bottle,
                "nativeOrphan": native_orphan,
            }),
        }
    }
}

/// `{ status: 'error', error }` with the catalog's text for `key`.
pub(crate) fn error_result(ctx: &LaunchCtx, key: &str, default: &str) -> Value {
    json!({ "status": "error", "error": ctx.catalog.t(key, default, &Map::new()) })
}

/// `genericInstallError`.
pub(crate) fn generic_error(ctx: &LaunchCtx) -> Value {
    let mut out = error_result(ctx, ERROR_GENERIC, GENERIC_DEFAULT);
    out["errorAction"] = json!("retry");
    out
}

/// A type check on one optional `InstallResult` member.
type MemberCheck = fn(&Value) -> bool;

/// `narrowInstallResult`: the known members of one `InstallResult`, copied with their types checked; `None`
/// when it is not one (a known member of the wrong type fails the whole result).
pub fn narrow_install_result(raw: &Value) -> Option<Value> {
    let raw = raw.as_object()?;
    let status = raw.get("status").and_then(Value::as_str)?;
    if !matches!(status, "done" | "error" | "abort") {
        return None;
    }
    let mut out = Map::new();
    out.insert("status".to_string(), json!(status));
    let checks: [(&str, MemberCheck); 6] = [
        ("error", Value::is_string),
        ("deferredToSetup", Value::is_boolean),
        ("installdirFallbackUsed", Value::is_boolean),
        ("errorAction", |v| {
            matches!(v.as_str(), Some("retry" | "signIn" | "none"))
        }),
        ("handedOffToSteam", Value::is_boolean),
        ("timedOut", Value::is_boolean),
    ];
    for (key, check) in checks {
        if let Some(value) = raw.get(key) {
            if !check(value) {
                return None;
            }
            out.insert(key.to_string(), value.clone());
        }
    }
    Some(Value::Object(out))
}

/// The manifest a finished native install hands the adoption tail (Phase 81 D-14).
#[derive(Clone, Debug, PartialEq)]
pub struct InstallHandoff {
    pub manifest_path: String,
    pub skipped_depots: Vec<String>,
}

/// `parseInstallReply`: `steaminstall_install` and `steaminstall_handoff` narrowed. A malformed reply or a
/// rejection is the generic install error with no hand-off, so no adoption tail runs over a guessed manifest.
pub fn parse_install_reply(
    ctx: &LaunchCtx,
    reply: Result<Value, String>,
) -> (Value, Option<InstallHandoff>) {
    let failed = || (generic_error(ctx), None);
    let Ok(Value::Object(reply)) = reply else {
        return failed();
    };
    let Some(result) = reply.get("result").and_then(narrow_install_result) else {
        return failed();
    };
    let Some(handoff) = reply.get("handoff") else {
        return (result, None);
    };
    let manifest = handoff.get("manifestPath").and_then(Value::as_str);
    let skipped = handoff
        .get("skippedDepots")
        .and_then(Value::as_array)
        .and_then(|list| {
            list.iter()
                .map(|v| v.as_str().map(str::to_string))
                .collect::<Option<Vec<String>>>()
        });
    match (manifest, skipped) {
        (Some(manifest), Some(skipped)) => (
            result,
            Some(InstallHandoff {
                manifest_path: manifest.to_string(),
                skipped_depots: skipped,
            }),
        ),
        _ => failed(),
    }
}

/// The resume pre-step: a startup-detected interrupted install (`steamResumePending`) runs the
/// verify-and-finalize pass first, unless a native run for the app is live (its own breadcrumb, not a
/// leftover). A failure never blocks the install.
fn resume_pre_step(ctx: &LaunchCtx, app_id: &str) {
    let pending = ctx
        .owner
        .entry(app_id)
        .and_then(|e| e.pointer("/install/steamResumePending").cloned())
        == Some(Value::Bool(true));
    if !pending || gamelib_steaminstall::install::run_info(app_id).is_some() {
        return;
    }
    if let Err(reason) = ctx.install.resume(json!({ "appId": app_id })) {
        log::warn!(
            "SteamGame: resume-surface finalize failed for appId {app_id}, continuing to normal install: {reason}"
        );
    }
}

/// `installNative`: the depot install for the host's depot OS into the native library, then on a done
/// reply with a manifest the adoption tail and the delegated poll.
fn install_native(
    ctx: &LaunchCtx,
    host: &InstallHost,
    app_id: &str,
    os: &str,
    args: &Value,
) -> Value {
    let install_args = match args {
        Value::Object(_) => args.clone(),
        _ => json!({}),
    };
    let reply = ctx.install.install(json!({
        "appId": app_id,
        "os": os,
        "targetSteamappsDirOverride": null,
        "pollerSource": null,
        "installArgs": install_args,
    }));
    let (result, handoff) = parse_install_reply(ctx, reply);
    if let Some(handoff) = handoff.filter(|_| result["status"] == "done") {
        let adopted = adoption::adoption_tail(ctx, &host.adoption, app_id, &handoff.manifest_path);
        start_install_poll(ctx, host, app_id, !adopted, &handoff.skipped_depots);
    }
    result
}

/// `markForcedWindowsViaBottle` after a bottled install (D-17, 34.13-14): the forced verdict is persisted only
/// when THIS install was forced and the depot finished (`done`, not deferred). A refusal, an error, a deferral
/// or an app with no metadata entry writes nothing; the missing entry is one warn line, never a made-up entry.
fn mark_forced_after_install(store: &dyn LaunchStore, app_id: &str, force: bool, result: &Value) {
    let finished = result["status"] == "done" && result["deferredToSetup"] != Value::Bool(true);
    if !force || !finished {
        return;
    }
    match store.mark_forced_windows_via_bottle(app_id) {
        Ok(true) => log::info!(
            "SteamGame: appId {app_id} -- persisted forced Windows-via-bottle verdict after a committed install"
        ),
        Ok(false) => log::warn!(
            "SteamGame: appId {app_id} -- refusing to fabricate a metadata entry to record the forced Windows-via-bottle verdict (no entry exists)"
        ),
        Err(reason) => log::warn!(
            "SteamGame: appId {app_id} -- could not record the forced Windows-via-bottle verdict: {reason}"
        ),
    }
}

/// The bottle terminal (D-15, quick 261030-o77): the WINDOWS depot into the `GameLibSteam` bottle's own
/// `steamapps`, the same depot mechanism the native route uses with the target swapped and `os` fixed. No
/// adoption tail and no delegated poll here: a `pollerSource` install runs its own poll and answers no
/// hand-off. `target` is the route's own bottle steamapps, never the renderer's (T-96.3-34).
fn install_bottle(
    ctx: &LaunchCtx,
    app_id: &str,
    target: &Path,
    args: &Value,
    force: bool,
) -> Value {
    let install_args = match args {
        Value::Object(_) => args.clone(),
        _ => json!({}),
    };
    let reply = ctx.install.install(json!({
        "appId": app_id,
        "os": "windows",
        "targetSteamappsDirOverride": target.to_string_lossy(),
        "pollerSource": "bottle",
        "installArgs": install_args,
    }));
    let (result, _no_handoff) = parse_install_reply(ctx, reply);
    mark_forced_after_install(ctx.store.as_ref(), app_id, force, &result);
    result
}

/// `startInstallPolling(appId, { isNativeHandoff, skippedDepots })`: once Steam has adopted the install its
/// ACF is Steam's, so the flag is set only when it has not. A failure is logged; the install stays done.
fn start_install_poll(
    ctx: &LaunchCtx,
    host: &InstallHost,
    app_id: &str,
    is_native_handoff: bool,
    skipped_depots: &[String],
) {
    let Some(roots) = route::poll_roots(ctx, &host.route, app_id) else {
        log::warn!("SteamGame: no Steam root for appId {app_id}; the install poll was not started");
        return;
    };
    let title = ctx
        .owner
        .entry(app_id)
        .and_then(|e| e.get("title")?.as_str().map(str::to_string))
        .unwrap_or_default();
    let args = json!({
        "appId": app_id,
        "title": title,
        "roots": roots,
        "options": { "isNativeHandoff": is_native_handoff, "skippedDepots": skipped_depots },
    });
    if let Err(reason) = ctx.poll.op(INSTALL_START, args) {
        log::warn!("SteamGame: the install poll for appId {app_id} did not start: {reason}");
    }
}

/// `steaminstall_handoff`: the client gate, the opt-in InstallApp route, else `steam://install`, then the
/// delegated ACF poll, all in the install crate.
fn handoff(ctx: &LaunchCtx, app_id: &str, experimental_install_app: bool, args: &Value) -> Value {
    let mut request = json!({
        "appId": app_id,
        "experimentalInstallApp": experimental_install_app,
    });
    if let Some(path) = args.get("path").filter(|p| !p.is_null()) {
        request["path"] = path.clone();
    }
    parse_install_reply(ctx, ctx.install.handoff(request)).0
}

/// The `steamBottleSetupRequired` frame an install sends: the app, plus the install to replay once the
/// bottle is ready (quick 261223-ujg). `force` is the route's already-gated verdict, never the raw request
/// (T-ujg-02); `optInDlc` keeps only the string entries of `steamOptInDlc`. Play and uninstall send a bare
/// `{ appName }` frame and resume nothing.
pub fn setup_request_frame(app_id: &str, force: bool, args: &Value) -> Value {
    let opt_in_dlc: Vec<Value> = args
        .get("steamOptInDlc")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter(|v| v.is_string())
                .cloned()
                .collect::<Vec<Value>>()
        })
        .unwrap_or_default();
    json!({
        "appName": app_id,
        "resumeInstall": { "forceWindowsViaBottle": force, "optInDlc": opt_in_dlc },
    })
}

/// `install(game, args)` for every non-bridge route (see the module table). `args` is the renderer's
/// `InstallArgs`; only `steamForceWindowsViaBottle` (exactly `true`) and `path` are read here, and the
/// whole object travels to the depot install.
pub fn install(ctx: &LaunchCtx, host: &InstallHost, app_id: &str, args: &Value) -> InstallAnswer {
    let _work = ctx.register("steam-install");
    if let Err(reason) = ctx.auth.note("user-install") {
        log::warn!("SteamGame: the user-install auth trigger was refused: {reason}");
    }
    route::clear_stale_bridge_verdict(ctx, app_id);
    resume_pre_step(ctx, app_id);
    host.enricher.ensure_platforms_captured(ctx, app_id);

    let force_requested = args.get("steamForceWindowsViaBottle") == Some(&Value::Bool(true));
    let answer = route::install_route(ctx, &host.route, app_id, force_requested);
    let native_orphan = answer.native_orphan;
    let force = answer.force_windows_via_bottle;
    let done = |result: Value| InstallAnswer::Done {
        result,
        native_orphan,
    };
    let verdict_route = || match answer.verdict.as_ref().map(|v| v.route) {
        Some(Route::Bridge) => "bridge",
        _ => "bottle",
    };
    let route_answer = || InstallAnswer::Route {
        answer: RouteAnswer {
            force_windows_via_bottle: force,
        },
        native_orphan,
    };

    match answer.route.clone() {
        InstallRoute::SessionRefused { .. } => done(error_result(
            ctx,
            route::ERROR_NOT_SIGNED_IN,
            NOT_SIGNED_IN_DEFAULT,
        )),
        InstallRoute::CrossoverRequired => done(error_result(
            ctx,
            route::ERROR_CROSSOVER_REQUIRED,
            CROSSOVER_REQUIRED_DEFAULT,
        )),
        InstallRoute::Notice { notice } => {
            log::info!(
                "SteamGame: appId {app_id} {} route requires a user notice before any install -- deferring to the in-app dialog",
                verdict_route()
            );
            ctx.frontend.emit(route::NOTICE_CHANNEL, notice);
            done(json!({ "status": "done", "deferredToSetup": true }))
        }
        InstallRoute::Bridge => route_answer(),
        InstallRoute::SetupRequired => {
            log::info!(
                "SteamGame: appId {app_id} is bottle-eligible but the bottle is not yet provisioned — requesting guided setup instead of installing"
            );
            ctx.frontend.emit(
                route::SETUP_CHANNEL,
                setup_request_frame(app_id, force, args),
            );
            done(json!({ "status": "done", "deferredToSetup": true }))
        }
        InstallRoute::Bottle {
            target_steamapps_dir,
        } => done(install_bottle(
            ctx,
            app_id,
            &target_steamapps_dir,
            args,
            force,
        )),
        InstallRoute::Native { os } => done(install_native(ctx, host, app_id, os, args)),
        InstallRoute::Handoff {
            experimental_install_app,
        } => done(handoff(ctx, app_id, experimental_install_app, args)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ports::LaunchStoreName;
    use std::sync::Mutex;

    /// A `steam_metadata` that holds the entries a test gives it and records every sub-key write.
    #[derive(Default)]
    struct MetadataStore {
        entries: Mutex<Map<String, Value>>,
        writes: Mutex<Vec<(String, String, Value)>>,
    }

    impl MetadataStore {
        fn with_entry(app_id: &str) -> MetadataStore {
            let store = MetadataStore::default();
            store.entries.lock().unwrap().insert(
                app_id.to_string(),
                json!({ "art_cover": "c", "platformsCaptured": true }),
            );
            store
        }
        fn writes(&self) -> usize {
            self.writes.lock().unwrap().len()
        }
    }

    impl LaunchStore for MetadataStore {
        fn get(&self, _: LaunchStoreName, _: &str) -> Option<Value> {
            None
        }
        fn set(&self, _: LaunchStoreName, _: &str, _: Value) -> Result<(), String> {
            Ok(())
        }
        fn remove(&self, _: LaunchStoreName, _: &str) -> Result<bool, String> {
            Ok(false)
        }
        fn keys(&self, _: LaunchStoreName) -> Vec<String> {
            Vec::new()
        }
        fn global_settings(&self) -> Option<Value> {
            None
        }
        fn game_settings(&self, _: &str) -> Option<Value> {
            None
        }
        fn bridge_record(&self, _: &str) -> Option<Value> {
            None
        }
        fn replace_bridge_record(&self, _: &str, _: Option<Value>) -> Result<bool, String> {
            Ok(false)
        }
        fn set_metadata_subkey(
            &self,
            app_id: &str,
            key: &str,
            value: Value,
        ) -> Result<bool, String> {
            let mut entries = self.entries.lock().unwrap();
            let Some(entry) = entries.get_mut(app_id).and_then(Value::as_object_mut) else {
                return Ok(false);
            };
            entry.insert(key.to_string(), value.clone());
            self.writes
                .lock()
                .unwrap()
                .push((app_id.to_string(), key.to_string(), value));
            Ok(true)
        }
    }

    #[test]
    fn install_route_forced_finished_bottle_install_marks_the_existing_entry() {
        let store = MetadataStore::with_entry("7");
        mark_forced_after_install(&store, "7", true, &json!({ "status": "done" }));
        let entries = store.entries.lock().unwrap();
        assert_eq!(
            entries["7"],
            json!({ "art_cover": "c", "platformsCaptured": true, "forcedWindowsViaBottle": true }),
            "the mark is one key onto the entry; the rest of it is untouched"
        );
        assert_eq!(store.writes(), 1);
    }

    #[test]
    fn install_route_no_mark_unless_forced_and_finished() {
        for (force, result) in [
            (true, json!({ "status": "error", "error": "x" })),
            (true, json!({ "status": "abort" })),
            (true, json!({ "status": "done", "deferredToSetup": true })),
            (false, json!({ "status": "done" })),
        ] {
            let store = MetadataStore::with_entry("7");
            mark_forced_after_install(&store, "7", force, &result);
            assert_eq!(store.writes(), 0, "force={force} result={result}");
        }
    }

    #[test]
    fn install_route_no_entry_gets_no_mark_and_none_is_made_up() {
        let store = MetadataStore::default();
        mark_forced_after_install(&store, "7", true, &json!({ "status": "done" }));
        assert_eq!(store.writes(), 0);
        assert!(store.entries.lock().unwrap().is_empty());
        assert_eq!(store.mark_forced_windows_via_bottle("7"), Ok(false));
    }

    #[test]
    fn install_route_provided_mark_writes_the_one_key() {
        let store = MetadataStore::with_entry("7");
        assert_eq!(store.mark_forced_windows_via_bottle("7"), Ok(true));
        assert_eq!(
            *store.writes.lock().unwrap(),
            vec![(
                "7".to_string(),
                "forcedWindowsViaBottle".to_string(),
                json!(true)
            )]
        );
    }

    #[test]
    fn install_route_narrows_an_install_result_as_the_ts_did() {
        assert_eq!(
            narrow_install_result(&json!({ "status": "done", "extra": 1 })),
            Some(json!({ "status": "done" })),
            "an unknown member is dropped"
        );
        assert_eq!(
            narrow_install_result(&json!({
                "status": "error", "error": "x", "errorAction": "signIn", "deferredToSetup": false
            })),
            Some(json!({
                "status": "error", "error": "x", "errorAction": "signIn", "deferredToSetup": false
            }))
        );
        assert!(narrow_install_result(&json!({ "status": "ok" })).is_none());
        assert!(narrow_install_result(&json!({ "status": "done", "error": 1 })).is_none());
        assert!(
            narrow_install_result(&json!({ "status": "error", "errorAction": "later" })).is_none()
        );
        assert!(narrow_install_result(&json!([])).is_none());
    }

    #[test]
    fn install_route_answer_wire_shape() {
        let route = InstallAnswer::Route {
            answer: RouteAnswer {
                force_windows_via_bottle: true,
            },
            native_orphan: false,
        };
        assert_eq!(
            route.to_json(),
            json!({ "route": "bridge", "forceWindowsViaBottle": true, "nativeOrphan": false }),
            "the bridge answer names no notice and no bottle target: both are the op's own"
        );
        let done = InstallAnswer::Done {
            result: json!({ "status": "done" }),
            native_orphan: true,
        };
        assert!(done.native_orphan());
        assert_eq!(
            done.to_json(),
            json!({ "result": { "status": "done" }, "nativeOrphan": true })
        );
    }

    #[test]
    fn install_route_setup_frame_carries_the_install_to_resume() {
        assert_eq!(
            setup_request_frame("200510", true, &json!({ "steamOptInDlc": ["71", "72"] })),
            json!({
                "appName": "200510",
                "resumeInstall": { "forceWindowsViaBottle": true, "optInDlc": ["71", "72"] }
            })
        );
        for args in [
            json!({}),
            json!({ "steamOptInDlc": null }),
            json!({ "steamOptInDlc": "71" }),
            json!(null),
        ] {
            assert_eq!(
                setup_request_frame("1", false, &args)["resumeInstall"],
                json!({ "forceWindowsViaBottle": false, "optInDlc": [] }),
                "absent, null or non-array steamOptInDlc is an empty list: {args}"
            );
        }
        assert_eq!(
            setup_request_frame(
                "1",
                false,
                &json!({ "steamOptInDlc": ["71", 5, null, "72"] })
            )["resumeInstall"]["optInDlc"],
            json!(["71", "72"]),
            "non-string entries are dropped"
        );
    }
}
