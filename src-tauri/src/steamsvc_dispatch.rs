//! The Steam services in the shell (Phase 90, plan 14, SC2, D-10, D-19): the production ports under
//! `gamelib-steamsvc`, the `steamsvc_*` rustInvoke channels, the boot jobs and the exit hooks.
//!
//! There is NO sidecar fallback for these channels: a call before [`install_steamsvc`] ran answers
//! `steamsvc:not-ready`, never a TS path. Handlers run on the rustInvoke worker thread (never a tokio thread) and
//! drive the crate's futures with `gamelib_steamcm::asyncapi::block_on`, which refuses from inside a runtime
//! instead of blocking a worker (P-06).
//!
//! T-28-04: nothing here formats a token, password, guard code, key or argument into a log line. A handler logs
//! its channel and its outcome word only, and no channel takes or returns a refresh token (T-90-42): the token
//! stays in the crate's `CachedToken` and the CM port, which read the Keychain slot through
//! [`crate::steam_secrets`].

use super::*;
use gamelib_core::clock::SystemClock;
use gamelib_core::shutdown::global;
use gamelib_steamcm::asyncapi;
use gamelib_steamlib::dispatch::facade;
use gamelib_steamlib::groups::AcfSource;
use gamelib_steamlib::mac_arch::MacArch;
use gamelib_steamlib::owner::HostPlatform;
use gamelib_steamlib::reconcile::{ReconcileInput, ReconcileReply};
use gamelib_steamlib::refresh::{RefreshInput, RefreshReply};
use gamelib_steamsvc::client_setup::{ClientPlatform, SteamPathSetting};
use gamelib_steamsvc::cm::SteamCmPort;
use gamelib_steamsvc::ports::{
    ConfigPort, HelperExit, OwnerPort, PortFuture, SignInChange, SignInSink, SpawnPort,
};
use gamelib_steamsvc::refresh::{RefreshCall, RefreshHost};
use gamelib_steamsvc::services::{self, ClientConfig, Services, ServicesConfig};
use gamelib_steamsvc::trigger::SteamAuthTrigger;
use gamelib_store::host::{Store, StoreHost};
use gamelib_store::json::Json;
use gamelib_store::table::row_for_key;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// The row of the Steam account document (`steam_store/config.json`).
const CONFIG_ROW: &str = "steam_store/config";
/// The row of the Steam metadata cache (`store_cache/steam_metadata.json`).
const METADATA_ROW: &str = "store_cache/steam_metadata";

/// The `steam_store/config.json` document over the shell's store host. A change applies with origin Rust, so the
/// sidecar's mirror and the renderer hear it (`Store::set` and `Store::remove` apply as `Origin::Rust`). Setting
/// the value a key already holds writes nothing.
pub(crate) struct ShellConfigPort {
    store: Arc<Store>,
}

impl ConfigPort for ShellConfigPort {
    fn get(&self, key: &str) -> Option<Json> {
        self.store.get(key)
    }

    fn set(&self, key: &str, value: Json) -> Result<(), String> {
        self.store
            .set(key, value)
            .map_err(|e| format!("steamsvc:config-set:{}", e.kind()))
    }

    fn delete(&self, key: &str) -> Result<(), String> {
        self.store
            .remove(key)
            .map(|_| ())
            .map_err(|e| format!("steamsvc:config-delete:{}", e.kind()))
    }
}

/// What the services tell the sign-in probe owner. Labels only: nothing here carries a token, an account name or
/// a SteamID.
pub(crate) struct ShellSignInSink;

impl SignInSink for ShellSignInSink {
    fn changed(&self, change: SignInChange) {
        shell_eprintln!("[shell] steamsvc sign-in change: {}", sign_in_label(change));
    }
}

/// The label of one change, for the log line.
fn sign_in_label(change: SignInChange) -> &'static str {
    match change {
        SignInChange::SignedIn => "signedIn",
        SignInChange::SignedOut => "signedOut",
        SignInChange::Verdict(_) => "verdict",
    }
}

/// The 89 owner behind the services' [`OwnerPort`]. It looks the owner up on every call, so a service built
/// before the owner existed still reaches it, and answers a refusal (apply) or nothing (reads) when there is none.
pub(crate) struct ShellOwnerPort;

/// The `(appId, installPath)` pairs the arch check runs for: an app with an active install poll is skipped (the
/// poll runs the same check on its own `installed` tick, so one prompt, never two), and so is one with no install
/// path. Order follows `app_ids`.
fn arch_targets(
    app_ids: &[String],
    active_polls: &HashSet<String>,
    games: &[Json],
) -> Vec<(String, String)> {
    let mut targets = Vec::new();
    for app_id in app_ids {
        if active_polls.contains(app_id) {
            continue;
        }
        let path = games
            .iter()
            .find(|g| gamelib_steamlib::entry::app_id_of(g) == Some(app_id.as_str()))
            .and_then(|g| g.get("install"))
            .and_then(|install| install.get("install_path"))
            .and_then(Json::as_str)
            .filter(|p| !p.is_empty());
        if let Some(path) = path {
            targets.push((app_id.clone(), path.to_string()));
        }
    }
    targets
}

/// The appIds with an install poll running, out of a `steampoll_status` answer.
fn active_install_ids(status: &Value) -> HashSet<String> {
    status["installs"]
        .as_array()
        .map(|installs| {
            installs
                .iter()
                .filter_map(|i| i["appId"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

impl OwnerPort for ShellOwnerPort {
    fn apply_refresh(&self, input: RefreshInput) -> Result<RefreshReply, String> {
        match facade::current() {
            Some(owner) => OwnerPort::apply_refresh(&owner, input),
            None => Err("steamsvc:no-owner".to_string()),
        }
    }

    fn reconcile(&self, input: ReconcileInput) -> PortFuture<'_, ReconcileReply> {
        Box::pin(async move {
            match facade::current() {
                Some(owner) => OwnerPort::reconcile(&owner, input).await,
                // No owner: nothing was diffed, so nothing was touched.
                None => ReconcileReply {
                    rev: 0,
                    upserts: Vec::new(),
                    surfaced: Vec::new(),
                    flipped_native: Vec::new(),
                    complete: false,
                    skipped: true,
                },
            }
        })
    }

    fn synced_at(&self) -> Option<u64> {
        facade::current().and_then(|owner| OwnerPort::synced_at(&owner))
    }

    fn game_ids(&self) -> Vec<String> {
        facade::current().map_or_else(Vec::new, |owner| OwnerPort::game_ids(&owner))
    }

    fn games(&self) -> Vec<Json> {
        facade::current().map_or_else(Vec::new, |owner| OwnerPort::games(&owner))
    }

    fn metadata_store(&self, app_id: &str) -> Option<Json> {
        facade::current().and_then(|owner| OwnerPort::metadata_store(&owner, app_id))
    }

    /// `verifyFlippedNative`: on a Mac, for each native install a reconcile just found, skip the apps with an
    /// active install poll, then ask the owner whether a Mach-O check is worth running, run steampoll's probe and
    /// hand the verdict to the owner. The bare [`Owner`] cannot read the poll status, so this wraps it (90-13).
    /// Never fails: a read that cannot be made says nothing about the install, and the next focus reconcile retries.
    fn verify_flipped_native(&self, app_ids: Vec<String>) -> PortFuture<'_, ()> {
        Box::pin(async move {
            let Some(owner) = facade::current() else {
                return;
            };
            if owner.host_platform() != HostPlatform::Mac || app_ids.is_empty() {
                return;
            }
            let active = match gamelib_steampoll::dispatch("steampoll_status", &[]) {
                Ok(status) => active_install_ids(&status),
                Err(_) => {
                    shell_eprintln!(
                        "[shell] steamsvc: the install poll status read failed; skipping the arch check"
                    );
                    return;
                }
            };
            let runner = gamelib_proc::runner::ProcRunner::helper("steam-mac-arch");
            for (app_id, install_path) in arch_targets(&app_ids, &active, &owner.snapshot().games) {
                if !owner.mac_arch_check_needed(&app_id, AcfSource::Native, HostPlatform::Mac) {
                    continue;
                }
                let verdict = gamelib_steampoll::mac_arch::mac_arch_verdict(
                    &runner,
                    gamelib_steampoll::profile::Platform::current(),
                    gamelib_steampoll::acf_state::AcfSource::Native,
                    Path::new(&install_path),
                )
                .await
                .and_then(|v| MacArch::parse(v.as_str()));
                match verdict {
                    Some(verdict) => {
                        owner.apply_mac_arch_verdict(&app_id, verdict);
                    }
                    None => shell_eprintln!(
                        "[shell] steamsvc: arch check inconclusive for appId {app_id}; mac_arch left unchanged"
                    ),
                }
            }
        })
    }
}

/// The spawner and downloader the client setup uses. Task 3 of 90-14 fills the helper spawn and the download.
pub(crate) struct ShellSpawnPort {
    host: Arc<dyn native_router::NativeHost>,
}

impl SpawnPort for ShellSpawnPort {
    fn open_url(&self, url: &str) -> Result<(), String> {
        native_handlers::open_external_url(&self.host, url.to_string())
    }

    fn spawn_helper<'a>(
        &'a self,
        _program: &'a str,
        _argv: &'a [String],
    ) -> PortFuture<'a, Result<HelperExit, String>> {
        Box::pin(async { Err("steamsvc:spawn-unavailable".to_string()) })
    }

    fn download<'a>(
        &'a self,
        _url: &'a str,
        _dest: &'a Path,
        _progress: &'a (dyn Fn(u64, Option<u64>) + Send + Sync),
    ) -> PortFuture<'a, Result<(), String>> {
        Box::pin(async { Err("steamsvc:download-unavailable".to_string()) })
    }
}

/// Confirmed Apple silicon. An aarch64 build is one; an x86_64 build on a Mac is one only when it runs under
/// Rosetta (`hw.optional.arm64` is 1). An Intel Mac, and any ambiguous host, is not: the known-fix Mac32 list is a
/// destructive-action gate, so it fails closed.
fn is_apple_silicon() -> bool {
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        true
    }
    #[cfg(all(target_os = "macos", not(target_arch = "aarch64")))]
    {
        let mut value: i32 = 0;
        let mut len = std::mem::size_of::<i32>();
        // SAFETY: `value`/`len` describe a valid i32 buffer for the hw.optional.arm64 flag.
        let rc = unsafe {
            libc::sysctlbyname(
                c"hw.optional.arm64".as_ptr(),
                (&raw mut value).cast(),
                &raw mut len,
                std::ptr::null_mut(),
                0,
            )
        };
        rc == 0 && value == 1
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

/// `defaultSteamPath` as `<userData>/config.json` holds it now (read on each question, so a setting changed a
/// moment ago is the one used); the discovered Steam root stands in when none is stored, as the TS config's
/// default did.
fn default_steam_path_setting(user_data: PathBuf) -> SteamPathSetting {
    Arc::new(move || {
        let stored = std::fs::read(user_data.join("config.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
            .and_then(|config| {
                config["defaultSettings"]["defaultSteamPath"]
                    .as_str()
                    .filter(|path| !path.is_empty())
                    .map(str::to_string)
            });
        Some(stored.unwrap_or_else(|| gamelib_steamfiles::discover::discover_default().path))
    })
}

/// One of the two stores the services read and write, opened non-strictly: a file that cannot be read opens
/// read-only or empty instead of failing, so a damaged cache never keeps sign-in from starting.
fn open_store(host: &StoreHost, user_data: &Path, key: &str) -> Option<Arc<Store>> {
    let row = row_for_key(key)?;
    let name = row.name.as_deref()?;
    let path = user_data.join(&row.dir).join(format!("{name}.json"));
    host.open_row(row, path).ok()
}

/// The configure folder, the stores and the facts [`install_steamsvc`] builds the services from.
fn build_services(
    app: &AppHandle,
    store_host: &StoreHost,
    user_data: &Path,
    home: PathBuf,
) -> Option<Services> {
    let config = open_store(store_host, user_data, CONFIG_ROW)?;
    let metadata = open_store(store_host, user_data, METADATA_ROW)?;
    let known_fix = Arc::clone(knownfix_dispatch::knownfix_ctx()?);
    Some(Services::new(ServicesConfig {
        cm: Arc::new(SteamCmPort),
        config: Arc::new(ShellConfigPort { store: config }),
        token_source: steam_secrets::steam_token_source(),
        clock: Arc::new(SystemClock),
        sink: Arc::new(ShellSignInSink),
        emitter: Arc::new(TauriFrontendEmitter(app.clone())),
        owner: Arc::new(ShellOwnerPort),
        spawn: Arc::new(ShellSpawnPort {
            host: Arc::new(AppNativeHost(app.clone())),
        }),
        app_folder: user_data.to_string_lossy().into_owned(),
        metadata,
        shutdown: global().clone(),
        host: RefreshHost {
            is_mac: cfg!(target_os = "macos"),
            apple_silicon: is_apple_silicon(),
            mac_path_enabled: std::env::var("GAMELIB_STEAM_MAC_PATH").as_deref() != Ok("off"),
            helper_path: bundled_bridge_helper_path(app)
                .map(|path| path.to_string_lossy().into_owned()),
            known_fix,
        },
        client: ClientConfig {
            platform: ClientPlatform::host(),
            home,
            support_dir: user_data.join("steam_store"),
            default_steam_path: default_steam_path_setting(user_data.to_path_buf()),
        },
    }))
}

/// Boot: builds the Steam services over the production ports and installs them as the process's one set
/// (SC2, D-10). Needs the known-fix context, so it runs after `knownfix_dispatch::install`. Bounded: two store
/// opens and no waiting, no process and no network. `false` when the services could not be built (the channels
/// then answer `steamsvc:not-ready`) or are already installed.
pub(crate) fn install_steamsvc(app: &AppHandle, store_host: &StoreHost, user_data: &Path) -> bool {
    let Some(home) = std::env::var("HOME")
        .ok()
        .or_else(|| std::env::var("USERPROFILE").ok())
        .filter(|h| !h.is_empty())
    else {
        shell_eprintln!("[shell] steamsvc not installed: no home directory");
        return false;
    };
    let Some(built) = build_services(app, store_host, user_data, PathBuf::from(home)) else {
        shell_eprintln!(
            "[shell] steamsvc not installed: a store or the known-fix context is missing"
        );
        return false;
    };
    let installed = services::install(Arc::new(built));
    shell_eprintln!(
        "[shell] steamsvc: {}",
        if installed {
            "services installed"
        } else {
            "services were already installed"
        }
    );
    installed
}

/// The installed services, or the not-ready refusal.
fn installed() -> Result<Arc<Services>, String> {
    services::current().ok_or_else(|| "steamsvc:not-ready".to_string())
}

/// The eight `AuthSessionReason` words (`userTypes.ts`).
const REASONS: [&str; 8] = [
    "user-refresh",
    "login",
    "user-install",
    "prescreen",
    "redeem",
    "shared-redist",
    "plan-retry",
    "original-restore",
];
/// The longest app name, runner, origin or appId text the wire accepts.
const APP_NAME_MAX: usize = 256;
const SHORT_TEXT_MAX: usize = 64;
/// The longest path, the most bottles and the most appIds one Refresh call carries.
const PATH_MAX: usize = 65_536;
const BOTTLES_MAX: usize = 256;
const IN_FLIGHT_MAX: usize = 20_000;

/// One acquire's arguments as the strict decode reads them. The generated Args check the shape; this is the
/// crate-side re-validation `steamlib_dispatch` relies on too (an unknown field is refused here, the generated
/// structs do not deny one).
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ReasonArgs {
    reason: String,
    #[serde(rename = "appName", default)]
    app_name: Option<String>,
}

fn decode_reason(channel: &str, args: &[Value], allow_app_name: bool) -> Result<String, String> {
    let bad = || format!("{channel}:bad-args");
    let first = args.first().ok_or_else(bad)?;
    let parsed: ReasonArgs = serde_json::from_value(first.clone()).map_err(|_| bad())?;
    let name_ok = match &parsed.app_name {
        None => true,
        Some(name) => allow_app_name && name.len() <= APP_NAME_MAX,
    };
    if !name_ok || !REASONS.contains(&parsed.reason.as_str()) {
        return Err(bad());
    }
    Ok(parsed.reason)
}

/// `steamsvc_session_acquire`: leases an authenticated CM session. The token never crosses (T-90-42).
pub(crate) fn rpc_steamsvc_session_acquire(args: &[Value]) -> Result<Value, String> {
    SteamsvcSessionAcquireArgs::from_args(args)?;
    let reason = decode_reason("steamsvc_session_acquire", args, true)?;
    let svc = installed()?;
    let reply = asyncapi::block_on(svc.session_acquire(&reason))?;
    shell_eprintln!(
        "[shell] steamsvc_session_acquire: {}",
        reply["refusal"].as_str().unwrap_or("granted")
    );
    Ok(reply)
}

/// `steamsvc_session_acquire_open`: leases a session that is already open, never opening one.
pub(crate) fn rpc_steamsvc_session_acquire_open(args: &[Value]) -> Result<Value, String> {
    SteamsvcSessionAcquireOpenArgs::from_args(args)?;
    let reason = decode_reason("steamsvc_session_acquire_open", args, false)?;
    let svc = installed()?;
    let reply = asyncapi::block_on(svc.session_acquire_open(&reason))?;
    shell_eprintln!(
        "[shell] steamsvc_session_acquire_open: {}",
        if reply["ok"] == Value::Bool(true) {
            "granted"
        } else {
            "none"
        }
    );
    Ok(reply)
}

/// `steamsvc_ensure_client_ready`: whether the native Steam client is ready for the app.
pub(crate) fn rpc_steamsvc_ensure_client_ready(args: &[Value]) -> Result<Value, String> {
    let a = SteamsvcEnsureClientReadyArgs::from_args(args)?;
    if a.app_id.len() > SHORT_TEXT_MAX || args.len() != 1 {
        return Err("steamsvc_ensure_client_ready:bad-args".to_string());
    }
    let svc = installed()?;
    let reply = svc.ensure_client_ready(&a.app_id);
    shell_eprintln!("[shell] steamsvc_ensure_client_ready: {}", reply.status);
    Ok(reply.to_wire())
}

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct TriggerArgs {
    trigger: String,
}

/// The trigger a `steamsvc_note_auth_trigger` call names: one of the six deliberate or startup words, never
/// `boot-probe` (T-90-41, T-49-16: only the probe op notes it, so a sidecar caller cannot unlock the gate with it).
fn decode_trigger(args: &[Value]) -> Result<SteamAuthTrigger, String> {
    let bad = || "steamsvc_note_auth_trigger:bad-args".to_string();
    let first = args.first().ok_or_else(bad)?;
    let parsed: TriggerArgs = serde_json::from_value(first.clone()).map_err(|_| bad())?;
    match SteamAuthTrigger::from_label(&parsed.trigger) {
        Some(SteamAuthTrigger::BootProbe) | None => Err(bad()),
        Some(trigger) => Ok(trigger),
    }
}

/// `steamsvc_note_auth_trigger`: notes a deliberate Steam trigger.
pub(crate) fn rpc_steamsvc_note_auth_trigger(args: &[Value]) -> Result<Value, String> {
    SteamsvcNoteAuthTriggerArgs::from_args(args)?;
    let trigger = decode_trigger(args)?;
    installed()?.note_auth_trigger(trigger);
    shell_eprintln!("[shell] steamsvc_note_auth_trigger: noted");
    Ok(serde_json::json!({}))
}

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct RefreshTriggerArgs {
    runner: Option<String>,
    origin: Option<String>,
}

fn decode_refresh_trigger(args: &[Value]) -> Result<RefreshTriggerArgs, String> {
    let bad = || "steamsvc_note_refresh_trigger:bad-args".to_string();
    let first = args.first().ok_or_else(bad)?;
    let parsed: RefreshTriggerArgs = serde_json::from_value(first.clone()).map_err(|_| bad())?;
    let fits = |text: &Option<String>| text.as_ref().map_or(true, |t| t.len() <= SHORT_TEXT_MAX);
    if fits(&parsed.runner) && fits(&parsed.origin) {
        Ok(parsed)
    } else {
        Err(bad())
    }
}

/// `steamsvc_note_refresh_trigger`: notes the trigger a `refreshLibrary` dispatch implies and arms its one-shot
/// grant, through the crate's origin allowlist (an origin outside it is `startup`, T-49-16, T-90-41).
pub(crate) fn rpc_steamsvc_note_refresh_trigger(args: &[Value]) -> Result<Value, String> {
    SteamsvcNoteRefreshTriggerArgs::from_args(args)?;
    let parsed = decode_refresh_trigger(args)?;
    installed()?.note_refresh_trigger(parsed.runner.as_deref(), parsed.origin.as_deref());
    shell_eprintln!("[shell] steamsvc_note_refresh_trigger: noted");
    Ok(serde_json::json!({}))
}

/// The Refresh call the sidecar sent, decoded strictly (`RefreshCall` denies unknown fields) and bounded: a path of
/// at most 64 KiB, at most 256 bottles and 20 000 numeric appIds of at most ten digits.
fn decode_refresh(args: &[Value]) -> Result<RefreshCall, String> {
    let bad = || "steamsvc_refresh:bad-args".to_string();
    let first = args.first().ok_or_else(bad)?;
    let call: RefreshCall = serde_json::from_value(first.clone()).map_err(|_| bad())?;
    let path_ok = |p: &str| p.len() <= PATH_MAX;
    let roots = &call.roots;
    let ok = path_ok(&roots.steam_root)
        && roots.bottle_steamapps_root.as_deref().map_or(true, path_ok)
        && roots.bridge_bottles.len() <= BOTTLES_MAX
        && roots
            .bridge_bottles
            .iter()
            .all(|b| b.name.len() <= APP_NAME_MAX && path_ok(&b.steamapps_dir))
        && call.in_flight.len() <= IN_FLIGHT_MAX
        && call
            .in_flight
            .iter()
            .all(|id| (1..=10).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit()));
    if ok {
        Ok(call)
    } else {
        Err(bad())
    }
}

/// `steamsvc_refresh`: one whole Steam Refresh in Rust. The answer is `{exec, bridgeAppIds}`; an `Err` is the
/// apply failing, which the shim rethrows as the TypeScript did.
pub(crate) fn rpc_steamsvc_refresh(args: &[Value]) -> Result<Value, String> {
    SteamsvcRefreshArgs::from_args(args)?;
    let call = decode_refresh(args)?;
    let svc = installed()?;
    let outcome = asyncapi::block_on(svc.refresh(call))?;
    shell_eprintln!(
        "[shell] steamsvc_refresh: {}",
        if outcome.is_ok() { "done" } else { "failed" }
    );
    let outcome = outcome?;
    serde_json::to_value(outcome).map_err(|_| "steamsvc_refresh:encode-failed".to_string())
}

/// `steamsvc_probe_credential`: the Steam boot sign-in probe. Answers `"unknown"`, `"healthy"` or `"expired"`.
pub(crate) fn rpc_steamsvc_probe_credential(args: &[Value]) -> Result<Value, String> {
    SteamsvcProbeCredentialArgs::from_args(args)?;
    let svc = installed()?;
    let outcome = asyncapi::block_on(svc.probe_credential())?;
    shell_eprintln!("[shell] steamsvc_probe_credential: {}", outcome.as_str());
    Ok(Value::String(outcome.as_str().to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gamelib_steamcm::session::RestoreTrigger;
    use gamelib_steamsvc::ports::{CmPort, UnavailableTokenSource};
    use gamelib_testutil::FakeHome;
    use serde_json::json;
    use std::sync::Mutex as StdMutex;

    /// The services slot is process-wide: tests that install take turns.
    static SLOT: StdMutex<()> = StdMutex::new(());

    pub(super) fn slot_turn() -> std::sync::MutexGuard<'static, ()> {
        let turn = SLOT.lock().unwrap_or_else(|e| e.into_inner());
        services::reset_for_test();
        turn
    }

    /// A CM port that refuses everything: the tests that use it never reach the CM.
    pub(super) struct StubCm;

    macro_rules! refuse {
        ($($name:ident($($arg:ident: $ty:ty),*)),* $(,)?) => {
            $(fn $name(&self, $($arg: $ty),*) -> PortFuture<'_, Result<Value, String>> {
                $(let _ = &$arg;)*
                Box::pin(async { Err("stub".to_string()) })
            })*
        };
    }

    impl CmPort for StubCm {
        refuse!(
            session_acquire(t: String, r: String, l: u32),
            session_acquire_open(r: String),
            session_release(l: u32),
            licenses(l: u32),
            personas(l: u32, ids: Vec<u64>),
            redeem_key(l: u32, k: String),
            anon_close(r: String),
            signin_credentials_start(a: String, p: String),
            signin_guard_submit(f: String, c: String),
            signin_status(f: String),
            signin_cancel(f: String),
            wrap_restore_if_owed(t: RestoreTrigger),
            refresh(a: Value),
            shutdown_all(b: std::time::Duration),
        );
        fn configure(&self, _app_folder: String) -> PortFuture<'_, Result<Value, String>> {
            Box::pin(async { Ok(json!({})) })
        }
        fn session_ensure_connected(&self) -> PortFuture<'_, Result<Value, String>> {
            Box::pin(async { Err("stub".to_string()) })
        }
        fn session_logout(&self) -> PortFuture<'_, Result<Value, String>> {
            Box::pin(async { Err("stub".to_string()) })
        }
        fn session_status(&self) -> PortFuture<'_, Result<Value, String>> {
            Box::pin(async { Err("stub".to_string()) })
        }
        fn signin_qr_start(&self) -> PortFuture<'_, Result<Value, String>> {
            Box::pin(async { Err("stub".to_string()) })
        }
    }

    /// An owner that holds nothing and refuses every write, so a test never reaches the process-wide owner another
    /// test may have installed.
    pub(super) struct NoOwner;

    impl OwnerPort for NoOwner {
        fn apply_refresh(&self, _input: RefreshInput) -> Result<RefreshReply, String> {
            Err("no owner".to_string())
        }
        fn reconcile(&self, _input: ReconcileInput) -> PortFuture<'_, ReconcileReply> {
            Box::pin(async {
                ReconcileReply {
                    rev: 0,
                    upserts: Vec::new(),
                    surfaced: Vec::new(),
                    flipped_native: Vec::new(),
                    complete: false,
                    skipped: true,
                }
            })
        }
        fn synced_at(&self) -> Option<u64> {
            None
        }
        fn game_ids(&self) -> Vec<String> {
            Vec::new()
        }
        fn games(&self) -> Vec<Json> {
            Vec::new()
        }
        fn metadata_store(&self, _app_id: &str) -> Option<Json> {
            None
        }
        fn verify_flipped_native(&self, _app_ids: Vec<String>) -> PortFuture<'_, ()> {
            Box::pin(async {})
        }
    }

    pub(super) struct NoEmit;

    impl gamelib_core::emitter::FrontendEmitter for NoEmit {
        fn emit(&self, _channel: &str, _args: Vec<Value>) {}
    }

    pub(super) struct NoSpawn;

    impl SpawnPort for NoSpawn {
        fn open_url(&self, _url: &str) -> Result<(), String> {
            Err("stub".to_string())
        }
        fn spawn_helper<'a>(
            &'a self,
            _program: &'a str,
            _argv: &'a [String],
        ) -> PortFuture<'a, Result<HelperExit, String>> {
            Box::pin(async { Err("stub".to_string()) })
        }
        fn download<'a>(
            &'a self,
            _url: &'a str,
            _dest: &'a Path,
            _progress: &'a (dyn Fn(u64, Option<u64>) + Send + Sync),
        ) -> PortFuture<'a, Result<(), String>> {
            Box::pin(async { Err("stub".to_string()) })
        }
    }

    /// Services over fake ports and a real store host under a temp profile, seeded with `seed`
    /// (the `steam_store/config.json` document, `None` for no file).
    pub(super) fn fake_services(home: &FakeHome, seed: Option<&Value>) -> Arc<Services> {
        use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform};
        use gamelib_knownfix::ctx::KnownFixCtx;
        let user_data = home.root().join("userData");
        let folder = user_data.join("steam_store");
        std::fs::create_dir_all(&folder).expect("create steam_store");
        if let Some(seed) = seed {
            std::fs::write(
                folder.join("config.json"),
                serde_json::to_string_pretty(seed).expect("seed"),
            )
            .expect("write the seed config");
        }
        let host = StoreHost::new();
        let config = open_store(&host, &user_data, CONFIG_ROW).expect("config store");
        let metadata = open_store(&host, &user_data, METADATA_ROW).expect("metadata store");
        let engine = EngineCtx::new(
            Arc::new(StoreHost::new()),
            Arc::new(SystemClock),
            Platform::Mac,
            EnginePaths {
                app_folder: user_data.clone(),
                user_data: user_data.clone(),
                tools_path: user_data.join("tools"),
                user_home: home.root().to_path_buf(),
                temp: home.root().join("tmp"),
            },
            gamelib_core::shutdown::Shutdown::new(),
        );
        Arc::new(Services::new(ServicesConfig {
            cm: Arc::new(StubCm),
            config: Arc::new(ShellConfigPort { store: config }),
            token_source: Arc::new(UnavailableTokenSource),
            clock: Arc::new(SystemClock),
            sink: Arc::new(ShellSignInSink),
            emitter: Arc::new(NoEmit),
            owner: Arc::new(NoOwner),
            spawn: Arc::new(NoSpawn),
            app_folder: user_data.to_string_lossy().into_owned(),
            metadata,
            shutdown: gamelib_core::shutdown::Shutdown::new(),
            host: RefreshHost {
                is_mac: false,
                apple_silicon: false,
                mac_path_enabled: false,
                helper_path: None,
                known_fix: Arc::new(KnownFixCtx::new(
                    Arc::new(engine),
                    None,
                    "https://relay.test",
                    "0",
                )),
            },
            client: ClientConfig {
                platform: ClientPlatform::Linux,
                home: home.root().to_path_buf(),
                support_dir: folder,
                default_steam_path: Arc::new(|| None),
            },
        }))
    }

    #[test]
    fn a_call_before_install_is_not_ready_and_never_a_fallback() {
        let _turn = slot_turn();
        assert_eq!(
            rpc_steamsvc_probe_credential(&[]),
            Err("steamsvc:not-ready".to_string())
        );
    }

    #[test]
    fn a_signed_out_account_probes_unknown_on_a_plain_thread() {
        let _turn = slot_turn();
        let home = FakeHome::new("gamelib-steamsvc-shell-");
        let svc = fake_services(&home, None);
        services::install_for_test(svc);
        let answer = std::thread::spawn(|| rpc_steamsvc_probe_credential(&[]))
            .join()
            .expect("the handler thread");
        assert_eq!(answer, Ok(json!("unknown")));
        services::reset_for_test();
    }

    #[test]
    fn a_signed_in_account_with_no_readable_store_probes_unknown_not_expired() {
        let _turn = slot_turn();
        let home = FakeHome::new("gamelib-steamsvc-shell-");
        let seed =
            json!({ "isLoggedIn": true, "__internal__": { "gamelib": { "schemaVersion": 1 } } });
        let svc = fake_services(&home, Some(&seed));
        services::install_for_test(svc);
        // The unavailable source cannot read: an unreadable store is not a signed-out signal.
        let answer = std::thread::spawn(|| rpc_steamsvc_probe_credential(&[]))
            .join()
            .expect("the handler thread");
        assert_eq!(answer, Ok(json!("unknown")));
        services::reset_for_test();
    }

    #[test]
    fn the_config_port_writes_through_the_store_and_deletes_an_absent_key_quietly() {
        let home = FakeHome::new("gamelib-steamsvc-shell-");
        let user_data = home.root().join("userData");
        std::fs::create_dir_all(user_data.join("steam_store")).expect("dir");
        let host = StoreHost::new();
        let port = ShellConfigPort {
            store: open_store(&host, &user_data, CONFIG_ROW).expect("store"),
        };
        assert!(port.get("isLoggedIn").is_none());
        port.set("isLoggedIn", Json::Bool(true)).expect("set");
        assert_eq!(port.get("isLoggedIn"), Some(Json::Bool(true)));
        port.delete("never-there")
            .expect("deleting an absent key is success");
        port.delete("isLoggedIn").expect("delete");
        assert!(port.get("isLoggedIn").is_none());
    }

    #[test]
    fn the_arch_check_skips_active_polls_and_entries_with_no_install_path() {
        let game = |app: &str, path: Option<&str>| {
            let install = match path {
                Some(p) => format!(r#"{{"install_path":"{p}"}}"#),
                None => "{}".to_string(),
            };
            gamelib_store::json::parse(
                format!(r#"{{"runner":"steam","app_name":"{app}","install":{install}}}"#)
                    .as_bytes(),
            )
            .expect("an entry")
        };
        let games = vec![
            game("10", Some("/g/ten")),
            game("20", Some("/g/twenty")),
            game("30", None),
        ];
        let ids = ["10", "20", "30", "40"].map(str::to_string).to_vec();
        let active: HashSet<String> = ["20".to_string()].into();
        assert_eq!(
            arch_targets(&ids, &active, &games),
            vec![("10".to_string(), "/g/ten".to_string())]
        );
        let status = json!({ "installs": [{ "appId": "20" }, { "appId": "7" }], "uninstalls": [] });
        assert_eq!(
            active_install_ids(&status),
            ["20".to_string(), "7".to_string()].into()
        );
        assert!(active_install_ids(&json!({})).is_empty());
    }

    fn one(value: Value) -> Vec<Value> {
        vec![value]
    }

    #[test]
    fn an_acquire_takes_a_reason_and_an_optional_app_name_and_nothing_else() {
        let ok = one(json!({ "reason": "user-install" }));
        assert_eq!(
            decode_reason("steamsvc_session_acquire", &ok, true),
            Ok("user-install".to_string())
        );
        let named = one(json!({ "reason": "login", "appName": "Half-Life" }));
        assert!(decode_reason("steamsvc_session_acquire", &named, true).is_ok());
        for bad in [
            json!({}),
            json!({ "reason": "boot-probe" }),
            json!({ "reason": "login", "extra": 1 }),
            json!({ "reason": "login", "refreshToken": "x" }),
            json!({ "reason": "login", "appName": "a".repeat(257) }),
            json!({ "reason": 7 }),
        ] {
            assert_eq!(
                decode_reason("steamsvc_session_acquire", &one(bad.clone()), true),
                Err("steamsvc_session_acquire:bad-args".to_string()),
                "{bad}"
            );
        }
        // acquire_open takes no app name.
        assert!(decode_reason("steamsvc_session_acquire_open", &named, false).is_err());
        assert!(decode_reason("steamsvc_session_acquire_open", &ok, false).is_ok());
        assert!(decode_reason("steamsvc_session_acquire", &[], true).is_err());
    }

    #[test]
    fn noting_a_trigger_never_admits_boot_probe() {
        for word in [
            "startup",
            "user-refresh",
            "game-page",
            "user-install",
            "user-play",
            "login",
        ] {
            assert_eq!(
                decode_trigger(&one(json!({ "trigger": word }))).map(SteamAuthTrigger::as_str),
                Ok(word)
            );
        }
        for bad in [
            json!({ "trigger": "boot-probe" }),
            json!({ "trigger": "Login" }),
            json!({ "trigger": "login", "extra": true }),
            json!({}),
        ] {
            assert!(decode_trigger(&one(bad.clone())).is_err(), "{bad}");
        }
        // The generated Args alone already refuse `boot-probe`: it is not in the enum.
        assert!(
            SteamsvcNoteAuthTriggerArgs::from_args(&one(json!({ "trigger": "boot-probe" })))
                .is_err()
        );
        assert!(
            SteamsvcNoteAuthTriggerArgs::from_args(&one(json!({ "trigger": "login" }))).is_ok()
        );
    }

    #[test]
    fn a_refresh_trigger_note_takes_two_bounded_nullable_strings() {
        let ok = one(json!({ "runner": null, "origin": "steam-login" }));
        assert!(decode_refresh_trigger(&ok).is_ok());
        for bad in [
            json!({ "runner": "steam", "origin": "x".repeat(65) }),
            json!({ "runner": "steam", "origin": null, "extra": 1 }),
            json!({ "runner": 3, "origin": null }),
        ] {
            assert!(decode_refresh_trigger(&one(bad.clone())).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_refresh_call_is_strict_and_bounded() {
        let minimal = one(json!({ "roots": { "steamRoot": "/steam" } }));
        let call = decode_refresh(&minimal).expect("the minimal call");
        assert!(call.in_flight.is_empty());
        let full = one(json!({
            "roots": {
                "steamRoot": "/steam",
                "bottleSteamappsRoot": null,
                "bridgeBottles": [{ "name": "b", "steamappsDir": "/b/steamapps" }],
                "bridgeRootByApp": { "10": "/b/steamapps", "20": null }
            },
            "inFlight": ["10", "20"]
        }));
        assert!(decode_refresh(&full).is_ok());
        for bad in [
            json!({ "roots": { "steamRoot": "/steam", "extra": 1 } }),
            json!({ "roots": { "steamRoot": "/steam" }, "extra": 1 }),
            json!({ "roots": { "steamRoot": "x".repeat(65_537) } }),
            json!({ "roots": { "steamRoot": "/s" }, "inFlight": ["1a"] }),
            json!({ "roots": { "steamRoot": "/s" }, "inFlight": ["12345678901"] }),
            json!({ "roots": { "steamRoot": "/s" }, "inFlight": [""] }),
            json!({ "roots": {} }),
            json!({ "roots": { "steamRoot": "/s", "refreshToken": "t" } }),
        ] {
            assert_eq!(
                decode_refresh(&one(bad.clone())).map(|_| ()),
                Err("steamsvc_refresh:bad-args".to_string()),
                "{bad}"
            );
        }
        assert!(decode_refresh(&[]).is_err());
    }

    #[test]
    fn the_session_handlers_answer_the_wire_shapes_over_a_signed_out_profile() {
        let _turn = slot_turn();
        let home = FakeHome::new("gamelib-steamsvc-shell-");
        services::install_for_test(fake_services(&home, None));
        let acquire = std::thread::spawn(|| {
            rpc_steamsvc_session_acquire(&one(json!({ "reason": "user-install" })))
        })
        .join()
        .expect("handler thread");
        assert_eq!(
            acquire,
            Ok(json!({ "ok": false, "refusal": "not-signed-in" }))
        );
        let open = std::thread::spawn(|| {
            rpc_steamsvc_session_acquire_open(&one(json!({ "reason": "prescreen" })))
        })
        .join()
        .expect("handler thread");
        assert_eq!(open, Ok(json!({ "ok": false })));
        // No refresh token is in any answer.
        assert!(!acquire.unwrap().to_string().contains("oken"));
        services::reset_for_test();
    }

    #[test]
    fn the_client_ready_handler_answers_needs_install_for_a_profile_with_no_steam() {
        let _turn = slot_turn();
        let home = FakeHome::new("gamelib-steamsvc-shell-");
        services::install_for_test(fake_services(&home, None));
        let reply = rpc_steamsvc_ensure_client_ready(&one(json!("730"))).expect("a reply");
        assert_eq!(reply["status"], json!("needs-install"));
        assert_eq!(reply["ready"], json!(false));
        assert!(rpc_steamsvc_ensure_client_ready(&one(json!("9".repeat(65)))).is_err());
        assert!(rpc_steamsvc_ensure_client_ready(&one(json!(730))).is_err());
        services::reset_for_test();
    }

    #[test]
    fn the_note_handlers_reach_the_shared_trigger() {
        let _turn = slot_turn();
        let home = FakeHome::new("gamelib-steamsvc-shell-");
        let svc = fake_services(&home, None);
        services::install_for_test(Arc::clone(&svc));
        assert_eq!(
            rpc_steamsvc_note_auth_trigger(&one(json!({ "trigger": "user-play" }))),
            Ok(json!({}))
        );
        assert!(svc.trigger.is_unlocked());
        svc.trigger.reset();
        assert!(!svc.trigger.is_unlocked());
        // A Steam-inclusive dispatch from a deliberate origin arms the one-shot grant; a named non-Steam runner does not.
        assert_eq!(
            rpc_steamsvc_note_refresh_trigger(&one(
                json!({ "runner": "gog", "origin": "action-icons-refresh-button" })
            )),
            Ok(json!({}))
        );
        assert!(svc.trigger.consume_grant().is_none());
        assert_eq!(
            rpc_steamsvc_note_refresh_trigger(&one(
                json!({ "runner": null, "origin": "action-icons-refresh-button" })
            )),
            Ok(json!({}))
        );
        assert!(svc.trigger.consume_grant().is_some());
        services::reset_for_test();
    }

    #[test]
    fn a_signed_out_refresh_answers_the_wire_shape_with_no_exec() {
        let _turn = slot_turn();
        let home = FakeHome::new("gamelib-steamsvc-shell-");
        services::install_for_test(fake_services(&home, None));
        let root = home.root().join("steam").to_string_lossy().into_owned();
        let args = one(json!({ "roots": { "steamRoot": root }, "inFlight": [] }));
        let answer = std::thread::spawn(move || rpc_steamsvc_refresh(&args))
            .join()
            .expect("handler thread");
        let reply = answer.expect("a refusal is an answer, not an error");
        assert!(reply["exec"].is_null(), "{reply}");
        assert_eq!(reply["bridgeAppIds"], json!([]));
        services::reset_for_test();
    }

    #[test]
    fn every_handler_is_not_ready_before_the_install() {
        let _turn = slot_turn();
        for answer in [
            rpc_steamsvc_session_acquire(&one(json!({ "reason": "login" }))),
            rpc_steamsvc_session_acquire_open(&one(json!({ "reason": "login" }))),
            rpc_steamsvc_ensure_client_ready(&one(json!("730"))),
            rpc_steamsvc_note_auth_trigger(&one(json!({ "trigger": "login" }))),
            rpc_steamsvc_note_refresh_trigger(&one(json!({ "runner": null, "origin": null }))),
            rpc_steamsvc_refresh(&one(json!({ "roots": { "steamRoot": "/s" } }))),
        ] {
            assert_eq!(answer, Err("steamsvc:not-ready".to_string()));
        }
    }

    #[test]
    fn the_sign_in_label_names_the_kind_only() {
        use gamelib_steamsvc::ports::Outcome;
        assert_eq!(sign_in_label(SignInChange::SignedIn), "signedIn");
        assert_eq!(sign_in_label(SignInChange::SignedOut), "signedOut");
        assert_eq!(
            sign_in_label(SignInChange::Verdict(Outcome::Expired)),
            "verdict"
        );
    }
}
