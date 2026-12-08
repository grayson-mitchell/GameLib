//! The op dispatcher (90.1-19, SC2): one entry per `steaminstall_*` rustInvoke channel.
//!
//! The shell's handler decodes the generated Args first (the shape zod sent), then hands the raw
//! argument list here, where it is decoded again, strictly: one object, every member known
//! (`deny_unknown_fields` or a key list where the crate's struct flattens), every string bounded in
//! UTF-16 code units (zod's `.length`, so the two sides count alike: the 90 WR-04 class) and every
//! list bounded. A payload that fails answers `<op>:bad-args`; an op the crate does not know answers
//! `<op>:unknown-op`, one before the shell installed the context `steaminstall:not-ready`, and a panic
//! inside an op `<op>:panic`. Nothing here logs an argument, a path, a key or a URL (T-28-04).
//!
//! The settings facts an op reads ([`UpdateSettings`]: `defaultSteamPath`, the Steam bottle) are the
//! shell's, read fresh for each op; they are never part of a TS caller's arguments.
//!
//! Every op is synchronous and runs on the shell's rustInvoke worker thread (the crate's sync-entry
//! rule, `lib.rs`).

use std::panic::AssertUnwindSafe;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};

use gamelib_core::shutdown::{Registrant, Shutdown};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::bridge_ops::{self, BridgeDepotOpts, DownloadDepotsArgs, SelectFilesArgs, VerifyArgs};
use crate::cancel_delete::{self, CancelDeleteArgs};
use crate::estimate::{self, EstimateArgs};
use crate::helper::{self, MoveAppOpts};
use crate::install::{self, HandoffArgs, InstallOpArgs, ShutdownWatch};
use crate::job::random_job_id;
use crate::location;
use crate::plan::{CancelToken, PlanOpts};
use crate::ports::InstallCtx;
use crate::queue_head::{self, QueueHeadArgs};
use crate::redist::{self, RedistArgs};
use crate::resume::{self, ResumeArgs};
use crate::uninstall::{self, UninstallArgs};
use crate::update::{self, AnswerArgs, DetectArgs, PromptArgs, UpdateSettings};
use crate::update_native::{self, UpdateNativeArgs};
use crate::validate::{self, ValidateArgs};

/// Every op, sorted: the `steaminstall_*` rustInvoke channels (`RUST_STEAMINSTALL_*` in
/// `sidecarTransport.ts`), one for one.
pub const OPS: &[&str] = &[
    "steaminstall_bridge_update_context",
    "steaminstall_cancel",
    "steaminstall_delete_cancelled",
    "steaminstall_detect_updates",
    "steaminstall_download_depots",
    "steaminstall_estimate_update",
    "steaminstall_handoff",
    "steaminstall_helper_request",
    "steaminstall_install",
    "steaminstall_library_targets",
    "steaminstall_prescreen",
    "steaminstall_queue_head_installed",
    "steaminstall_read_acf_installdir",
    "steaminstall_read_acf_installed_depots",
    "steaminstall_resume",
    "steaminstall_select_files",
    "steaminstall_shared_redist",
    "steaminstall_uninstall_native",
    "steaminstall_update_native",
    "steaminstall_update_prompt_answer",
    "steaminstall_update_prompt_plan",
    "steaminstall_validate",
    "steaminstall_verify",
];

/// What an op answers before the shell installed the context.
pub const NOT_READY: &str = "steaminstall:not-ready";

/// The longest path a payload carries, in UTF-16 code units.
pub const PATH_MAX: usize = 65_536;
/// The longest other text (a title, a key, an OS or language word).
pub const TEXT_MAX: usize = 1_024;
/// The longest app id, build id or depot id text. The crate still checks the digits itself, so an
/// invalid id answers the op's own refusal rather than a decode failure.
pub const ID_MAX: usize = 64;
/// The most entries one list (or one object) carries.
pub const LIST_MAX: usize = 20_000;
/// The deepest nesting a payload may have.
const DEPTH_MAX: usize = 16;

/// Members whose strings are paths.
const PATH_KEYS: &[&str] = &[
    "bottleSteamappsRoot",
    "bridgeSteamappsRoot",
    "cacheSteamappsDir",
    "defaultSteamPath",
    "libraryPath",
    "path",
    "protectedRoots",
    "selectPaths",
    "steamRoot",
    "steamappsDir",
    "targetSteamappsDir",
    "targetSteamappsDirOverride",
];

/// Members that carry ids.
const ID_KEYS: &[&str] = &[
    "appId",
    "chosenOptInDlc",
    "depotId",
    "dlcAppId",
    "gameAppId",
    "manifest",
    "oldGidByDepot",
    "optInDepotIds",
    "targetBuild",
];

/// Members the crate passes through whole (the TS `InstallArgs` the queue sends): every string under
/// them takes the path bound, because a member may be a path and the crate does not name them all.
const OPAQUE_KEYS: &[&str] = &["installArgs", "params"];

/// The bound one member's strings take.
#[derive(Clone, Copy)]
enum Bound {
    Path,
    Text,
    Id,
}

impl Bound {
    fn of(key: &str) -> Bound {
        if PATH_KEYS.contains(&key) || OPAQUE_KEYS.contains(&key) {
            Bound::Path
        } else if ID_KEYS.contains(&key) {
            Bound::Id
        } else {
            Bound::Text
        }
    }

    fn max(self) -> usize {
        match self {
            Bound::Path => PATH_MAX,
            Bound::Text => TEXT_MAX,
            Bound::Id => ID_MAX,
        }
    }
}

/// The length zod's `.length` reports: UTF-16 code units, not bytes or chars.
fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

/// Every string in `value` within its member's bound, every list and object within [`LIST_MAX`], and
/// the nesting within [`DEPTH_MAX`]. `opaque` keeps the path bound for a whole passed-through member.
fn bounded(value: &Value, bound: Bound, opaque: bool, depth: usize) -> bool {
    if depth > DEPTH_MAX {
        return false;
    }
    match value {
        Value::String(s) => utf16_len(s) <= bound.max(),
        Value::Array(items) => {
            items.len() <= LIST_MAX && items.iter().all(|v| bounded(v, bound, opaque, depth + 1))
        }
        Value::Object(map) => {
            map.len() <= LIST_MAX
                && map.iter().all(|(key, v)| {
                    let (inner, opaque) = if opaque {
                        (Bound::Path, true)
                    } else {
                        (Bound::of(key), OPAQUE_KEYS.contains(&key.as_str()))
                    };
                    utf16_len(key) <= TEXT_MAX && bounded(v, inner, opaque, depth + 1)
                })
        }
        _ => true,
    }
}

fn bad_args(op: &str) -> String {
    format!("{op}:bad-args")
}

/// The op's one argument object, bounded.
fn one_object<'a>(op: &str, args: &'a [Value]) -> Result<&'a Map<String, Value>, String> {
    let [Value::Object(map)] = args else {
        return Err(bad_args(op));
    };
    if !bounded(&args[0], Bound::Text, false, 0) {
        return Err(bad_args(op));
    }
    Ok(map)
}

/// `args` decoded as `T`, after [`one_object`]. `T` refuses unknown members itself
/// (`deny_unknown_fields`), or the op checked the members with [`check_keys`] first.
fn decode<T: DeserializeOwned>(op: &str, args: &[Value]) -> Result<T, String> {
    let map = one_object(op, args)?;
    serde_json::from_value(Value::Object(map.clone())).map_err(|_| bad_args(op))
}

/// Every member of `map` is one of `allowed`: the strict decode for a crate struct that flattens or
/// does not deny unknown members itself.
fn check_keys(op: &str, map: &Map<String, Value>, allowed: &[&str]) -> Result<(), String> {
    if map.keys().all(|k| allowed.contains(&k.as_str())) {
        Ok(())
    } else {
        Err(bad_args(op))
    }
}

/// The eight `AuthSessionReason` words: a depot op's `sessionReason` is a closed list.
const SESSION_REASONS: [&str; 8] = [
    "user-refresh",
    "login",
    "user-install",
    "prescreen",
    "redeem",
    "shared-redist",
    "plan-retry",
    "original-restore",
];

/// The bridge's `opts` (`BridgeDepotOpts`, which does not deny unknown members): known members only,
/// a known OS word and a known session reason.
fn check_depot_opts(op: &str, map: &Map<String, Value>) -> Result<(), String> {
    let opts = map
        .get("opts")
        .and_then(Value::as_object)
        .ok_or_else(|| bad_args(op))?;
    check_keys(
        op,
        opts,
        &[
            "os",
            "language",
            "branch",
            "targetSteamappsDir",
            "installdir",
            "defaultSteamPath",
            "sessionReason",
            "oldGidByDepot",
            "chosenOptInDlc",
        ],
    )?;
    let os_ok = matches!(
        opts.get("os").and_then(Value::as_str),
        Some("macos" | "windows" | "linux")
    );
    let reason_ok = match opts.get("sessionReason") {
        None | Some(Value::Null) => true,
        Some(Value::String(reason)) => SESSION_REASONS.contains(&reason.as_str()),
        Some(_) => false,
    };
    if os_ok && reason_ok {
        Ok(())
    } else {
        Err(bad_args(op))
    }
}

/// An op's answer as JSON.
fn encode<T: Serialize>(op: &str, value: &T) -> Result<Value, String> {
    serde_json::to_value(value).map_err(|_| format!("{op}:encode"))
}

/// The ops whose one argument is the app.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct AppArgs {
    app_id: String,
}

/// The two ACF reads: the `steamapps` directory and the app.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct AcfArgs {
    steamapps_dir: String,
    app_id: String,
}

impl AcfArgs {
    /// The directory, absolute only (a relative one would resolve against the shell's own cwd).
    fn steamapps_dir(&self, op: &str) -> Result<&Path, String> {
        let dir = Path::new(&self.steamapps_dir);
        if dir.is_absolute() {
            Ok(dir)
        } else {
            Err(bad_args(op))
        }
    }
}

/// `steaminstall_helper_request`'s kinds: a closed list.
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum HelperKind {
    Install,
    Move,
}

/// One InstallApp or MoveApp request to running Mac Steam. `wait` and `addLibrary` are MoveApp's.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct HelperRequestArgs {
    kind: HelperKind,
    app_id: String,
    #[serde(default)]
    library_path: Option<String>,
    #[serde(default)]
    wait: Option<bool>,
    #[serde(default)]
    add_library: Option<bool>,
}

/// The bridge's steam_api prescreen.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PrescreenArgs {
    app_id: String,
    opts: BridgeDepotOpts,
}

/// `BridgeDepotOpts` as the plan reads it (the prescreen plans a Windows build whatever `os` says).
fn plan_opts(o: &BridgeDepotOpts) -> PlanOpts {
    PlanOpts {
        os: o.os.clone(),
        language: o.language.clone(),
        branch: o.branch.clone(),
        target_steamapps_dir: o.target_steamapps_dir.clone(),
        installdir: o.installdir.clone(),
        default_steam_path: o.default_steam_path.clone(),
        old_gid_by_depot: o.old_gid_by_depot.clone(),
        installed_depot_ids: None,
        chosen_opt_in_dlc: o.chosen_opt_in_dlc.clone(),
    }
}

// ---------------------------------------------------------------------------------------------
// The cancellable ops
// ---------------------------------------------------------------------------------------------

/// The registrant a cancellable op holds while it runs.
pub const SHUTDOWN_NAME: &str = "steam-install-op";

/// One cancellable op in flight: its app and its token.
struct TrackedEntry {
    id: u64,
    app_id: String,
    token: CancelToken,
}

fn tracked_ops() -> MutexGuard<'static, Vec<TrackedEntry>> {
    static TRACKED: Mutex<Vec<TrackedEntry>> = Mutex::new(Vec::new());
    TRACKED.lock().unwrap_or_else(|e| e.into_inner())
}

static NEXT_TRACKED: AtomicU64 = AtomicU64::new(1);

/// A cancellable op (a verify, a helper `--wait`, a bridge depot job, an estimate, a redist download)
/// registered by [`track_op`]: its token is reachable from `steaminstall_cancel` by app and from
/// [`cancel_all_tracked`], a quit cancels it (the shutdown watch), and it holds a registrant for exactly
/// as long as it runs (D-19). Dropped in field order: the registry entry first (in `drop`), then the
/// watch, then the registrant.
///
/// The one caller outside this crate is the bridge redist runner (95.1-07), which holds one for its
/// whole run, the download and the wine steps alike, so a cancel by app id and a quit reach it.
/// This does not close the cancel-before-register gap (the pending todo
/// `2026-12-04-steam-cancel-before-op-registers-is-lost-in-rust`, `ready: blocked`): a cancel that
/// arrives before the op registers is still lost.
pub struct TrackedOp {
    id: u64,
    token: CancelToken,
    _watch: ShutdownWatch,
    _registrant: Registrant,
}

/// Registers a cancellable op for `app_id` against `shutdown`: the one implementation [`Tracked::start`]
/// uses. `what` names the op in the shutdown watch's log lines. The registrant (`steam-install-op`) is
/// held until the returned [`TrackedOp`] drops, which also removes it from the cancel registry.
pub fn track_op(shutdown: &Shutdown, what: &'static str, app_id: &str) -> TrackedOp {
    let registrant = shutdown.register(SHUTDOWN_NAME);
    let token = CancelToken::new();
    let id = NEXT_TRACKED.fetch_add(1, Ordering::SeqCst);
    tracked_ops().push(TrackedEntry {
        id,
        app_id: app_id.to_string(),
        token: token.clone(),
    });
    let quit = token.clone();
    TrackedOp {
        id,
        token,
        _watch: ShutdownWatch::start_on(shutdown, what, app_id, move || quit.cancel()),
        _registrant: registrant,
    }
}

impl TrackedOp {
    /// The op's cancel token: cancelled by [`cancel_tracked_app`], `steaminstall_cancel` and a quit.
    pub fn token(&self) -> &CancelToken {
        &self.token
    }
}

impl Drop for TrackedOp {
    fn drop(&mut self) {
        tracked_ops().retain(|entry| entry.id != self.id);
    }
}

/// An op of this crate's own dispatch: a thin wrapper over [`track_op`] on the install context's
/// shutdown.
struct Tracked(TrackedOp);

impl Tracked {
    fn start(ctx: &InstallCtx, what: &'static str, app_id: &str) -> Tracked {
        Tracked(track_op(&ctx.shutdown, what, app_id))
    }

    fn token(&self) -> &CancelToken {
        self.0.token()
    }
}

/// Cancels the matching tracked ops outside the lock (a token's listeners may take other locks).
fn cancel_tracked_where(matches: impl Fn(&str) -> bool) -> usize {
    let tokens: Vec<CancelToken> = tracked_ops()
        .iter()
        .filter(|entry| matches(&entry.app_id) && !entry.token.is_cancelled())
        .map(|entry| entry.token.clone())
        .collect();
    for token in &tokens {
        token.cancel();
    }
    tokens.len()
}

/// Cancels the cancellable ops registered for `app_id`: what the `steaminstall_cancel` arm calls (beside
/// the native install run it also cancels), public so a crate that holds no `InstallCtx` cancels by app
/// id exactly as that op does. Answers how many it cancelled; one already cancelled is not counted.
pub fn cancel_tracked_app(app_id: &str) -> usize {
    cancel_tracked_where(|id| id == app_id)
}

/// `args` decoded through the crate's own strict decoder.
fn decode_with<T>(
    op: &str,
    args: &[Value],
    decoder: impl Fn(&Value) -> Result<T, String>,
) -> Result<T, String> {
    let map = one_object(op, args)?;
    decoder(&Value::Object(map.clone())).map_err(|_| bad_args(op))
}

/// Runs `op` against `ctx`. `ctx` is `None` before the shell installed it ([`crate::ctx::current`]).
pub fn dispatch(
    op: &str,
    ctx: Option<&InstallCtx>,
    settings: &UpdateSettings,
    args: &[Value],
) -> Result<Value, String> {
    if !OPS.contains(&op) {
        return Err(format!("{op}:unknown-op"));
    }
    let Some(ctx) = ctx else {
        return Err(NOT_READY.to_string());
    };
    std::panic::catch_unwind(AssertUnwindSafe(|| route(op, ctx, settings, args)))
        .unwrap_or_else(|_| Err(format!("{op}:panic")))
}

fn route(
    op: &str,
    ctx: &InstallCtx,
    settings: &UpdateSettings,
    args: &[Value],
) -> Result<Value, String> {
    match op {
        "steaminstall_bridge_update_context" => {
            let a: AppArgs = decode(op, args)?;
            Ok(estimate::resolve_bridge_update_context(ctx, &a.app_id))
        }
        "steaminstall_cancel" => {
            let a: AppArgs = decode(op, args)?;
            let run = install::cancel(&a.app_id);
            let ops = cancel_tracked_app(&a.app_id);
            Ok(Value::Bool(run || ops > 0))
        }
        "steaminstall_delete_cancelled" => {
            let a: CancelDeleteArgs = decode_with(op, args, CancelDeleteArgs::decode)?;
            Ok(cancel_delete::delete_cancelled_install(ctx, settings, &a))
        }
        "steaminstall_detect_updates" => {
            let a: DetectArgs = decode(op, args)?;
            Ok(update::detect_updates(ctx, settings, &a))
        }
        "steaminstall_download_depots" => {
            let map = one_object(op, args)?;
            check_keys(op, map, &["appId", "opts"])?;
            check_depot_opts(op, map)?;
            let a: DownloadDepotsArgs = decode(op, args)?;
            let tracked = Tracked::start(ctx, "bridge depot download", &a.app_id);
            let out = bridge_ops::download_depots_with(ctx, &a, tracked.token(), &random_job_id);
            encode(op, &out)
        }
        "steaminstall_estimate_update" => {
            let a: EstimateArgs = decode_with(op, args, EstimateArgs::decode)?;
            let tracked = Tracked::start(ctx, "update estimate", &a.app_id);
            Ok(estimate::estimate_bridge_update_with(
                ctx,
                settings,
                &a,
                tracked.token(),
                &random_job_id,
            ))
        }
        "steaminstall_handoff" => {
            let a: HandoffArgs = decode_with(op, args, HandoffArgs::decode)?;
            Ok(install::handoff_install(ctx, settings, &a))
        }
        "steaminstall_helper_request" => {
            let a: HelperRequestArgs = decode(op, args)?;
            let tracked = Tracked::start(ctx, "Steam helper request", &a.app_id);
            match a.kind {
                HelperKind::Install => {
                    if a.wait.is_some() || a.add_library.is_some() {
                        return Err(bad_args(op));
                    }
                    let out =
                        helper::request_install_app(ctx, &a.app_id, a.library_path.as_deref());
                    encode(op, &out)
                }
                HelperKind::Move => {
                    let Some(library_path) = a.library_path else {
                        return Err(bad_args(op));
                    };
                    let opts = MoveAppOpts {
                        library_path,
                        wait: a.wait.unwrap_or(false),
                        add_library: a.add_library.unwrap_or(false),
                    };
                    let out =
                        helper::request_move_app(ctx, &a.app_id, &opts, Some(tracked.token()));
                    encode(op, &out)
                }
            }
        }
        "steaminstall_install" => {
            let a: InstallOpArgs = decode_with(op, args, InstallOpArgs::decode)?;
            Ok(install::install(ctx, settings, &a))
        }
        "steaminstall_library_targets" => {
            if !args.is_empty() {
                return Err(bad_args(op));
            }
            encode(
                op,
                &location::list_steam_library_targets(&settings.default_steam_path),
            )
        }
        "steaminstall_prescreen" => {
            let map = one_object(op, args)?;
            check_keys(op, map, &["appId", "opts"])?;
            check_depot_opts(op, map)?;
            let a: PrescreenArgs = decode(op, args)?;
            let tracked = Tracked::start(ctx, "bridge prescreen", &a.app_id);
            let found = crate::plan::prescreen_bridge_depots(
                ctx,
                &a.app_id,
                &plan_opts(&a.opts),
                tracked.token(),
                &random_job_id,
            );
            Ok(Value::String(found.as_str().to_string()))
        }
        "steaminstall_queue_head_installed" => {
            let a: QueueHeadArgs = decode_with(op, args, QueueHeadArgs::decode)?;
            Ok(queue_head::queue_head_already_installed(ctx, settings, &a))
        }
        "steaminstall_read_acf_installdir" => {
            let a: AcfArgs = decode(op, args)?;
            acf_installdir_reply(op, &a)
        }
        "steaminstall_read_acf_installed_depots" => {
            let a: AcfArgs = decode(op, args)?;
            let dir = a.steamapps_dir(op)?;
            encode(op, &location::read_acf_installed_depots(dir, &a.app_id))
        }
        "steaminstall_resume" => {
            let a: ResumeArgs = decode_with(op, args, ResumeArgs::decode)?;
            Ok(resume::resume_interrupted_install(ctx, settings, &a))
        }
        "steaminstall_select_files" => {
            let map = one_object(op, args)?;
            check_keys(op, map, &["appId", "opts", "selectPaths"])?;
            check_depot_opts(op, map)?;
            let a: SelectFilesArgs = decode(op, args)?;
            let tracked = Tracked::start(ctx, "original-file restore", &a.app_id);
            Ok(bridge_ops::select_files_with(
                ctx,
                &a,
                tracked.token(),
                &random_job_id,
            ))
        }
        "steaminstall_shared_redist" => {
            let map = one_object(op, args)?;
            check_keys(
                op,
                map,
                &[
                    "gameAppId",
                    "cacheSteamappsDir",
                    "optInDepotIds",
                    "allowLogon",
                ],
            )?;
            let a: RedistArgs = decode(op, args)?;
            let tracked = Tracked::start(ctx, "shared redist download", &a.game_app_id);
            redist::download_shared_redist_with(ctx, &a, tracked.token(), &random_job_id, &|_| {})
                .map_err(|e| e.message)
        }
        "steaminstall_uninstall_native" => {
            let map = one_object(op, args)?;
            check_keys(
                op,
                map,
                &[
                    "appId",
                    "mode",
                    "roots",
                    "bridgeAuthoritative",
                    "knownInstalls",
                    "protectedRoots",
                ],
            )?;
            if let Some(roots) = map.get("roots").and_then(Value::as_object) {
                check_keys(
                    op,
                    roots,
                    &["steamRoot", "bottleSteamappsRoot", "bridgeSteamappsRoot"],
                )?;
            }
            let a: UninstallArgs = decode(op, args)?;
            Ok(uninstall::uninstall_native(ctx, &a))
        }
        "steaminstall_update_native" => {
            let a: UpdateNativeArgs = decode_with(op, args, UpdateNativeArgs::decode)?;
            Ok(update_native::update_registered_game(ctx, settings, &a))
        }
        "steaminstall_update_prompt_answer" => {
            let a: AnswerArgs = decode_with(op, args, AnswerArgs::decode)?;
            Ok(update::update_prompt_answer(ctx, &a))
        }
        "steaminstall_update_prompt_plan" => {
            let a: PromptArgs = decode_with(op, args, PromptArgs::decode)?;
            Ok(update::update_prompt_plan(ctx, settings, &a))
        }
        "steaminstall_validate" => {
            let a: ValidateArgs = decode(op, args)?;
            let tracked = Tracked::start(ctx, "Steam verify", &a.app_id);
            validate::validate(ctx, &a, tracked.token())
        }
        "steaminstall_verify" => {
            let map = one_object(op, args)?;
            check_keys(op, map, &["appId", "opts", "installed"])?;
            check_depot_opts(op, map)?;
            if let Some(installed) = map.get("installed").and_then(Value::as_object) {
                check_keys(op, installed, &["buildid", "depots"])?;
                for depot in installed
                    .get("depots")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    let depot = depot.as_object().ok_or_else(|| bad_args(op))?;
                    check_keys(op, depot, &["depotId", "manifest", "size", "dlcAppId"])?;
                }
            }
            let a: VerifyArgs = decode(op, args)?;
            let tracked = Tracked::start(ctx, "bridge verify", &a.app_id);
            let out =
                bridge_ops::verify_installed_depots_with(ctx, &a, tracked.token(), &random_job_id);
            encode(op, &out)
        }
        _ => Err(format!("{op}:unknown-op")),
    }
}

/// Cancels every cancellable op in flight (not the native install runs, which
/// [`install::cancel_all`] cancels): the shell's sidecar-EOF and exit hooks call both. Answers how
/// many it cancelled.
pub fn cancel_all_tracked() -> usize {
    cancel_tracked_where(|_| true)
}

/// `steaminstall_read_acf_installdir`'s reply. A non-numeric app id answers `null` before any path is
/// built, as `read_acf_installed_depots` already does: the id goes into `appmanifest_<id>.acf`, so an
/// unchecked one could name a file outside `steamapps_dir` (90.1 SECURITY TF-19-2).
fn acf_installdir_reply(op: &str, a: &AcfArgs) -> Result<Value, String> {
    let dir = a.steamapps_dir(op)?;
    if !crate::select::js::is_digits(&a.app_id) {
        return Ok(Value::Null);
    }
    Ok(location::read_acf_installdir(dir, &a.app_id).map_or(Value::Null, Value::String))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_acf_installdir_read_answers_null_for_a_non_numeric_app_id() {
        let root = std::env::temp_dir().join(format!("gl-acf-installdir-{}", std::process::id()));
        let steamapps = root.join("steamapps");
        std::fs::create_dir_all(&steamapps).expect("mkdir");
        // A planted manifest outside steamapps that a traversing id would otherwise reach.
        std::fs::write(
            root.join("x.acf"),
            "\"AppState\"\n{\n\t\"appid\"\t\"1\"\n\t\"installdir\"\t\"Escaped\"\n}\n",
        )
        .expect("write");
        std::fs::write(
            steamapps.join("appmanifest_70.acf"),
            "\"AppState\"\n{\n\t\"appid\"\t\"70\"\n\t\"installdir\"\t\"Half-Life\"\n}\n",
        )
        .expect("write");
        let dir = steamapps.to_string_lossy().to_string();
        let args = |app_id: &str| AcfArgs {
            steamapps_dir: dir.clone(),
            app_id: app_id.to_string(),
        };
        assert_eq!(
            acf_installdir_reply("op", &args("70")),
            Ok(json!("Half-Life"))
        );
        for bad in ["/../../x", "../x", "", "7O", "70 "] {
            assert_eq!(
                acf_installdir_reply("op", &args(bad)),
                Ok(Value::Null),
                "{bad:?}"
            );
        }
        let _ = std::fs::remove_file(root.join("x.acf"));
        let _ = std::fs::remove_file(steamapps.join("appmanifest_70.acf"));
        let _ = std::fs::remove_dir(&steamapps);
        let _ = std::fs::remove_dir(&root);
    }

    #[test]
    fn ops_hold_the_twenty_three_channels() {
        assert_eq!(OPS.len(), 23);
        assert!(OPS.iter().all(|op| op.starts_with("steaminstall_")));
        // `sanitize_installdir` is not a channel: the TS keeps a sync pure twin (90.1-03 S9).
        assert!(!OPS.contains(&"steaminstall_sanitize_installdir"));
    }

    #[test]
    fn the_depot_opts_check_refuses_an_unknown_member_os_or_session_reason() {
        let ok = json!({ "opts": {
            "os": "windows",
            "targetSteamappsDir": "/b/steamapps",
            "installdir": "Game",
            "sessionReason": "original-restore",
            "oldGidByDepot": [["1", "2"]],
        }});
        assert!(check_depot_opts("op", ok.as_object().unwrap()).is_ok());
        for bad in [
            json!({ "opts": { "os": "windows", "extra": 1 } }),
            json!({ "opts": { "os": "amiga" } }),
            json!({ "opts": { "os": "windows", "sessionReason": "boot-probe" } }),
            json!({ "opts": { "os": "windows", "sessionReason": 1 } }),
            json!({ "opts": 1 }),
            json!({}),
        ] {
            assert_eq!(
                check_depot_opts("op", bad.as_object().unwrap()),
                Err("op:bad-args".to_string()),
                "{bad}"
            );
        }
    }

    #[test]
    fn the_helper_request_refuses_an_unknown_kind_or_member() {
        for bad in [
            json!({ "kind": "uninstall", "appId": "70" }),
            json!({ "kind": "install", "appId": "70", "extra": 1 }),
        ] {
            assert!(decode::<HelperRequestArgs>("op", &[bad]).is_err());
        }
        let ok: HelperRequestArgs = decode(
            "op",
            &[json!({ "kind": "move", "appId": "70", "libraryPath": "/l", "wait": true })],
        )
        .expect("decodes");
        assert!(matches!(ok.kind, HelperKind::Move));
    }

    #[test]
    fn nothing_tracked_cancels_nothing() {
        assert_eq!(cancel_tracked_app("no-such-app"), 0);
    }

    fn wait_for(what: &str, cond: impl Fn() -> bool) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !cond() {
            assert!(std::time::Instant::now() < deadline, "timed out: {what}");
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }

    #[test]
    fn a_tracked_op_is_cancelled_by_app_id_and_gone_after_it_drops() {
        let shutdown = Shutdown::new();
        let op = track_op(&shutdown, "shared redist run", "4242");
        assert!(!op.token().is_cancelled());
        // The same by-app cancel `steaminstall_cancel` makes, through the public helper.
        assert_eq!(cancel_tracked_app("4242"), 1);
        assert!(op.token().is_cancelled());
        // A cancelled op is not counted again; another app's op is not reached.
        assert_eq!(cancel_tracked_app("4242"), 0);
        drop(op);
        assert_eq!(cancel_tracked_app("4242"), 0);
    }

    #[test]
    fn a_tracked_op_that_is_dropped_is_no_longer_reached() {
        let shutdown = Shutdown::new();
        let op = track_op(&shutdown, "shared redist run", "4243");
        let other = track_op(&shutdown, "shared redist run", "4244");
        drop(op);
        assert_eq!(cancel_tracked_app("4243"), 0);
        assert!(!other.token().is_cancelled());
        assert_eq!(cancel_tracked_app("4244"), 1);
    }

    #[test]
    fn a_tracked_op_holds_the_install_op_registrant_and_a_quit_cancels_it() {
        let shutdown = Shutdown::new();
        let op = track_op(&shutdown, "shared redist run", "4245");
        assert!(!op.token().is_cancelled());
        // The drain cancels the shutdown token and names what is still running: the op.
        assert_eq!(
            shutdown.drain(std::time::Duration::from_millis(50)),
            vec![SHUTDOWN_NAME]
        );
        wait_for("the shutdown watch to cancel the op", || {
            op.token().is_cancelled()
        });
        drop(op);
        assert!(shutdown
            .drain(std::time::Duration::from_millis(50))
            .is_empty());
        assert_eq!(cancel_tracked_app("4245"), 0);
    }

    #[test]
    fn ops_are_sorted_and_unique() {
        let mut sorted = OPS.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted, OPS);
    }

    #[test]
    fn an_unknown_op_and_a_missing_context_answer_fixed_words() {
        let settings = UpdateSettings::default();
        assert_eq!(
            dispatch("steaminstall_nope", None, &settings, &[]),
            Err("steaminstall_nope:unknown-op".to_string())
        );
        assert_eq!(
            dispatch("steaminstall_install", None, &settings, &[json!({})]),
            Err(NOT_READY.to_string())
        );
    }

    #[test]
    fn strings_are_counted_in_utf16_units_like_zod() {
        // One astral character is two UTF-16 units and four bytes: zod counts two.
        let astral = "\u{1F600}";
        assert_eq!(utf16_len(astral), 2);
        let at_bound = astral.repeat(ID_MAX / 2);
        let over = format!("{at_bound}x");
        assert!(bounded(
            &json!({ "appId": at_bound }),
            Bound::Text,
            false,
            0
        ));
        assert!(!bounded(&json!({ "appId": over }), Bound::Text, false, 0));
    }

    #[test]
    fn a_path_member_takes_the_path_bound_and_text_the_text_bound() {
        let long = "a".repeat(TEXT_MAX + 1);
        assert!(bounded(&json!({ "path": long }), Bound::Text, false, 0));
        assert!(!bounded(&json!({ "os": long }), Bound::Text, false, 0));
        // Inside a passed-through member every string takes the path bound.
        assert!(bounded(
            &json!({ "installArgs": { "anything": long } }),
            Bound::Text,
            false,
            0
        ));
        let too_long = "a".repeat(PATH_MAX + 1);
        assert!(!bounded(
            &json!({ "installArgs": { "path": too_long } }),
            Bound::Text,
            false,
            0
        ));
    }

    #[test]
    fn lists_and_nesting_are_bounded() {
        let many: Vec<Value> = (0..=LIST_MAX).map(|_| json!(1)).collect();
        assert!(!bounded(&json!({ "x": many }), Bound::Text, false, 0));
        let mut deep = json!(1);
        for _ in 0..=DEPTH_MAX {
            deep = json!([deep]);
        }
        assert!(!bounded(&deep, Bound::Text, false, 0));
    }

    #[test]
    fn a_payload_that_is_not_one_object_is_bad_args() {
        for args in [vec![], vec![json!(1)], vec![json!({}), json!({})]] {
            assert_eq!(
                one_object("steaminstall_install", &args).map(|_| ()),
                Err("steaminstall_install:bad-args".to_string())
            );
        }
    }

    #[test]
    fn install_refuses_an_unknown_member_and_an_unknown_os() {
        for bad in [
            json!({ "appId": "70", "os": "macos", "extra": 1 }),
            json!({ "appId": "70", "os": "amiga" }),
            json!({ "os": "macos" }),
        ] {
            assert!(decode_with("steaminstall_install", &[bad], InstallOpArgs::decode).is_err());
        }
        let ok: InstallOpArgs = decode_with(
            "steaminstall_install",
            &[json!({ "appId": "70", "os": "macos", "installArgs": { "path": "/x" } })],
            InstallOpArgs::decode,
        )
        .expect("decodes");
        assert_eq!(ok.app_id, "70");
    }
}
