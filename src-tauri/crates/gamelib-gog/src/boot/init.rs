//! `GOGLibraryManager.init` (92-20, D-17): the boot-time library and state initialisation, as one bounded op.
//!
//! **What it does, in the TS order.** [`init`] clears a playtime lock a dead sync left (bootstrap Block D, which had to run before
//! the drain), refreshes the library ([`refresh::refresh`]), logs `Checking for existing gog manifests`, makes the gogdl manifests
//! folder, runs the online legs when the app is online (and says they are owed when it is not), and runs the Mac arch sweep. The
//! TS registered the two online legs with `runOnceWhenOnline` and the sweep with a 20 s timer; here the online legs are
//! [`when_online`] (the shell calls it at the online transition when [`init`] reported them owed) and the sweep begins at once
//! with the probe the caller hands in (none from the CLI).
//!
//! **The online legs.** [`restore_manifests`] is one `credentials::get` and then [`create_missing_gogdl_manifest`] for every
//! installed game, the token checked between games; it ports nothing of the restore (92-19's). [`redist_check`] is
//! `checkForRedistUpdates` over 92-16's manifest reader and required list and the repository request, and answers the queue element
//! of the redist update or `null` (Decision 4: the already-queued check and `addToQueue` stay with the TS download manager).
//! [`reconcile_user`] is the boot's `reconcileStoreUsersWhenOnline` GOG leg: a signed-in user's details are read again.
//!
//! **Bounded (D-17, shutdown contract rule 4).** [`run_bounded`] holds a `gog-boot` registrant for as long as the work runs, races
//! it against the shutdown token (`biased`) and against [`BOOT_INIT_TIMEOUT`], so nothing at boot waits without a limit: a held
//! request or a held `gogdl import` ends with the token inside the drain budget, and the manifest a restore was writing is never
//! partial (92-19 writes it to a temporary file and renames it).
//!
//! **Secrets (T-92-104).** The access token is only handed to the restore as a `Secret`; no token, user-id URL or body reaches a
//! log, an error or an answer. A failure line names a category (a status, `Network Error`) or a length, never a text.
//!
//! [`create_missing_gogdl_manifest`]: crate::library::manifest::create_missing_gogdl_manifest

use std::time::Duration;

use gamelib_knownfix::jsvalue::JsValue;
use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_log::{Level, Prefix};
use serde_json::{json, Value};
use tokio::time::timeout;

use super::mac_arch::{self, Candidate, MacArchProbe, MacArchVerdict};
use crate::auth::{credentials, user};
use crate::command::Secret;
use crate::ctx::GogCtx;
use crate::http::{redist_repository_request, send, Accept};
use crate::library::manifest::{create_missing_gogdl_manifest, manifest_path};
use crate::library::overlay;
use crate::library::refresh::{self, RefreshEnd, RefreshOptions};
use crate::parse::output::{json_parse, property};
use crate::playtime;
use crate::redist::{
    queue_element, read_redist_manifest, required_redist_list, RedistManifestRead, GOG_REDIST,
    REDIST_MANIFEST_NAME,
};

/// The registrant the boot op holds for as long as it runs.
pub const REGISTRANT: &str = "gog-boot";

/// What bounds the whole boot op (the legendary `LIBRARY_INIT_TIMEOUT`'s reason: a refresh may retry its fetches, and a restore
/// runs `gogdl import` and two requests per game). No recorded case reaches it, and it has no key.
pub const BOOT_INIT_TIMEOUT: Duration = Duration::from_secs(45);

/// What the online legs found.
#[derive(Debug, Clone, PartialEq)]
pub struct WhenOnline {
    /// How many installed games now have a manifest that had none.
    pub manifests_restored: usize,
    /// The queue element of the redist update, when one is due.
    pub redist_queue: Option<Value>,
}

/// What [`init`] did.
#[derive(Debug, Clone, PartialEq)]
pub struct InitOutcome {
    /// Whether the app was online, so the online legs ran in the op (`false`: they are owed to [`when_online`]).
    pub online: bool,
    pub legs: Option<WhenOnline>,
    /// Every installed native Mac build, as the sweep's candidates.
    pub mac_arch_candidates: Vec<Candidate>,
    /// The verdicts the sweep applied.
    pub mac_arch_applied: Vec<(String, MacArchVerdict)>,
}

impl InitOutcome {
    /// The answer of `gog_boot_init`.
    pub fn to_value(&self) -> Value {
        let legs = self.legs.as_ref();
        json!({
            "completed": true,
            "online": self.online,
            "onlineLegs": if legs.is_some() { "done" } else { "owed" },
            "manifestsRestored": legs.map_or(0, |l| l.manifests_restored),
            "redistQueue": legs.and_then(|l| l.redist_queue.clone()).unwrap_or(Value::Null),
            "macArchCandidates": self.mac_arch_candidates.iter().map(Candidate::to_value).collect::<Vec<_>>(),
            "macArchApplied": self.mac_arch_applied.iter()
                .map(|(app, verdict)| json!({ "appName": app, "verdict": verdict.as_str() }))
                .collect::<Vec<_>>(),
        })
    }

    /// The answer when the op was cut short (the token, or [`BOOT_INIT_TIMEOUT`]): nothing is claimed of it.
    pub fn incomplete_value(online: bool) -> Value {
        json!({
            "completed": false,
            "online": online,
            "onlineLegs": "owed",
            "manifestsRestored": 0,
            "redistQueue": Value::Null,
            "macArchCandidates": [],
            "macArchApplied": [],
        })
    }
}

fn log(ctx: &GogCtx, level: Level, message: &str) {
    ctx.launch.log_sink.general(Prefix::Gog, level, message);
}

/// `config.getSettings().disableLogs`.
fn disable_logs(ctx: &GogCtx) -> bool {
    let settings = gamelib_engine::config::global_settings(&ctx.launch.engine);
    match settings.get("disableLogs") {
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(_) | Value::Object(_)) => true,
        _ => false,
    }
}

/// `GOGLibraryManager.init()`. `None` when the exit began while the library was refreshing.
pub async fn init(
    ctx: &GogCtx,
    host: &RunnerHost,
    probe: Option<&dyn MacArchProbe>,
) -> Option<InitOutcome> {
    playtime::clear_stranded_lock(ctx);
    let options = RefreshOptions {
        disable_logs: disable_logs(ctx),
    };
    if refresh::refresh(ctx, host, &options).await == RefreshEnd::Cancelled {
        return None;
    }
    // Based on installed games, scan for missing manifests and attempt to pull them.
    log(ctx, Level::Info, "Checking for existing gog manifests");
    if std::fs::create_dir_all(&ctx.paths.manifests_dir).is_err() {
        log(
            ctx,
            Level::Error,
            "Unable to create the gog manifests folder",
        );
    }
    let online = ctx.launch.engine.is_online();
    let legs = if online {
        Some(when_online(ctx, host).await)
    } else {
        None
    };
    let mac_arch_candidates = mac_arch::candidates(ctx);
    let mac_arch_applied = mac_arch::sweep(ctx, probe).await;
    Some(InitOutcome {
        online,
        legs,
        mac_arch_candidates,
        mac_arch_applied,
    })
}

/// The online legs, in the order the TS registered them: the manifests, the redist check, and the user reconcile.
pub async fn when_online(ctx: &GogCtx, host: &RunnerHost) -> WhenOnline {
    let manifests_restored = restore_manifests(ctx, host).await;
    let redist_queue = redist_check(ctx).await;
    reconcile_user(ctx, host).await;
    WhenOnline {
        manifests_restored,
        redist_queue,
    }
}

/// The first online callback: one `getCredentials`, then `createMissingGogdlManifest` for every installed game. Answers how many
/// games gained a manifest.
pub async fn restore_manifests(ctx: &GogCtx, host: &RunnerHost) -> usize {
    let installed: Vec<String> = ctx
        .library()
        .lock()
        .installed_games
        .keys()
        .cloned()
        .collect();
    let credentials = credentials::get(ctx, host).await;
    let token = credentials
        .as_ref()
        .and_then(|c| c.access_token())
        .map(Secret::new);
    let token_cancelled = ctx.shutdown().token();
    let mut restored = 0;
    for app_name in installed {
        if token_cancelled.is_cancelled() {
            break;
        }
        let existed = manifest_path(ctx, &app_name).is_some_and(|path| path.exists());
        create_missing_gogdl_manifest(ctx, host, &app_name, token.as_ref()).await;
        let exists = manifest_path(ctx, &app_name).is_some_and(|path| path.exists());
        if exists && !existed {
            restored += 1;
        }
    }
    restored
}

/// What a failed read of the redist state is called in the log line (a category or a length, never a text).
fn read_failed(ctx: &GogCtx, detail: &str) {
    log(
        ctx,
        Level::Error,
        &format!("Failed to read gog redist manifest {detail}"),
    );
}

/// The `(dependencyId, executable.path)` of every depot of the manifest file, in file order. 92-16's reader keeps an executable only
/// when it has arguments too (its setup needs both); this check reads the path alone, so a depot with a path and no arguments is
/// still a `__redist` one, as it was in the TS.
fn depot_paths(file: &std::path::Path) -> Vec<(Option<String>, Option<String>)> {
    let Ok(bytes) = std::fs::read(file) else {
        return Vec::new();
    };
    let text = String::from_utf8_lossy(&bytes);
    let Ok(parsed) = json_parse(&text) else {
        return Vec::new();
    };
    let Some(JsValue::Array(depots)) = property(&parsed, "depots") else {
        return Vec::new();
    };
    let text_of = |value: Option<&JsValue>| match value {
        Some(JsValue::String(text)) => Some(text.clone()),
        _ => None,
    };
    depots
        .iter()
        .map(|depot| {
            let path = property(depot, "executable").and_then(|exe| text_of(property(exe, "path")));
            (text_of(property(depot, "dependencyId")), path)
        })
        .collect()
}

/// JavaScript's default `Array.prototype.sort` order: by UTF-16 code units.
fn js_sorted(mut list: Vec<String>) -> Vec<String> {
    list.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
    list
}

/// The second online callback, `checkForRedistUpdates`: the queue element of the redist update when one is due (no manifest, a
/// different set of redistributables, or a new build id), else `None`.
pub async fn redist_check(ctx: &GogCtx) -> Option<Value> {
    if !user::is_logged_in(ctx) || !ctx.launch.engine.is_online() {
        return None;
    }
    let manifest_file = ctx.paths.gog_redist_path.join(REDIST_MANIFEST_NAME);
    let should_update = match read_redist_manifest(&manifest_file) {
        RedistManifestRead::Missing => true,
        RedistManifestRead::Unreadable => {
            read_failed(ctx, "unreadable");
            return None;
        }
        RedistManifestRead::Unparseable { utf16_len } => {
            read_failed(ctx, &format!("manifestLength: {utf16_len}"));
            return None;
        }
        RedistManifestRead::Malformed => {
            read_failed(ctx, "malformed");
            return None;
        }
        RedistManifestRead::Parsed(manifest) => {
            let Ok(required) = required_redist_list(ctx) else {
                read_failed(ctx, "unreadable");
                return None;
            };
            let paths = depot_paths(&manifest_file);
            let mut needed = Vec::new();
            for redist in required {
                let Some((_, path)) = paths
                    .iter()
                    .find(|(dependency, _)| dependency.as_deref() == Some(redist.as_str()))
                else {
                    continue;
                };
                // The TS read `foundRedist.executable.path`: a depot with no executable path made it throw.
                let Some(path) = path else {
                    read_failed(ctx, "malformed");
                    return None;
                };
                // Filter redist that are installed into the game directory.
                if path.starts_with("__redist") {
                    needed.push(redist);
                }
            }
            let installed = manifest.hgl_installed.clone().unwrap_or_default();
            let mut should_update = false;
            if needed.len() != installed.len() {
                log(
                    ctx,
                    Level::Info,
                    "Updating redist, reason - different number of redist",
                );
                should_update = true;
            } else {
                let (wanted, have) = (js_sorted(needed), js_sorted(installed));
                if wanted != have {
                    log(
                        ctx,
                        Level::Info,
                        "Updating redist, reason - different redist required",
                    );
                    should_update = true;
                }
            }
            // Check if the manifest itself changed.
            if !should_update {
                let request = redist_repository_request(ctx);
                let response = match send(ctx, request, Accept::Axios2xx).await {
                    Ok(response) => response,
                    Err(error) => {
                        read_failed(ctx, &error.axios_message());
                        return None;
                    }
                };
                let new_build_id: Option<Value> = serde_json::from_slice::<Value>(&response.body)
                    .ok()
                    .and_then(|data| data.get("build_id").cloned());
                let build_id = manifest.build_id.as_ref().map(|id| id.to_value());
                should_update = build_id != new_build_id;
                if should_update {
                    log(ctx, Level::Info, "Updating redist, reason - new buildId");
                }
            }
            should_update
        }
    };
    if !should_update {
        return None;
    }
    let game_info = overlay::game_info(ctx, GOG_REDIST)
        .map(|game| game.to_value())
        .unwrap_or(Value::Null);
    Some(queue_element(ctx, &game_info))
}

/// The GOG leg of `reconcileStoreUsersWhenOnline`: a signed-in user's details are read again (the lines and the store write are
/// `user_details`'s; it never rejects, so the TS catch arm's warning has nothing to say here).
pub async fn reconcile_user(ctx: &GogCtx, host: &RunnerHost) {
    if user::is_logged_in(ctx) {
        let _ = user::user_details(ctx, host, None).await;
    }
}

/// [`init`] under the token, the `gog-boot` registrant and `bound`. `None` is a cut: the token fired, or the bound passed.
pub async fn run_bounded(
    ctx: &GogCtx,
    host: &RunnerHost,
    probe: Option<&dyn MacArchProbe>,
    bound: Duration,
) -> Option<InitOutcome> {
    let _registrant = ctx.shutdown().register(REGISTRANT);
    let token = ctx.shutdown().token();
    tokio::select! {
        biased;
        _ = token.cancelled() => None,
        done = timeout(bound, init(ctx, host, probe)) => done.ok().flatten(),
    }
}

/// [`run_bounded`], as whether the boot op completed.
pub async fn init_bounded(
    ctx: &GogCtx,
    host: &RunnerHost,
    probe: Option<&dyn MacArchProbe>,
    bound: Duration,
) -> bool {
    run_bounded(ctx, host, probe, bound).await.is_some()
}
