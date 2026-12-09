//! Op table for the shell. Every op takes one JSON object (camelCase, `deny_unknown_fields`) and answers a
//! camelCase JSON value; `Err` is only a bad-args (`{op}:bad-args`), an unknown op, a missing owner
//! (`{op}:no-owner`), a wrong thread (`{op}:wrong-thread`) or a panic (`{op}:panic`), the conventions of
//! `gamelib_steampoll::dispatch`.
//!
//! Arguments are validated before any state is touched (V5, T-89-19): an appId is one to ten ASCII
//! digits, every string and list has a bound, and an unknown field is refused. Checking comes before the
//! owner is looked up, so a bad call answers bad-args whether or not an owner is installed.
//!
//! Every write op answers `{ rev, entry }` (or the reply struct of its own group): the owner's `rev`
//! after the op and the entry it left, so the TS mirror can apply the reply before the call resolves
//! (D-02). A reply that carries entries (a Refresh, a reconcile) carries them whole, in order.
//!
//! Threading: the shell calls `dispatch` on a worker thread, never from inside a tokio runtime. An async
//! op (`steamlib_reconcile`) blocks on the runtime the owner was opened on, which must be a multi-thread
//! runtime, and answers `{op}:wrong-thread` when called from inside one.
//!
//! The wire is `serde_json::Value`, whose objects sort their keys, so an entry that arrives from the
//! sidecar (a Refresh, an enrichment) has its keys in key order, not the order the TS built them in. The
//! order the owner writes `steam_library.json` in is the owner's own from then on.

use gamelib_steampoll::acf_state::{AcfUpdateFields, PollRoots};
use gamelib_store::json::Json;
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::groups::{AcfSource, InstallFields, ResumeOp};
use crate::mac_arch::MacArch;
use crate::owner::{OpReply, Owner};
use crate::persist::PersistClass;
use crate::reconcile::{ReconcileInput, ReconcileMode, ReconcileReply};
use crate::refresh::{RefreshInput, RefreshReply};
use crate::session::{bridge_app_id, BridgeFailedOp, BridgeRunningOp, NativeOp, SessionReply};
use crate::updates::{PicsInput, UpdateEstimate, UpdateKind, UpdateObservation, UpdateReply};

/// Ops reachable by name, from the shell's rustInvoke arms or an in-process caller. Keep sorted.
///
/// Not every op is a rustInvoke channel: `steamlib_apply_refresh` (90-19) is reached only in process from
/// `gamelib-steamsvc`, and `steamlib_resume`, `steamlib_update_needs_pics`, `steamlib_update_observe` and
/// `steamlib_update_set_estimate` (90.2-26) only from `gamelib-steaminstall`. `steamLibChannelParity.test.ts` names
/// them as retired channels.
pub const OPS: &[&str] = &[
    "steamlib_apply_enrichment",
    "steamlib_apply_refresh",
    "steamlib_bridge_failed",
    "steamlib_bridge_installed", // retired as a rustInvoke channel (95.2-16), kept for in-process callers: the bridge install op's `OwnerInstallLibrary`; see RETIRED_OPS in steamLibChannelParity.test.ts
    "steamlib_bridge_running",
    "steamlib_bridge_uninstalled", // retired as a rustInvoke channel (95-21), kept for in-process callers: see RETIRED_OPS in steamLibChannelParity.test.ts
    "steamlib_install_clear",
    "steamlib_install_set",
    "steamlib_mac_arch",
    "steamlib_reconcile",
    "steamlib_resume",
    "steamlib_session_native",
    "steamlib_snapshot",
    "steamlib_uninstall_observe",
    "steamlib_update_invalidate", // retired as a rustInvoke channel (95.3-20), kept for in-process callers: the bridge update's `MaintenanceLibrary` and its finish; see RETIRED_OPS in steamLibChannelParity.test.ts
    "steamlib_update_needs_pics",
    "steamlib_update_observe",
    "steamlib_update_set_estimate",
];

/// The longest path the wire accepts (the zod schema's bound).
pub const MAX_PATH_LEN: usize = 65_536;
/// The longest size, build or title string the wire accepts.
pub const MAX_SHORT_LEN: usize = 256;
/// The most entries one Refresh, and the most appIds one list, carries.
pub const MAX_ENTRIES: usize = 20_000;
/// The largest token a JS number holds exactly (`Number.MAX_SAFE_INTEGER`).
pub const MAX_TOKEN: u64 = 9_007_199_254_740_991;

/// The process-wide facade: the one owner the shell installs at boot.
pub mod facade {
    use std::sync::Mutex;

    use crate::owner::Owner;

    static SLOT: Mutex<Option<Owner>> = Mutex::new(None);

    fn slot() -> std::sync::MutexGuard<'static, Option<Owner>> {
        SLOT.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Installs the owner once per process. `false` when one is already installed.
    pub fn install(owner: Owner) -> bool {
        let mut slot = slot();
        if slot.is_some() {
            return false;
        }
        *slot = Some(owner);
        true
    }

    /// The installed owner (a cheap clone), `None` before `install`.
    pub fn current() -> Option<Owner> {
        slot().clone()
    }

    /// Replaces any installed owner (tests).
    pub fn install_for_test(owner: Owner) {
        *slot() = Some(owner);
    }

    /// Drops the installed owner (tests).
    pub fn reset_for_test() {
        *slot() = None;
    }
}

fn bad_args(op: &str) -> String {
    format!("{op}:bad-args")
}

fn parse<T: DeserializeOwned>(op: &str, args: &[Value]) -> Result<T, String> {
    let first = args.first().ok_or_else(|| bad_args(op))?;
    serde_json::from_value(first.clone()).map_err(|_| bad_args(op))
}

fn out<T: serde::Serialize>(op: &str, v: T) -> Result<Value, String> {
    serde_json::to_value(v).map_err(|_| format!("{op}:serialize"))
}

fn owner_for(op: &str) -> Result<Owner, String> {
    facade::current().ok_or_else(|| format!("{op}:no-owner"))
}

/// `^\d{1,10}$`.
fn numeric_app_id(op: &str, app_id: &str) -> Result<(), String> {
    if (1..=10).contains(&app_id.len()) && app_id.bytes().all(|b| b.is_ascii_digit()) {
        Ok(())
    } else {
        Err(bad_args(op))
    }
}

/// A list of appIds, each valid, no longer than [`MAX_ENTRIES`].
fn app_id_list(op: &str, ids: &[String]) -> Result<(), String> {
    if ids.len() > MAX_ENTRIES {
        return Err(bad_args(op));
    }
    ids.iter().try_for_each(|id| numeric_app_id(op, id))
}

/// A string no longer than `max` characters.
fn bounded(op: &str, text: &str, max: usize) -> Result<(), String> {
    if text.chars().count() <= max {
        Ok(())
    } else {
        Err(bad_args(op))
    }
}

fn roots_ok(op: &str, roots: &PollRoots) -> Result<(), String> {
    bounded(op, &roots.steam_root, MAX_PATH_LEN)?;
    for root in [&roots.bottle_steamapps_root, &roots.bridge_steamapps_root]
        .into_iter()
        .flatten()
    {
        bounded(op, root, MAX_PATH_LEN)?;
    }
    Ok(())
}

fn json_list(entries: &[Json]) -> Vec<Value> {
    entries.iter().map(Json::to_value).collect()
}

/// `{ rev, entry }`: the owner's `rev` after the op and the entry it left (`null` when the owner holds
/// none).
fn op_reply(reply: OpReply) -> Value {
    json!({
        "rev": reply.rev,
        "entry": reply.entry.map(|e| e.to_value()).unwrap_or(Value::Null),
    })
}

fn refresh_reply(reply: RefreshReply) -> Value {
    json!({
        "rev": reply.rev,
        "upserts": json_list(&reply.upserts),
        "removed": reply.removed,
        "needsReconcile": reply.needs_reconcile,
    })
}

fn reconcile_reply(reply: ReconcileReply) -> Value {
    json!({
        "rev": reply.rev,
        "upserts": json_list(&reply.upserts),
        "surfaced": reply.surfaced,
        "flippedNative": reply.flipped_native,
        "complete": reply.complete,
        "skipped": reply.skipped,
    })
}

fn session_reply(reply: SessionReply) -> Value {
    json!({
        "rev": reply.rev,
        "inFlight": reply.in_flight,
        "aborted": reply.aborted,
        "bridgeFailed": reply.bridge_failed,
    })
}

fn update_reply(op: &str, reply: UpdateReply) -> Result<Value, String> {
    Ok(json!({
        "rev": reply.rev,
        "appId": reply.app_id,
        "state": out(op, reply.state)?,
    }))
}

/// The `source` a wire call names.
#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum WireSource {
    Native,
    Bottle,
    Bridge,
}

impl From<WireSource> for AcfSource {
    fn from(source: WireSource) -> AcfSource {
        match source {
            WireSource::Native => AcfSource::Native,
            WireSource::Bottle => AcfSource::Bottle,
            WireSource::Bridge => AcfSource::Bridge,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct EmptyArgs {}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct AppOnly {
    app_id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct InstallSetArgs {
    app_id: String,
    install_path: String,
    size_on_disk: String,
    #[serde(default)]
    buildid: Option<String>,
    source: WireSource,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct BridgeInstalledArgs {
    app_id: String,
    install_path: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct UninstallObserveArgs {
    app_id: String,
    source: WireSource,
    roots: PollRoots,
    /// The TS decides `isBridgeAuthoritativeForInstallState` (the allowlist is its); `false` when absent.
    #[serde(default)]
    bridge_authoritative: bool,
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "camelCase")]
enum WireResumeOp {
    MarkStarted,
    Clear,
    MarkIncomplete,
    ClearPending,
    Surface,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ResumeArgs {
    app_id: String,
    op: WireResumeOp,
    #[serde(default)]
    target_steamapps_dir: Option<String>,
    #[serde(default)]
    installdir: Option<String>,
    #[serde(default)]
    installed_at_start: Option<bool>,
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "camelCase")]
enum WireReconcileMode {
    Boot,
    Focus,
    AfterRefresh,
    RestoreLocal,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ReconcileArgs {
    roots: PollRoots,
    mode: WireReconcileMode,
    /// The appIds a Refresh inserted (required for `afterRefresh`); for the other modes, the only appIds to diff.
    #[serde(default)]
    app_ids: Option<Vec<String>>,
    in_flight: Vec<String>,
    /// The bridge allowlist is TS state the owner cannot see (89-09).
    #[serde(default)]
    bridge_allowlist: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ApplyRefreshArgs {
    entries: Vec<Value>,
    synced_at_ms: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ApplyEnrichmentArgs {
    app_id: String,
    game: Value,
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "camelCase")]
enum WireMacArchOp {
    Check,
    Verdict,
    SeedKnownFix,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct MacArchArgs {
    app_id: String,
    op: WireMacArchOp,
    #[serde(default)]
    source: Option<WireSource>,
    #[serde(default)]
    verdict: Option<String>,
    #[serde(default)]
    says_mac32: Option<bool>,
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum WireSessionOp {
    Begin,
    End,
    Aborted,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SessionNativeArgs {
    app_id: String,
    token: u64,
    op: WireSessionOp,
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum WireBridgeFailedOp {
    Mark,
    Clear,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct BridgeFailedArgs {
    app_id: String,
    op: WireBridgeFailedOp,
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum WireBridgeRunningOp {
    Set,
    Clear,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct BridgeRunningArgs {
    app_id: String,
    op: WireBridgeRunningOp,
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "camelCase")]
enum WirePicsOutcome {
    NotAsked,
    Answer,
    Failed,
    Timeout,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct WirePics {
    outcome: WirePicsOutcome,
    /// `apps[appId].appinfo.depots.branches` for the app, when the call answered with one.
    #[serde(default)]
    branches: Option<Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct UpdateObserveArgs {
    app_id: String,
    kind: UpdateKind,
    /// `null` is a bridge app whose bridge bottle holds it and whose ACF did not read. The key is
    /// required: `Option::deserialize` stops serde from defaulting a missing one to `None`.
    #[serde(deserialize_with = "Option::deserialize")]
    candidate: Option<AcfUpdateFields>,
    pics: WirePics,
    steam_not_running: bool,
    force: bool,
    now_ms: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct WireEstimate {
    target_build: String,
    download_bytes: u64,
    peak_bytes: u64,
    old_manifest_available: bool,
    computed_at: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct UpdateSetEstimateArgs {
    app_id: String,
    estimate: WireEstimate,
}

/// Validates an observation and builds the owner's input.
fn observation(op: &str, a: UpdateObserveArgs) -> Result<UpdateObservation, String> {
    numeric_app_id(op, &a.app_id)?;
    if let Some(c) = &a.candidate {
        bounded(op, &c.steamapps_dir, MAX_PATH_LEN)?;
        bounded(op, &c.buildid, MAX_SHORT_LEN)?;
        if let Some(target) = &c.target_build_id {
            bounded(op, target, MAX_SHORT_LEN)?;
        }
        if let Some(beta) = &c.beta_key {
            bounded(op, beta, MAX_SHORT_LEN)?;
        }
    }
    let pics = match a.pics.outcome {
        WirePicsOutcome::NotAsked => PicsInput::NotAsked,
        WirePicsOutcome::Failed => PicsInput::Failed,
        WirePicsOutcome::Timeout => PicsInput::Timeout,
        WirePicsOutcome::Answer => PicsInput::Answer {
            branches: a.pics.branches,
        },
    };
    Ok(UpdateObservation {
        app_id: a.app_id,
        kind: a.kind,
        candidate: a.candidate,
        pics,
        steam_not_running: a.steam_not_running,
        force: a.force,
        now_ms: a.now_ms,
    })
}

/// Runs `fut` on the runtime the owner was opened on, from a worker thread.
fn block_on_owner<F: std::future::Future>(
    op: &str,
    owner: &Owner,
    fut: F,
) -> Result<F::Output, String> {
    if tokio::runtime::Handle::try_current().is_ok() {
        return Err(format!("{op}:wrong-thread"));
    }
    Ok(owner.runtime_handle().block_on(fut))
}

fn run_op(op: &str, args: &[Value]) -> Result<Value, String> {
    match op {
        "steamlib_apply_enrichment" => {
            let a: ApplyEnrichmentArgs = parse(op, args)?;
            numeric_app_id(op, &a.app_id)?;
            if !a.game.is_object() {
                return Err(bad_args(op));
            }
            let owner = owner_for(op)?;
            Ok(op_reply(
                owner.apply_enrichment(&a.app_id, Json::from(a.game)),
            ))
        }
        "steamlib_apply_refresh" => {
            let a: ApplyRefreshArgs = parse(op, args)?;
            if a.entries.len() > MAX_ENTRIES {
                return Err(bad_args(op));
            }
            let owner = owner_for(op)?;
            let entries = a.entries.into_iter().map(Json::from).collect();
            Ok(refresh_reply(owner.apply_refresh(RefreshInput {
                entries,
                synced_at_ms: a.synced_at_ms,
            })))
        }
        "steamlib_bridge_failed" => {
            let a: BridgeFailedArgs = parse(op, args)?;
            numeric_app_id(op, &a.app_id)?;
            let owner = owner_for(op)?;
            let which = match a.op {
                WireBridgeFailedOp::Mark => BridgeFailedOp::Mark,
                WireBridgeFailedOp::Clear => BridgeFailedOp::Clear,
            };
            Ok(session_reply(owner.bridge_failed(&a.app_id, which)))
        }
        "steamlib_bridge_installed" => {
            let a: BridgeInstalledArgs = parse(op, args)?;
            numeric_app_id(op, &a.app_id)?;
            bounded(op, &a.install_path, MAX_PATH_LEN)?;
            let owner = owner_for(op)?;
            Ok(op_reply(owner.bridge_installed(
                &a.app_id,
                &a.install_path,
                PersistClass::Coalesced,
            )))
        }
        "steamlib_bridge_running" => {
            // Ruling 5: the TS writes the union of its two bridge tables here after each change. The owner refuses 0
            // and an appId past `u32::MAX` as well as a non-numeric one (T-90.2-15).
            let a: BridgeRunningArgs = parse(op, args)?;
            numeric_app_id(op, &a.app_id)?;
            bridge_app_id(&a.app_id).ok_or_else(|| bad_args(op))?;
            let owner = owner_for(op)?;
            let which = match a.op {
                WireBridgeRunningOp::Set => BridgeRunningOp::Set,
                WireBridgeRunningOp::Clear => BridgeRunningOp::Clear,
            };
            let running = owner
                .bridge_running(&a.app_id, which)
                .ok_or_else(|| bad_args(op))?;
            Ok(json!({ "appId": a.app_id, "running": running }))
        }
        "steamlib_bridge_uninstalled" => {
            let a: AppOnly = parse(op, args)?;
            numeric_app_id(op, &a.app_id)?;
            let owner = owner_for(op)?;
            Ok(op_reply(
                owner.bridge_uninstalled(&a.app_id, PersistClass::Coalesced),
            ))
        }
        "steamlib_install_clear" => {
            let a: AppOnly = parse(op, args)?;
            numeric_app_id(op, &a.app_id)?;
            let owner = owner_for(op)?;
            Ok(op_reply(
                owner.install_clear(&a.app_id, PersistClass::Coalesced),
            ))
        }
        "steamlib_install_set" => {
            let a: InstallSetArgs = parse(op, args)?;
            numeric_app_id(op, &a.app_id)?;
            bounded(op, &a.install_path, MAX_PATH_LEN)?;
            bounded(op, &a.size_on_disk, MAX_SHORT_LEN)?;
            if let Some(buildid) = &a.buildid {
                bounded(op, buildid, MAX_SHORT_LEN)?;
            }
            let owner = owner_for(op)?;
            let fields = InstallFields {
                install_path: a.install_path,
                size_on_disk: a.size_on_disk,
                buildid: a.buildid,
                source: a.source.into(),
            };
            Ok(op_reply(owner.install_set(
                &a.app_id,
                &fields,
                PersistClass::Coalesced,
            )))
        }
        "steamlib_mac_arch" => {
            let a: MacArchArgs = parse(op, args)?;
            numeric_app_id(op, &a.app_id)?;
            match a.op {
                WireMacArchOp::Check => {
                    let owner = owner_for(op)?;
                    let source = a.source.map_or(AcfSource::Native, AcfSource::from);
                    let needed =
                        owner.mac_arch_check_needed(&a.app_id, source, owner.host_platform());
                    Ok(json!({ "needed": needed }))
                }
                WireMacArchOp::Verdict => {
                    let verdict = a
                        .verdict
                        .as_deref()
                        .and_then(MacArch::parse)
                        .ok_or_else(|| bad_args(op))?;
                    let owner = owner_for(op)?;
                    Ok(op_reply(owner.apply_mac_arch_verdict(&a.app_id, verdict)))
                }
                WireMacArchOp::SeedKnownFix => {
                    let says_mac32 = a.says_mac32.ok_or_else(|| bad_args(op))?;
                    let owner = owner_for(op)?;
                    Ok(op_reply(owner.seed_known_fix(&a.app_id, says_mac32)))
                }
            }
        }
        "steamlib_reconcile" => {
            let a: ReconcileArgs = parse(op, args)?;
            roots_ok(op, &a.roots)?;
            app_id_list(op, &a.in_flight)?;
            app_id_list(op, &a.bridge_allowlist)?;
            let mut only = None;
            let mode = match a.mode {
                WireReconcileMode::AfterRefresh => {
                    let ids = a.app_ids.ok_or_else(|| bad_args(op))?;
                    app_id_list(op, &ids)?;
                    ReconcileMode::AfterRefresh { app_ids: ids }
                }
                other => {
                    // The list scopes the diff of a boot, focus or restore-local pass (89-17).
                    if let Some(ids) = a.app_ids {
                        app_id_list(op, &ids)?;
                        only = Some(ids);
                    }
                    match other {
                        WireReconcileMode::Boot => ReconcileMode::Boot,
                        WireReconcileMode::Focus => ReconcileMode::Focus,
                        _ => ReconcileMode::RestoreLocal,
                    }
                }
            };
            let owner = owner_for(op)?;
            let input = ReconcileInput {
                roots: a.roots,
                mode,
                in_flight: a.in_flight,
                bridge_allowlist: a.bridge_allowlist,
                only,
            };
            let reply = block_on_owner(op, &owner, owner.reconcile(input))?;
            Ok(reconcile_reply(reply))
        }
        "steamlib_resume" => {
            let a: ResumeArgs = parse(op, args)?;
            numeric_app_id(op, &a.app_id)?;
            for text in [&a.target_steamapps_dir, &a.installdir]
                .into_iter()
                .flatten()
            {
                bounded(op, text, MAX_PATH_LEN)?;
            }
            let resume = match a.op {
                WireResumeOp::MarkStarted => ResumeOp::MarkStarted {
                    target_steamapps_dir: a.target_steamapps_dir.ok_or_else(|| bad_args(op))?,
                    installdir: a.installdir.ok_or_else(|| bad_args(op))?,
                    installed_at_start: a.installed_at_start.unwrap_or(false),
                },
                WireResumeOp::Clear => ResumeOp::Clear,
                WireResumeOp::MarkIncomplete => ResumeOp::MarkIncomplete,
                WireResumeOp::ClearPending => ResumeOp::ClearPending,
                WireResumeOp::Surface => ResumeOp::Surface,
            };
            let owner = owner_for(op)?;
            Ok(op_reply(owner.resume(&a.app_id, resume)))
        }
        "steamlib_session_native" => {
            let a: SessionNativeArgs = parse(op, args)?;
            numeric_app_id(op, &a.app_id)?;
            // A run token is positive and a JS number's safe integer.
            if a.token == 0 || a.token > MAX_TOKEN {
                return Err(bad_args(op));
            }
            let owner = owner_for(op)?;
            let which = match a.op {
                WireSessionOp::Begin => NativeOp::Begin,
                WireSessionOp::End => NativeOp::End,
                WireSessionOp::Aborted => NativeOp::Aborted,
            };
            Ok(session_reply(
                owner.session_native(&a.app_id, a.token, which),
            ))
        }
        "steamlib_snapshot" => {
            // The object is optional: `[]` and `[{}]` both mean no arguments.
            match args.first() {
                None | Some(Value::Null) => {}
                Some(_) => {
                    let _: EmptyArgs = parse(op, args)?;
                }
            }
            Ok(owner_for(op)?.snapshot().to_value())
        }
        "steamlib_uninstall_observe" => {
            let a: UninstallObserveArgs = parse(op, args)?;
            numeric_app_id(op, &a.app_id)?;
            roots_ok(op, &a.roots)?;
            let owner = owner_for(op)?;
            Ok(op_reply(owner.uninstall_observe(
                &a.app_id,
                a.source.into(),
                &a.roots,
                a.bridge_authoritative,
            )))
        }
        "steamlib_update_invalidate" => {
            let a: AppOnly = parse(op, args)?;
            numeric_app_id(op, &a.app_id)?;
            update_reply(op, owner_for(op)?.update_invalidate(&a.app_id))
        }
        "steamlib_update_needs_pics" => {
            let a: UpdateObserveArgs = parse(op, args)?;
            let obs = observation(op, a)?;
            Ok(json!({ "needsPics": owner_for(op)?.update_needs_pics(&obs) }))
        }
        "steamlib_update_observe" => {
            let a: UpdateObserveArgs = parse(op, args)?;
            let obs = observation(op, a)?;
            update_reply(op, owner_for(op)?.update_observe(&obs))
        }
        "steamlib_update_set_estimate" => {
            let a: UpdateSetEstimateArgs = parse(op, args)?;
            numeric_app_id(op, &a.app_id)?;
            bounded(op, &a.estimate.target_build, MAX_SHORT_LEN)?;
            let estimate = UpdateEstimate {
                target_build: a.estimate.target_build,
                download_bytes: a.estimate.download_bytes,
                peak_bytes: a.estimate.peak_bytes,
                old_manifest_available: a.estimate.old_manifest_available,
                computed_at: a.estimate.computed_at,
            };
            update_reply(op, owner_for(op)?.update_set_estimate(&a.app_id, estimate))
        }
        _ => Err(format!("{op}:unknown-op")),
    }
}

/// Runs `op` on the owner the shell installed. Never panics: a panic in an op is `{op}:panic`.
pub fn dispatch(op: &str, args: &[Value]) -> Result<Value, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run_op(op, args)))
        .unwrap_or_else(|_| Err(format!("{op}:panic")))
}
