//! The production fills of the head's ports (97-07 to 97-09; 97-10 adds the rest).
//!
//! | Port | Production |
//! | --- | --- |
//! | [`EnginePorts`] | [`ProdEnginePorts`]: the `gamelib-engine` ops (decide, prepare, record, download, selection clear), dispatched in process, the session registry's phase, the stored override and the twin's marker and pin reads |
//! | [`SettingsSource`] | [`ProdSettingsSource`]: the global config the Rust launch path reads, CrossOver's locator, the engine's selection registry and `buildFallbackGameSettings` |
//! | [`KnownFixPorts`] | [`ProdKnownFixPorts`]: gamelib-wine's `run_wine_command` and winetricks install, gamelib-knownfix's `knownfix_apply_registry` and `knownfix_resolve_overlay_env` ops, in process, and the in-process PE scan |
//! | [`NoticePorts`] | [`ProdNoticePorts`]: the profile-language catalogue, the renderer's frames, the `log` facade and the shell's own toast, window, display-ack table and counters |
//! | [`HeadOps`] | [`ProdHeadOps`] (97-10): `launch_exe`, `place` and `drm_stamp` in process, the session's settle, flags and failed mark, the registries' bottle facts and `session::launch::launch` itself |
//! | [`NoticeHost`] | [`HeadNoticeHost`] (97-10): the head's own display-ack table and DRM latch over the shell's toast, window raises, titles and notice counter ([`HostEffects`]) |
//! | [`ConnectivityPort`] | [`ProdConnectivity`]: the engine context's online flag, `getifaddrs` and one short-lived resolver thread per probe host (the check holds the shutdown registrant and the 1500 ms cap, not the port) |
//!
//! No new spawn path: every wine command and every winetricks verb is a gamelib-wine call, which spawns through the wine
//! context's `proc` seam as `SpawnClass::Helper` (so the `ChildSet` and the exit budget reclaim the child, T-97-17), and
//! each known-fix op holds its own `knownfix` shutdown registrant (`gamelib_knownfix::guarded`). A run carries a child of
//! the app's shutdown token, so a quit ends it. The provider answers the shell's [`KnownFixCtx`] (`None` before it is
//! installed, which every port reads as the fixed word [`NOT_READY`]).
//!
//! Secret hygiene (T-28-04): a known-fix failure carries a fixed word and logs nothing here; the notice port logs the
//! recorded notice lines only, none of which names a path or a setting beyond what the TypeScript's did.

use std::collections::{BTreeMap, BTreeSet};
use std::net::ToSocketAddrs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gamelib_core::process::BoxFuture;
use gamelib_engine::bottles::registry::EngineSelection;
use gamelib_engine::config::SettingsFacts;
use gamelib_engine::ctx::{EngineCtx, OnlineStatus};
use gamelib_engine::engines::NonCrossoverEngine;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_steaminstall::bridge_facts::{bottle_dir, is_bridge_bottle_ready};
use gamelib_steaminstall::ports::Frontend;
use gamelib_wine::wine_cmd::command::{run_wine_command, WineCommandArgs};
use gamelib_wine::wine_cmd::env::{EnvEntry, GameSettingsView};
use gamelib_wine::winetricks::install::install;
use gamelib_wine::winetricks::{is_verb_shape, HostLauncher, Session, Target, ToolSettings};
use serde_json::{json, Map, Value};

use super::connectivity::{IfaceFamily, IfaceInfo, MonitorStatus, FRESH_DNS_CAP_MS, PROBE_HOSTS};
use super::engine::{engine_state_facts, is_drm_mode_from_verdict};
use super::input::{build_confined_launch_input, LaunchParts};
use super::notices;
use super::ports::{
    AckResult, ConnectivityPort, EnginePorts, EnsureOutcome, HeadOps, KnownFixPorts, LaunchDrm,
    NoticeHost, NoticePorts, PinFacts, SettingsSource, WineRun,
};
use super::settings::{runner_bin_dir, RunnerRegistry};
use crate::app_id::is_steam_app_id;
use crate::bottle::BottleFacts;
use crate::drm::registry::DRM_REG_ADD_TIMEOUT_MS;
use crate::drm_stamp::{detect_exe_steam_drm, detect_launch_drm_wrapper, DrmSignal, Wrapper};
use crate::helper::cloud_sync::CloudVerdict;
use crate::install::ports::FixReporter;
use crate::launch_exe::{resolve_launch_arguments, resolve_launch_exe, resolve_launch_working_dir};
use crate::maintenance::ports::Copies;
use crate::place::{place_shim, PlaceArgs};
use crate::ports::{BridgeCtx, BridgeStore, PeScans};
use crate::session::launch::{launch, LaunchAnswer};
use crate::session::SessionCtx;
use crate::verdict::read_bridge_verdict;

/// What a port answers when the shell's known-fix context (and with it the wine core) is not installed yet.
pub const NOT_READY: &str = "steambridge:head-not-ready";

/// What a port answers for arguments the wine crate does not decode.
pub const BAD_ARGS: &str = "steambridge:head-bad-args";

/// What the interface read answers when `getifaddrs` fails.
#[cfg(unix)]
const IFADDRS_FAILED: &str = "steambridge:ifaddrs-failed";

/// What a lookup answers when the resolver returned no address at all.
const NO_ADDRESS: &str = "steambridge:dns-no-address";

/// What a lookup answers when its thread could not be started.
const DNS_THREAD: &str = "steambridge:dns-thread";

/// What a lookup answers when its thread ended without an answer.
const DNS_DROPPED: &str = "steambridge:dns-dropped";

/// The `gameStatusUpdate` channel: the renderer push and the in-process bus event share its name.
const STATUS_CHANNEL: &str = "gameStatusUpdate";

/// The provider of the shell's known-fix context.
type KnownFixProvider = Box<dyn Fn() -> Option<Arc<KnownFixCtx>> + Send + Sync>;

/// [`KnownFixPorts`] over gamelib-wine, gamelib-knownfix and the in-process PE scan.
pub struct ProdKnownFixPorts {
    ctx: KnownFixProvider,
    scans: Arc<dyn PeScans>,
    frontend: Arc<dyn Frontend>,
}

impl ProdKnownFixPorts {
    pub fn new(
        ctx: impl Fn() -> Option<Arc<KnownFixCtx>> + Send + Sync + 'static,
        scans: Arc<dyn PeScans>,
        frontend: Arc<dyn Frontend>,
    ) -> ProdKnownFixPorts {
        ProdKnownFixPorts {
            ctx: Box::new(ctx),
            scans,
            frontend,
        }
    }
}

impl KnownFixPorts for ProdKnownFixPorts {
    fn run_wine(
        &self,
        settings: Value,
        command_parts: Vec<String>,
        wait: bool,
    ) -> BoxFuture<Result<WineRun, String>> {
        let ctx = (self.ctx)();
        Box::pin(async move {
            let ctx = ctx.ok_or(NOT_READY)?;
            let wine = ctx.wine.clone().ok_or(NOT_READY)?;
            // The `run` verb with the prefix check skipped, as the TypeScript's bridge steps ran: a non-CrossOver
            // fallback can never trigger a prefix verification of the global prefix.
            let args: WineCommandArgs = serde_json::from_value(json!({
                "gameSettings": settings,
                "commandParts": command_parts,
                "wait": wait,
                "protonVerb": "run",
                "skipPrefixCheckIKnowWhatImDoing": true,
            }))
            .map_err(|_| BAD_ARGS.to_string())?;
            let mut host = ctx.wine_host.clone();
            host.cancel = Some(wine.engine.shutdown.token().child_token());
            let result = run_wine_command(&wine, args, &host).await;
            Ok(WineRun {
                code: result.code,
                stderr: result.stderr,
            })
        })
    }

    fn reg_add(
        &self,
        settings: Value,
        command_parts: Vec<String>,
    ) -> BoxFuture<Result<WineRun, String>> {
        let ctx = (self.ctx)();
        Box::pin(async move {
            let ctx = ctx.ok_or(NOT_READY)?;
            let wine = ctx.wine.clone().ok_or(NOT_READY)?;
            // Settled on the exit of `reg.exe`, as the DRM stage's writes are: the wine session it starts inherits the
            // pipes and outlives it.
            let args: WineCommandArgs = serde_json::from_value(json!({
                "gameSettings": settings,
                "commandParts": command_parts,
                "wait": false,
                "protonVerb": "run",
                "skipPrefixCheckIKnowWhatImDoing": true,
                "resolveOnExit": true,
            }))
            .map_err(|_| BAD_ARGS.to_string())?;
            let mut host = ctx.wine_host.clone();
            host.bound = Some(Duration::from_millis(DRM_REG_ADD_TIMEOUT_MS));
            host.cancel = Some(wine.engine.shutdown.token().child_token());
            let result = run_wine_command(&wine, args, &host).await;
            Ok(WineRun {
                code: result.code,
                stderr: result.stderr,
            })
        })
    }

    fn winetricks_install(
        &self,
        settings: Value,
        app_id: String,
        verbs: Vec<String>,
    ) -> BoxFuture<Result<Vec<String>, String>> {
        let ctx = (self.ctx)();
        Box::pin(async move {
            let ctx = ctx.ok_or(NOT_READY)?;
            let wine = ctx.wine.clone().ok_or(NOT_READY)?;
            let view = serde_json::from_value::<GameSettingsView>(settings).ok();
            let launcher = HostLauncher {
                host: &ctx.wine_host,
            };
            let session = Session {
                ctx: &wine,
                host: &ctx.wine_host,
                launcher: &launcher,
            };
            let mut outcomes = Vec::with_capacity(verbs.len());
            for verb in &verbs {
                // One verb after another, never a batch; a verb that is no verb never reaches an argv and a failed
                // verb does not stop the rest.
                let outcome = match &view {
                    Some(view) if is_verb_shape(verb) => {
                        let target = Target {
                            runner: "steam",
                            app_name: &app_id,
                            settings: ToolSettings::Resolved(Box::new(view.clone())),
                        };
                        install(&session, &target, verb, None).await.as_str()
                    }
                    _ => "failed",
                };
                outcomes.push(outcome.to_string());
            }
            Ok(outcomes)
        })
    }

    fn apply_registry(
        &self,
        app_id: String,
        label: String,
        settings: Value,
        bottle_dir: Option<PathBuf>,
    ) -> BoxFuture<Result<(), String>> {
        let ctx = (self.ctx)();
        Box::pin(async move {
            let ctx = ctx.ok_or(NOT_READY)?;
            // The Steam bridge's registry step: Rust reads the Steam tier-2 profile (bundled and local only, never the
            // remote layer, T-97-16) and applies it into the bottle; values already in the bottle's registry files
            // are skipped and a timed-out `reg add` is killed (88-14).
            let args = json!({
                "appId": app_id,
                "label": label,
                "gameSettings": settings,
                "bottleDir": bottle_dir.map(|p| p.to_string_lossy().into_owned()),
            });
            gamelib_knownfix::dispatch("knownfix_apply_registry", &[args], &ctx)
                .await
                .map(|_| ())
        })
    }

    fn resolve_overlay_env(
        &self,
        app_id: String,
        label: String,
        wine_type: Option<String>,
        base_values: BTreeMap<String, String>,
    ) -> BoxFuture<Result<Value, String>> {
        let ctx = (self.ctx)();
        Box::pin(async move {
            let ctx = ctx.ok_or(NOT_READY)?;
            let args = json!({
                "appId": app_id,
                "label": label,
                "wineType": wine_type,
                "baseValues": base_values,
            });
            gamelib_knownfix::dispatch("knownfix_resolve_overlay_env", &[args], &ctx).await
        })
    }

    fn pe_imported_dlls(&self, exe: PathBuf) -> BoxFuture<Result<Value, String>> {
        let scans = Arc::clone(&self.scans);
        Box::pin(async move { scans.pe_imported_dlls(&exe) })
    }

    fn send_status(&self, payload: Value) {
        self.frontend.emit(STATUS_CHANNEL, payload.clone());
        self.frontend.bus(STATUS_CHANNEL, payload);
    }

    fn process_env(&self, key: &str) -> Option<String> {
        // The wine host's snapshot of the process environment, which the shell took (this crate reads no variable).
        let ctx = (self.ctx)()?;
        ctx.wine_host.env.get(key).map(str::to_string)
    }
}

/// The provider of the engine context, whose online flag the monitor feeds (`engine_set_online`).
type EngineProvider = Box<dyn Fn() -> Option<Arc<EngineCtx>> + Send + Sync>;

/// [`ConnectivityPort`] over the engine context's online flag, the OS's interface list and the system resolver.
///
/// **The monitor's word.** `engine_set_online` feeds `online`, `offline` or `unknown` (the monitor's `check-online`, not
/// yet probed). `Unknown` stays [`MonitorStatus::Unknown`] and the OS check decides, which is CR-01 (an online Play is
/// never refused on a status that was only never set); a definite `offline` is [`MonitorStatus::Offline`], and the check
/// refuses at once without reading the interfaces or probing (G25).
///
/// **The lookups.** One short-lived OS thread per host (`getaddrinfo` blocks and has no cancel): it answers through a
/// channel the check reads under its 1500 ms cap and its shutdown token. An abandoned lookup's thread holds no
/// registrant and ends when the OS resolver gives up (IN-01).
pub struct ProdConnectivity {
    engine: EngineProvider,
}

impl ProdConnectivity {
    pub fn new(
        engine: impl Fn() -> Option<Arc<EngineCtx>> + Send + Sync + 'static,
    ) -> ProdConnectivity {
        ProdConnectivity {
            engine: Box::new(engine),
        }
    }
}

/// Whether an interface's flags make it routable: both `IFF_UP` and `IFF_RUNNING` set (97 WR-02; Node's
/// `os.networkInterfaces` lists a down interface that kept its address, which this reader must not count).
#[cfg(unix)]
fn iface_usable(flags: u32) -> bool {
    let need = (libc::IFF_UP | libc::IFF_RUNNING) as u32;
    flags & need == need
}

/// The machine's interfaces through `getifaddrs`, the call `os.networkInterfaces` makes. `internal` is the loopback flag.
#[cfg(unix)]
fn read_interfaces() -> Result<Vec<IfaceInfo>, String> {
    use std::net::{Ipv4Addr, Ipv6Addr};

    /// The list `getifaddrs` allocates, freed when this drops.
    struct Addrs(*mut libc::ifaddrs);

    impl Drop for Addrs {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: the pointer came from a successful `getifaddrs` and is freed exactly once, here.
                unsafe { libc::freeifaddrs(self.0) };
            }
        }
    }

    let mut head: *mut libc::ifaddrs = std::ptr::null_mut();
    // SAFETY: `getifaddrs` writes the head of a list it allocates into `head`, which is a valid out-pointer.
    if unsafe { libc::getifaddrs(&mut head) } != 0 {
        return Err(IFADDRS_FAILED.to_string());
    }
    let list = Addrs(head);
    let mut out = Vec::new();
    let mut cursor = list.0;
    while !cursor.is_null() {
        // SAFETY: `cursor` is a node of the list `list` keeps alive until the end of this function; it is only read.
        let node = unsafe { &*cursor };
        cursor = node.ifa_next;
        if node.ifa_addr.is_null() {
            continue;
        }
        // A down interface that keeps its address is never routable (97 WR-02).
        if !iface_usable(node.ifa_flags) {
            continue;
        }
        let internal = node.ifa_flags & (libc::IFF_LOOPBACK as u32) != 0;
        // SAFETY: `ifa_addr` is non-null and points at a socket address, whose first member is the family.
        let family = i32::from(unsafe { (*node.ifa_addr).sa_family });
        if family == libc::AF_INET {
            // SAFETY: the family says the storage is a `sockaddr_in`.
            let sin = unsafe { &*node.ifa_addr.cast::<libc::sockaddr_in>() };
            out.push(IfaceInfo {
                address: Ipv4Addr::from(u32::from_be(sin.sin_addr.s_addr)).to_string(),
                internal,
                family: IfaceFamily::V4,
            });
        } else if family == libc::AF_INET6 {
            // SAFETY: the family says the storage is a `sockaddr_in6`.
            let sin6 = unsafe { &*node.ifa_addr.cast::<libc::sockaddr_in6>() };
            out.push(IfaceInfo {
                address: Ipv6Addr::from(sin6.sin6_addr.s6_addr).to_string(),
                internal,
                family: IfaceFamily::V6,
            });
        }
    }
    Ok(out)
}

/// Off unix the interfaces are not read (so there are no flags to check, and `iface_usable` does not exist): one undescribed, non-internal interface counts as routable, so DNS decides and
/// the check fails open.
#[cfg(not(unix))]
fn read_interfaces() -> Result<Vec<IfaceInfo>, String> {
    Ok(vec![IfaceInfo {
        address: String::new(),
        internal: false,
        family: IfaceFamily::Undescribed,
    }])
}

impl ConnectivityPort for ProdConnectivity {
    fn status(&self) -> MonitorStatus {
        match (self.engine)() {
            Some(engine) => match engine.connectivity() {
                OnlineStatus::Online => MonitorStatus::Online,
                OnlineStatus::Offline => MonitorStatus::Offline,
                OnlineStatus::Unknown => MonitorStatus::Unknown,
            },
            None => MonitorStatus::Unknown,
        }
    }

    fn interfaces(&self) -> Result<Vec<IfaceInfo>, String> {
        read_interfaces()
    }

    fn lookup(&self, host: &str) -> BoxFuture<Result<(), String>> {
        let host = host.to_string();
        let (answer, reply) = tokio::sync::oneshot::channel();
        let spawned = std::thread::Builder::new()
            .name("steambridge-dns".to_string())
            .spawn(move || {
                let resolved = (host.as_str(), 0u16)
                    .to_socket_addrs()
                    .map_err(|e| e.to_string())
                    .and_then(|mut addresses| {
                        addresses
                            .next()
                            .map(|_| ())
                            .ok_or_else(|| NO_ADDRESS.to_string())
                    });
                // The check may have moved on (the cap, a quit): nobody reading is not an error.
                let _ = answer.send(resolved);
            });
        Box::pin(async move {
            spawned.map_err(|_| DNS_THREAD.to_string())?;
            reply.await.unwrap_or_else(|_| Err(DNS_DROPPED.to_string()))
        })
    }

    fn on_fresh_offline(&self, reason: &str, source: &str) -> Result<(), String> {
        // Log only (97 WR-03). The connectivity monitor owns the engine's status, so one false probe here must not make
        // winetricks, save sync and Epic prepare act offline; the head still refuses the launch it guards. If the
        // machine really is offline, the monitor's own periodic check moves the status.
        (self.engine)().ok_or(NOT_READY)?;
        log::info!("Connectivity: fresh offline finding ({source}) for {reason}");
        Ok(())
    }

    fn hosts(&self) -> Vec<String> {
        PROBE_HOSTS.iter().map(|h| h.to_string()).collect()
    }

    fn timeout(&self) -> Duration {
        Duration::from_millis(FRESH_DNS_CAP_MS)
    }

    fn info(&self, line: &str) {
        log::info!("{line}");
    }

    fn warn(&self, line: &str) {
        log::warn!("{line}");
    }
}

/// [`NoticePorts`] over the profile-language catalogue ([`Copies`], `CatalogCopies` in the shell), the renderer's
/// frames ([`Frontend`]), the `log` facade the shell bridges into `gamelib.log`, and the shell's own toast, window,
/// display-ack table and counters ([`NoticeHost`]).
///
/// Dark until the 97.3 cutover (D-13): the replay (`tests/golden_notices.rs`) holds the notices' functions to the
/// recording through a scripted port, and this fill is a thin hand-off. A frame that finds no live window cannot be
/// told apart here (`Frontend::emit` answers nothing), so [`NoticePorts::show_dialog`] answers `true`, where the
/// TypeScript's `sendFrontendMessage` answered `false` for no window; the display ack is what says whether it showed.
pub struct ProdNoticePorts {
    copies: Arc<dyn Copies>,
    frontend: Arc<dyn Frontend>,
    host: Arc<dyn NoticeHost>,
    /// The highest notice seq handed out this boot (`steamInstallRuntime.noticeSeq.last`).
    seq_last: Mutex<f64>,
}

impl ProdNoticePorts {
    pub fn new(
        copies: Arc<dyn Copies>,
        frontend: Arc<dyn Frontend>,
        host: Arc<dyn NoticeHost>,
    ) -> ProdNoticePorts {
        ProdNoticePorts {
            copies,
            frontend,
            host,
            seq_last: Mutex::new(0.0),
        }
    }
}

impl NoticePorts for ProdNoticePorts {
    fn copy(&self, key: &str, default: &str, params: &Map<String, Value>) -> String {
        self.copies.t_unescaped(key, default, params)
    }

    fn info(&self, line: &str) {
        log::info!("{line}");
    }

    fn warn(&self, line: &str) {
        log::warn!("{line}");
    }

    fn notify(&self, title: &str, body: &str) {
        self.host.toast(title, body);
        // The TypeScript's `notify()` line: the hand-off is all this can say, a delivery is not observable.
        log::info!("{}", notices::notify_line(title));
    }

    fn raise_main_window(&self) {
        self.host.raise_main_window();
    }

    fn new_ack_id(&self) -> String {
        self.host.new_ack_id()
    }

    fn track_ack(&self, ack_id: &str, line_prefix: &str) {
        let prefix = line_prefix.to_string();
        self.host.track_ack(
            ack_id,
            Box::new(move |result| log::info!("{}", notices::ack_line(&prefix, &result))),
        );
    }

    fn show_dialog(&self, title: &str, message: &str, ack_id: &str) -> bool {
        // Re-show a window GameLib itself hid for a game launch, then send the frame (`showDialogBoxModalAuto`).
        self.host.raise_for_in_app_dialog();
        self.frontend.emit(
            "showDialog",
            json!([title, message, "MESSAGE", Value::Null, ack_id]),
        );
        true
    }

    fn claim_drm_notice(&self, key: &str) -> bool {
        self.host.claim_drm_notice(key)
    }

    fn send_frame(&self, channel: &str, payload: Value) {
        self.frontend.emit(channel, payload);
    }

    fn send_status(&self, payload: Value) {
        self.frontend.emit(STATUS_CHANNEL, payload.clone());
        self.frontend.bus(STATUS_CHANNEL, payload);
    }

    fn library_title(&self, app_id: &str) -> String {
        self.host.library_title(app_id)
    }

    fn next_notice_seq(&self) -> Result<Value, String> {
        self.host.next_notice_seq()
    }

    fn notice_seq_last(&self) -> f64 {
        *self.seq_last.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn set_notice_seq_last(&self, last: f64) {
        *self.seq_last.lock().unwrap_or_else(|e| e.into_inner()) = last;
    }
}

// ---------------------------------------------------------------------------------------------
// The engine (97-09)
// ---------------------------------------------------------------------------------------------

/// The Steam runner the engine's ops are keyed by (`runner: 'steam'` of the download request).
const STEAM_RUNNER: &str = "steam";

/// `steamWineBinHints` (`persistedWineBins`): the wine binary the bottled Steam's config persisted, which the CrossOver
/// lookup starts from. Empty before the bottled context is installed.
pub fn wine_bin_hints() -> Vec<String> {
    crate::bottled::current()
        .map(|bottled| crate::bottled::provision::persisted_wine_bins(&bottled))
        .unwrap_or_default()
}

/// One engine op, in process (`gamelib_engine::dispatch`): the same wire value the TypeScript sent through `rustInvoke`.
/// The engine holds its own shutdown registrant for the call (`guarded`) and spawns through `gamelib-proc`, so the
/// head adds neither (T-97-20). `Err` is the op's fixed word, or [`NOT_READY`] before the engine context is installed.
async fn engine_op(
    ctx: Option<Arc<EngineCtx>>,
    op: &'static str,
    args: Value,
) -> Result<Value, String> {
    let ctx = ctx.ok_or_else(|| NOT_READY.to_string())?;
    gamelib_engine::dispatch(op, &[args], &ctx).await
}

/// [`EnginePorts`] over `gamelib-engine`, in process, and the bridge's verdict store.
///
/// | Port method | Production |
/// | --- | --- |
/// | `decide_launch` | the `engine_decide_launch` op (`decision::launch::decide_launch_engine`) |
/// | `prepare_bottle` | the `engine_bottle_prepare` op (`bottles::switch::prepare_bottle_for_engine`) |
/// | `record_decision` | the `engine_state_record_decision` op (`state::engine_state::record_launch_decision`) |
/// | `ensure_pinned_engine` | the `engine_fallback_ensure` op (`fallback::ensure::ensure_pinned_engine`) |
/// | `clear_selection`, `is_crossover_missing` | the `engine_selection_clear` and `engine_is_crossover_missing` ops |
/// | `monitor_phase` | the session registry's phase (`steambridge_session_phase`'s answer), `running` when it cannot answer |
///
/// No op is new and nothing here spawns or arms a timer: each op is a `gamelib-engine` call that holds its own
/// `global()` shutdown registrant and spawns through `gamelib-proc`.
pub struct ProdEnginePorts {
    engine: EngineProvider,
    store: Arc<dyn BridgeStore>,
}

impl ProdEnginePorts {
    pub fn new(
        engine: impl Fn() -> Option<Arc<EngineCtx>> + Send + Sync + 'static,
        store: Arc<dyn BridgeStore>,
    ) -> ProdEnginePorts {
        ProdEnginePorts {
            engine: Box::new(engine),
            store,
        }
    }
}

impl EnginePorts for ProdEnginePorts {
    fn stored_override(&self, app_id: &str) -> Value {
        // `readSteamEngineOverride`: `engineOverride` (the generic Engine control) wins, then the older
        // `steamEngineOverride`. Unvalidated: the decision parses the closed grammar.
        let Some(ctx) = (self.engine)() else {
            return Value::Null;
        };
        let Some(entry) = gamelib_engine::config::read_stored_game_config(&ctx, app_id) else {
            return Value::Null;
        };
        match entry.get("engineOverride") {
            Some(generic @ Value::String(_)) => generic.clone(),
            _ => entry
                .get("steamEngineOverride")
                .cloned()
                .unwrap_or(Value::Null),
        }
    }

    fn wine_bin_hints(&self) -> Vec<String> {
        wine_bin_hints()
    }

    fn monitor_phase(&self, app_id: &str) -> BoxFuture<Option<String>> {
        // `liveLaunchPhase` and `guardedMonitorPhase`: a non-Steam id is not asked; a session context that cannot answer
        // (not installed, or the quit began) reads `running`, never idle, because every reader is a guard (96.2 WR-02).
        let phase = if !is_steam_app_id(app_id) {
            None
        } else {
            match crate::session::current() {
                Some(session) if !session.shutdown.token().is_cancelled() => {
                    session.registry.monitor_phase(app_id).map(str::to_string)
                }
                _ => Some("running".to_string()),
            }
        };
        Box::pin(async move { phase })
    }

    fn is_crossover_missing(&self, hint_wine_bins: Vec<String>) -> BoxFuture<Result<bool, String>> {
        let ctx = (self.engine)();
        Box::pin(async move {
            let reply = engine_op(
                ctx,
                "engine_is_crossover_missing",
                json!({ "hintWineBins": hint_wine_bins }),
            )
            .await?;
            Ok(reply == Value::Bool(true))
        })
    }

    fn pin_facts(&self, bottle: &str) -> PinFacts {
        let Some(ctx) = (self.engine)() else {
            return PinFacts {
                marker_kind: None,
                current_pin_id: String::new(),
                current_pin_installed: false,
                restore_needs_absent_pin: false,
            };
        };
        let current = gamelib_engine::pins::pins()
            .ok()
            .map(|table| &table.current);
        PinFacts {
            marker_kind: gamelib_engine::engines::read_bottle_engine_marker_kind(&ctx, bottle),
            current_pin_id: current.map(|pin| pin.id.clone()).unwrap_or_default(),
            current_pin_installed: current
                .is_some_and(|pin| gamelib_engine::engines::is_pinned_engine_installed(&ctx, pin)),
            restore_needs_absent_pin: gamelib_engine::bottles::marker::restore_needs_absent_pin(
                &ctx, bottle,
            ),
        }
    }

    fn decide_launch(&self, request: Value) -> BoxFuture<Result<Value, String>> {
        Box::pin(engine_op((self.engine)(), "engine_decide_launch", request))
    }

    fn ensure_pinned_engine(&self, pin_id: &str, app_id: &str) -> BoxFuture<EnsureOutcome> {
        let ctx = (self.engine)();
        let request = json!({ "pinId": pin_id, "appName": app_id, "runner": STEAM_RUNNER });
        Box::pin(async move {
            // Rust downloads, verifies and extracts, and sends the `engine-download` statuses (and `done` on a failure or
            // an abort) itself. A rejected call never reached it, so the head closes the status (`clearStatus`).
            match engine_op(ctx, "engine_fallback_ensure", request).await {
                Err(error) => EnsureOutcome::Failed {
                    reason: "download-failed".to_string(),
                    error,
                    close_status: true,
                },
                Ok(reply) => match reply.get("ok").and_then(Value::as_bool) {
                    Some(true) => EnsureOutcome::Ready,
                    Some(false) if reply.get("aborted").and_then(Value::as_bool) == Some(true) => {
                        EnsureOutcome::Aborted
                    }
                    Some(false) => EnsureOutcome::Failed {
                        reason: reply
                            .get("reason")
                            .and_then(Value::as_str)
                            .unwrap_or("download-failed")
                            .to_string(),
                        error: reply
                            .get("error")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_string(),
                        close_status: false,
                    },
                    None => EnsureOutcome::Failed {
                        reason: "download-failed".to_string(),
                        error: "unexpected engine download reply".to_string(),
                        close_status: true,
                    },
                },
            }
        })
    }

    fn path_exists(&self, path: &str) -> bool {
        std::path::Path::new(path).exists()
    }

    fn register_selection(&self, app_id: &str, selection: &EngineSelection) {
        // Quiet (the bridge's own reads see it, no `engineSelectionChanged` frame) and unlogged (the head logged
        // `Engine: <key> uses <label>` itself, as `setSteamEngineSelection` did).
        if let Some(ctx) = (self.engine)() {
            ctx.registry
                .set_engine_selection_quiet(None, app_id, selection.clone());
        }
    }

    fn prepare_bottle(&self, request: Value) -> BoxFuture<Result<Value, String>> {
        Box::pin(engine_op((self.engine)(), "engine_bottle_prepare", request))
    }

    fn restore_pin_id(&self, bottle: &str) -> String {
        // `(marker?.pinId ? pinById(marker.pinId) : null) ?? ENGINE_PINS.current`
        let Some(ctx) = (self.engine)() else {
            return String::new();
        };
        gamelib_engine::bottles::marker::read_marker_summary(&ctx, bottle)
            .and_then(|marker| marker.pin_id)
            .and_then(|id| gamelib_engine::ids::pin_by_id(&id).map(|pin| pin.id.clone()))
            .or_else(|| {
                gamelib_engine::pins::pins()
                    .ok()
                    .map(|table| table.current.id.clone())
            })
            .unwrap_or_default()
    }

    fn record_decision(&self, request: Value) -> BoxFuture<Result<Value, String>> {
        Box::pin(engine_op(
            (self.engine)(),
            "engine_state_record_decision",
            request,
        ))
    }

    fn state_facts(&self, app_id: &str) -> Value {
        let found_bottle = (self.engine)().and_then(|ctx| {
            gamelib_steaminstall::bridge_facts::find_bridge_install_bottle(
                &ctx.paths.user_home,
                app_id,
            )
        });
        let verdict = read_bridge_verdict(self.store.as_ref(), app_id);
        engine_state_facts(
            app_id,
            found_bottle.as_deref(),
            is_drm_mode_from_verdict(verdict.as_ref()),
        )
    }

    fn clear_selection(&self, app_id: &str) -> BoxFuture<Result<(), String>> {
        let ctx = (self.engine)();
        let request = json!({ "key": app_id });
        Box::pin(async move {
            engine_op(ctx, "engine_selection_clear", request)
                .await
                .map(|_| ())
        })
    }

    fn reconcile_marker(&self, bottle: &str) -> BoxFuture<Result<Value, String>> {
        let ctx = (self.engine)();
        let request = json!({ "bottleName": bottle });
        Box::pin(engine_op(ctx, "engine_bottle_reconcile_marker", request))
    }

    fn hold_page_probes(&self, bottle: &str) -> BoxFuture<Box<dyn std::any::Any + Send>> {
        let ctx = (self.engine)();
        let bottle = bottle.to_string();
        Box::pin(async move {
            match ctx {
                Some(ctx) => Box::new(
                    gamelib_engine::state::engine_state::hold_page_probes(&ctx, &bottle).await,
                ) as Box<dyn std::any::Any + Send>,
                // No engine context yet, so nothing can probe either.
                None => Box::new(()),
            }
        })
    }

    fn preflight_crossover(&self, request: Value) -> BoxFuture<Result<Value, String>> {
        Box::pin(engine_op(
            (self.engine)(),
            "engine_preflight_crossover",
            request,
        ))
    }
}

/// [`SettingsSource`] over the engine context: the merged global config `GlobalConfig.getSettings()` answered
/// (`gamelib_engine::config::global_settings_merged`: factory defaults, `defaultSettings`, the legacy prefix backfill), the engine's
/// CrossOver locator and selection registry, and `buildFallbackGameSettings` (`tool_settings`).
pub struct ProdSettingsSource {
    engine: EngineProvider,
    facts: SettingsFactsProvider,
}

/// The process facts the merged global settings read (`getFactoryDefaults()`): the shell fills them.
type SettingsFactsProvider = Box<dyn Fn() -> SettingsFacts + Send + Sync>;

/// The protected bottle names, read per launch (see [`protected_bottle_names`]).
pub type ProtectedNamesProvider = Arc<dyn Fn() -> Vec<String> + Send + Sync>;

impl ProdSettingsSource {
    pub fn new(
        engine: impl Fn() -> Option<Arc<EngineCtx>> + Send + Sync + 'static,
        facts: impl Fn() -> SettingsFacts + Send + Sync + 'static,
    ) -> ProdSettingsSource {
        ProdSettingsSource {
            engine: Box::new(engine),
            facts: Box::new(facts),
        }
    }
}

impl SettingsSource for ProdSettingsSource {
    fn global_settings(&self) -> Value {
        match (self.engine)() {
            Some(ctx) => Value::Object(gamelib_engine::config::global_settings_merged(
                &ctx,
                &(self.facts)(),
            )),
            None => json!({}),
        }
    }

    fn crossover_wine(&self, label: &str) -> Option<Value> {
        // `resolveCrossoverWine`: the sync fast path (the hinted wine binaries and the two default install locations),
        // and only when CrossOver's own `wine` is on disk.
        let ctx = (self.engine)()?;
        let home = ctx.paths.user_home.to_string_lossy().into_owned();
        let bin_dir = ctx
            .crossover_locator
            .resolve_bin_dir_sync(&home, &wine_bin_hints())?;
        let bin = std::path::Path::new(&bin_dir).join("wine");
        bin.exists().then(|| {
            json!({
                "bin": bin.to_string_lossy(),
                "name": label,
                "type": "crossover",
                "wineserver": std::path::Path::new(&bin_dir).join("wineserver").to_string_lossy(),
            })
        })
    }

    fn engine_selection(&self, app_id: &str) -> Option<NonCrossoverEngine> {
        let ctx = (self.engine)()?;
        ctx.registry
            .get_engine_selection(app_id)
            .and_then(|selection| selection.engine().cloned())
    }

    fn has_selection(&self, app_id: &str) -> bool {
        (self.engine)().is_some_and(|ctx| ctx.registry.get_engine_selection(app_id).is_some())
    }

    fn fallback_settings(&self, bottle: &str, engine: &NonCrossoverEngine, base: &Value) -> Value {
        match (self.engine)() {
            Some(ctx) => gamelib_engine::tool_settings::build_fallback_game_settings(
                &ctx, bottle, engine, base,
            ),
            None => base.clone(),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The launch head's own fills (97-10)
// ---------------------------------------------------------------------------------------------

/// `bridgeBottleFacts`: the 96.1 facts of `app_id`'s bottle, from the engine's selection registry (the registered
/// non-CrossOver engine's wineserver) and the head's runner registry (the registered runner's wineserver directory, whatever
/// its kind: the TypeScript read `getDrmBridgeRunner`, which holds the DRM and the overlay clone alike, 97.2-05). The protected
/// names are a fact only the shell holds (the stored Phase 17 bottle name and the shared CrossOver bottle) and the 96.1 guard
/// refuses `GameLibSteam` itself; the caller hands them in (see [`protected_bottle_names`]). The wine binaries that hint where CrossOver lives
/// are the persisted ones the engine reads too.
pub fn bottle_facts_of(
    engine: Option<&EngineCtx>,
    runners: &RunnerRegistry,
    app_id: &str,
    protected_names: Vec<String>,
) -> BottleFacts {
    let registered_wineserver_bin = engine
        .and_then(|ctx| ctx.registry.get_engine_selection(app_id))
        .and_then(|selection| selection.engine().map(|e| e.wineserver_bin.clone()));
    let drm_runner_bin_dir = runners.get(app_id).and_then(|entry| runner_bin_dir(&entry));
    BottleFacts {
        protected_names,
        drm_runner_bin_dir,
        registered_wineserver_bin,
        hint_wine_bins: wine_bin_hints(),
    }
}

/// The two protected bottle names as the TypeScript held them (`protectedBottleNames`): the stored Phase 17 `bottleName`,
/// then the merged `wineCrossoverBottle`, each trimmed, empty ones dropped, in that order.
pub fn protected_bottle_names(
    stored_bottle_name: Option<&str>,
    crossover_bottle: Option<&str>,
) -> Vec<String> {
    [stored_bottle_name, crossover_bottle]
        .into_iter()
        .flatten()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_string)
        .collect()
}

/// [`HeadOps`] over the bridge context, the session context and the engine context: the exe resolve and the placement
/// (`launch_exe`, `place`, in process), the read-only DRM stamps (`drm_stamp`), the bottle's facts, the session's flags and
/// settle (`SessionCtx::library`, `SessionCtx::bottle`), and the launch op itself (`session::launch::launch`, in process: no
/// new op and no new spawn).
///
/// The two calls that can wait on the network or the disk (the exe resolve's PICS reads and the placement's scans) run on the
/// blocking pool under a `steambridge` registrant, so a quit waits for them or names them at the exit deadline, and nothing
/// blocks the runtime the head runs on.
///
/// Dark until the 97.3 cutover (D-13): no production code constructs one.
pub struct ProdHeadOps {
    bridge: BridgeCtx,
    session: Arc<SessionCtx>,
    engine: EngineProvider,
    runners: Arc<RunnerRegistry>,
    fixes: Arc<dyn FixReporter>,
    protected_names: ProtectedNamesProvider,
}

/// The registrant the head's blocking reads hold while they run.
pub(super) const HEAD_BLOCKING_REGISTRANT: &str = "steambridge-head-blocking";

impl ProdHeadOps {
    pub fn new(
        bridge: BridgeCtx,
        session: Arc<SessionCtx>,
        engine: impl Fn() -> Option<Arc<EngineCtx>> + Send + Sync + 'static,
        runners: Arc<RunnerRegistry>,
        fixes: Arc<dyn FixReporter>,
        protected_names: ProtectedNamesProvider,
    ) -> ProdHeadOps {
        ProdHeadOps {
            bridge,
            session,
            engine: Box::new(engine),
            runners,
            fixes,
            protected_names,
        }
    }

    /// Runs `work` on the blocking pool holding a shutdown registrant, `None` when the pool task did not finish.
    fn blocking<T: Send + 'static>(
        &self,
        work: impl FnOnce(&BridgeCtx) -> T + Send + 'static,
    ) -> BoxFuture<Option<T>> {
        let bridge = self.bridge.clone();
        let held = self.bridge.shutdown.register(HEAD_BLOCKING_REGISTRANT);
        Box::pin(async move {
            tokio::task::spawn_blocking(move || {
                let _held = held;
                work(&bridge)
            })
            .await
            .ok()
        })
    }
}

impl HeadOps for ProdHeadOps {
    fn settle_cancel(&self, app_id: &str) -> BoxFuture<()> {
        let settle = self.session.bottle.settle_cancel(app_id);
        Box::pin(async move {
            let _ = settle.await;
        })
    }

    fn set_running(&self, app_id: &str, running: bool) {
        self.session.library.set_running(app_id, running);
    }

    fn session_live(&self, app_id: &str) -> bool {
        self.session.registry.generation_of(app_id).is_some()
    }

    fn mark_failed(&self, app_id: &str) -> BoxFuture<()> {
        self.session.library.mark_failed(app_id)
    }

    fn resolve_launch_exe(&self, app_id: &str, offline: bool) -> BoxFuture<Option<PathBuf>> {
        let app_id = app_id.to_string();
        let work = self.blocking(move |bridge| resolve_launch_exe(bridge, &app_id, offline));
        Box::pin(async move { work.await.flatten() })
    }

    fn bottle_ready(&self, bottle: &str) -> bool {
        is_bridge_bottle_ready(&self.bridge.paths.user_home, bottle)
    }

    fn file_exists(&self, path: &Path) -> bool {
        path.exists()
    }

    fn detect_launch_drm(&self, bottle: &str, exe: &Path) -> LaunchDrm {
        let bottle_dir = bottle_dir(&self.bridge.paths.user_home, bottle);
        let found = detect_launch_drm_wrapper(&self.bridge, &bottle_dir, exe);
        let ceg_markers = if found.drm_wrapper == Some(Wrapper::Steamstub) {
            match detect_exe_steam_drm(&self.bridge, &found.drm_exe) {
                DrmSignal::Ceg(markers) => markers,
                DrmSignal::Absent | DrmSignal::Clean => Vec::new(),
            }
        } else {
            Vec::new()
        };
        LaunchDrm {
            wrapper: found.drm_wrapper,
            exe: found.drm_exe,
            ceg_markers,
        }
    }

    fn place_shim(&self, args: PlaceArgs) -> BoxFuture<Result<Value, String>> {
        let work = self.blocking(move |bridge| place_shim(bridge, &args).to_json());
        Box::pin(async move { work.await.ok_or_else(|| PLACE_DROPPED.to_string()) })
    }

    fn launch_working_dir(&self, app_id: &str) -> Option<PathBuf> {
        resolve_launch_working_dir(&self.bridge, app_id)
    }

    fn launch_arguments(&self, app_id: &str) -> Vec<String> {
        resolve_launch_arguments(&self.bridge, app_id)
    }

    fn bottle_facts(&self, app_id: &str) -> Result<BottleFacts, String> {
        let engine = (self.engine)();
        Ok(bottle_facts_of(
            engine.as_deref(),
            &self.runners,
            app_id,
            (self.protected_names)(),
        ))
    }

    fn user_game_env(&self, app_id: &str) -> Result<Vec<EnvEntry>, String> {
        let ctx = (self.engine)().ok_or(NOT_READY)?;
        let Some(entry) = gamelib_engine::config::read_stored_game_config(&ctx, app_id) else {
            return Ok(Vec::new());
        };
        Ok(entry
            .get("enviromentOptions")
            .cloned()
            .and_then(|env| serde_json::from_value(env).ok())
            .unwrap_or_default())
    }

    fn report_ceg(&self, app_id: &str) {
        self.fixes.report_ceg(app_id);
    }

    fn before_script(&self, app_id: &str, bottle: &str) -> BoxFuture<bool> {
        let prefix = bottle_dir(&self.session.user_home, bottle);
        self.session.scripts.before(app_id, Some(prefix))
    }

    fn after_script(&self, app_id: &str) {
        self.session.scripts.after(app_id);
    }

    fn launch(&self, parts: LaunchParts) -> BoxFuture<LaunchAnswer> {
        let session = self.session.clone();
        Box::pin(async move {
            // A built input the op's own decode or path check refuses is a launch that did not start (the op answered
            // the same, D-11): the same confinement over the session context's home and app folder (WR-01).
            let input = match launch_input_with_plan(
                &parts,
                &session.user_home,
                &session.app_folder,
                unix_ms_now(),
            ) {
                Ok(input) => input,
                Err(word) => {
                    // The word is fixed and names no path (T-28-04); without this line a refused Play leaves no trace.
                    log::warn!("{}", refused_launch_line(&parts.app_id, &word));
                    return LaunchAnswer {
                        started: false,
                        generation: None,
                        helper: None,
                        cloud: CloudVerdict::NOT_ASKED,
                    };
                }
            };
            launch(&session, input).await
        })
    }
}

/// The launch op's input for `parts`, confined to the session's home and app folder, carrying the reaction plan built from
/// `parts` with `started_ms`, the wall time taken just before the session launch (97.2-RESEARCH A6, carry-forward (c)).
/// `Err` is the op's own fixed word, when its decode or path check refuses the input.
fn launch_input_with_plan(
    parts: &LaunchParts,
    user_home: &Path,
    app_folder: &Path,
    started_ms: i64,
) -> Result<crate::session::launch::LaunchInput, String> {
    let mut input = build_confined_launch_input(parts, user_home, app_folder)?;
    input.plan = parts.reaction_plan(started_ms);
    Ok(input)
}

/// The line a refused launch input writes: the app id and the refusal's fixed word.
fn refused_launch_line(app_id: &str, word: &str) -> String {
    format!(
        "SteamGame: appId {} bridge launch refused before it started: {word}",
        notices::log_id(app_id)
    )
}

/// Wall time in Unix milliseconds (the attach watch's console-log match reads it; it is not the session clock).
fn unix_ms_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| i64::try_from(elapsed.as_millis()).unwrap_or(0))
}

/// What the placement answers when its pool task did not finish.
const PLACE_DROPPED: &str = "steambridge:head-place-dropped";

/// The OS toast: a title and a body.
pub type ToastFn = Box<dyn Fn(&str, &str) + Send + Sync>;

/// The library's title of an app.
pub type TitleFn = Box<dyn Fn(&str) -> String + Send + Sync>;

/// The notice counter's next value.
pub type SeqFn = Box<dyn Fn() -> Result<Value, String> + Send + Sync>;

/// What only the shell owns of the notices' world, as closures the 97.3 cutover fills: the OS toast, the two window raises, the
/// library's titles and the notice counter. [`HeadNoticeHost`] adds what the head owns itself: the display-ack table and the
/// DRM notice latch.
pub struct HostEffects {
    /// Hands the toast `title` and `body` to the OS notification service. Best effort.
    pub toast: ToastFn,
    /// `appState.raiseMainWindow()`.
    pub raise_main_window: Box<dyn Fn() + Send + Sync>,
    /// `appState.raiseMainWindowForInAppDialog()`.
    pub raise_for_in_app_dialog: Box<dyn Fn() + Send + Sync>,
    /// The library's title of an app; empty when the library does not hold it.
    pub library_title: TitleFn,
    /// `steampoll_next_notice_seq`.
    pub next_notice_seq: SeqFn,
    /// Starts the 15 s expiry for one tracked ack (`ack_id` is the `head:` id): a task on the shell's runtime that holds a
    /// shutdown registrant and calls [`HeadNoticeHost::expire`] when nothing confirmed it. Called once per tracked ack,
    /// after the ack is in the table.
    pub start_ack_timer: Arc<dyn Fn(String) + Send + Sync>,
}

/// The prefix of an ack id the head issues, so the TypeScript `dialogDisplayed` handler forwards it to Rust and keeps its own
/// ids (and the engine's `engine:` ids) where they were.
pub const HEAD_ACK_PREFIX: &str = "head:";

/// The settle of one tracked display ack.
type AckSettle = Box<dyn FnOnce(AckResult) + Send>;

/// One tracked ack: when it was issued, and its settle.
struct TrackedAck {
    issued_at: Instant,
    settle: AckSettle,
}

/// [`NoticeHost`] over [`HostEffects`], with the head's own display-ack table and DRM notice latch (`displayAcks.ts`,
/// `drmNotice.claim`).
///
/// The table holds an ack's settle until the renderer confirms it ([`HeadNoticeHost::confirm`]) or the caller's timer runs out
/// ([`HeadNoticeHost::expire`]). The 15 s timer is not here: a timer is a task, and a task belongs to the shell's runtime with a
/// shutdown registrant; the shell supplies it as [`HostEffects::start_ack_timer`], which [`NoticeHost::track_ack`] calls once
/// per tracked ack, and it calls `expire`.
pub struct HeadNoticeHost {
    effects: HostEffects,
    acks: Mutex<BTreeMap<String, TrackedAck>>,
    latch: Mutex<BTreeSet<String>>,
    issued: AtomicU64,
}

impl HeadNoticeHost {
    pub fn new(effects: HostEffects) -> HeadNoticeHost {
        HeadNoticeHost {
            effects,
            acks: Mutex::new(BTreeMap::new()),
            latch: Mutex::new(BTreeSet::new()),
            issued: AtomicU64::new(0),
        }
    }

    fn take_ack(&self, ack_id: &str) -> Option<TrackedAck> {
        self.acks
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(ack_id)
    }

    /// The renderer echoed `ack_id` back after `elapsed_ms`: the dialog was shown. `false` for an id nobody tracks.
    pub fn confirm(&self, ack_id: &str, elapsed_ms: u64) -> bool {
        self.take_ack(ack_id)
            .map(|ack| (ack.settle)(AckResult::Confirmed { elapsed_ms }))
            .is_some()
    }

    /// The renderer echoed `ack_id` back: the dialog was shown. The elapsed time is the head's own, from the instant it issued
    /// the ack. `false` for an id nobody tracks or one already settled.
    pub fn confirm_now(&self, ack_id: &str) -> bool {
        self.take_ack(ack_id)
            .map(|ack| {
                let elapsed_ms =
                    u64::try_from(ack.issued_at.elapsed().as_millis()).unwrap_or(u64::MAX);
                (ack.settle)(AckResult::Confirmed { elapsed_ms });
            })
            .is_some()
    }

    /// Nothing came back within `timeout_ms`. `false` for an id nobody tracks.
    pub fn expire(&self, ack_id: &str, timeout_ms: u64) -> bool {
        self.take_ack(ack_id)
            .map(|ack| (ack.settle)(AckResult::Unconfirmed { timeout_ms }))
            .is_some()
    }

    /// How many acks wait on the renderer.
    pub fn pending(&self) -> usize {
        self.acks.lock().unwrap_or_else(|e| e.into_inner()).len()
    }
}

impl NoticeHost for HeadNoticeHost {
    fn toast(&self, title: &str, body: &str) {
        (self.effects.toast)(title, body);
    }

    fn raise_main_window(&self) {
        (self.effects.raise_main_window)();
    }

    fn raise_for_in_app_dialog(&self) {
        (self.effects.raise_for_in_app_dialog)();
    }

    fn new_ack_id(&self) -> String {
        format!(
            "{HEAD_ACK_PREFIX}ack-{}",
            self.issued.fetch_add(1, Ordering::SeqCst) + 1
        )
    }

    fn track_ack(&self, ack_id: &str, on_settle: Box<dyn FnOnce(AckResult) + Send>) {
        self.acks.lock().unwrap_or_else(|e| e.into_inner()).insert(
            ack_id.to_string(),
            TrackedAck {
                issued_at: Instant::now(),
                settle: on_settle,
            },
        );
        // After the insert and with the lock released: the timer's expire takes the same lock.
        (self.effects.start_ack_timer)(ack_id.to_string());
    }

    fn claim_drm_notice(&self, key: &str) -> bool {
        self.latch
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(key.to_string())
    }

    fn library_title(&self, app_id: &str) -> String {
        (self.effects.library_title)(app_id)
    }

    fn next_notice_seq(&self) -> Result<Value, String> {
        (self.effects.next_notice_seq)()
    }
}

#[cfg(test)]
mod head_tests {
    use std::sync::atomic::AtomicUsize;

    use gamelib_core::shutdown::Shutdown;

    use super::*;
    use crate::install::test_fakes::MemStore;
    use crate::ports::test_support::NoCm;
    use crate::ports::BridgePaths;
    use crate::prod::InProcessScans;

    fn ops_over(home: &std::path::Path) -> ProdHeadOps {
        ops_over_session(home, SessionCtx::new(Shutdown::new()))
    }

    fn ops_over_session(home: &std::path::Path, session: SessionCtx) -> ProdHeadOps {
        let bridge = BridgeCtx {
            store: MemStore::with_entries(&[]),
            paths: BridgePaths {
                user_home: home.to_path_buf(),
                built_shim86: home.join("built/steam_api.dll"),
                built_shim64: home.join("built/steam_api64.dll"),
            },
            scans: Arc::new(InProcessScans),
            cm: Arc::new(NoCm),
            shutdown: Shutdown::new(),
        };
        struct NoFixes;
        impl FixReporter for NoFixes {
            fn report_ceg(&self, _app_id: &str) {}
        }
        ProdHeadOps::new(
            bridge,
            Arc::new(session),
            || None,
            Arc::new(RunnerRegistry::new()),
            Arc::new(NoFixes),
            Arc::new(Vec::new),
        )
    }

    /// WR-01 (97-12): the head's launch runs the op's path check over the session context's home and app folder, so a
    /// prefix-reading wine with a foreign prefix begins no session, and the stock CrossOver shape with the stored global
    /// prefix begins one (the default wine port is inert, so the spawn is refused: `started` false, a generation).
    #[tokio::test]
    async fn the_head_launch_refuses_what_the_op_refuses_and_starts_the_stock_global_wine_prefix_shape(
    ) {
        let dir = tempfile::tempdir().expect("temp dir");
        let (home, app_folder) = (dir.path().join("home"), dir.path().join("app"));
        let session = SessionCtx::new(Shutdown::new())
            .with_user_home(home.clone())
            .with_app_folder(app_folder);
        let ops = ops_over_session(&home, session);
        let parts_with = |kind: &str, prefix: &str| {
            let settings: gamelib_wine::wine_cmd::env::GameSettingsView =
                serde_json::from_value(serde_json::json!({
                    "wineVersion": { "bin": "/cx/wine", "name": "CX", "type": kind, "wineserver": "/cx/wineserver" },
                    "wineCrossoverBottle": "GameLibSteamBridge-206060",
                    "winePrefix": prefix,
                    "enviromentOptions": [],
                }))
                .expect("settings decode");
            LaunchParts {
                app_id: "206060".to_string(),
                offline: false,
                title: "Fixture".to_string(),
                exe_path: "/g/Game.exe".to_string(),
                install_root: None,
                helper: None,
                settings: settings.clone(),
                redist_settings: settings,
                command_parts: vec!["/g/Game.exe".to_string()],
                start_folder: "/g".to_string(),
                facts: crate::bottle::BottleFacts::default(),
                without_steam: None,
                drm: false,
                overlay: None,
                wine_log: None,
                drm_trace: None,
            }
        };
        let refused = ops.launch(parts_with("wine", "/tmp/other-prefix")).await;
        assert!(!refused.started);
        assert_eq!(refused.generation, None);
        assert_eq!(ops.session.registry.generation_of("206060"), None);
        let global = home.join("Games/GameLib/Prefixes/shared");
        let stock = ops
            .launch(parts_with("crossover", &global.to_string_lossy()))
            .await;
        assert!(!stock.started, "the inert wine port refuses the spawn");
        assert!(stock.generation.is_some(), "the launch began a session");
    }

    fn plain_parts() -> LaunchParts {
        let settings: gamelib_wine::wine_cmd::env::GameSettingsView =
            serde_json::from_value(serde_json::json!({
                "wineVersion": { "bin": "/cx/wine", "name": "CX", "type": "crossover", "wineserver": "/cx/wineserver" },
                "wineCrossoverBottle": "GameLibSteamBridge-206060",
                "winePrefix": "/home/Games/GameLib/Prefixes/shared",
                "enviromentOptions": [],
            }))
            .expect("settings decode");
        LaunchParts {
            app_id: "206060".to_string(),
            offline: false,
            title: "Fixture".to_string(),
            exe_path: "/g/Game.exe".to_string(),
            install_root: None,
            helper: None,
            settings: settings.clone(),
            redist_settings: settings,
            command_parts: vec!["/g/Game.exe".to_string()],
            start_folder: "/g".to_string(),
            facts: crate::bottle::BottleFacts::default(),
            without_steam: None,
            drm: false,
            overlay: None,
            wine_log: None,
            drm_trace: None,
        }
    }

    /// 97.3-06 (carry-forward (c)): a launch with an arm carries its reaction plan, stamped with the wall time of the call.
    #[test]
    fn a_drm_arm_launch_input_carries_its_reaction_plan_with_the_wall_time() {
        let home = std::path::Path::new("/home");
        let app = std::path::Path::new("/app");
        let mut parts = plain_parts();
        parts.drm = true;
        parts.overlay = Some(vec!["line".to_string()]);
        parts.drm_trace = Some(std::path::PathBuf::from("/app/trace.log"));
        let before = unix_ms_now();
        let input = launch_input_with_plan(&parts, home, app, unix_ms_now()).expect("builds");
        let after = unix_ms_now();
        let plan = input.plan;
        assert!(plan.overlay);
        assert!(!plan.without_steam);
        assert_eq!(plan.drm_trace, parts.drm_trace);
        assert!(
            (before..=after).contains(&plan.launch_started_ms) && after - before < 1000,
            "{} not within [{before}, {after}]",
            plan.launch_started_ms
        );
    }

    /// A plain TCP launch with no arm carries the default plan, which reacts to nothing.
    #[test]
    fn a_plain_launch_input_carries_the_default_plan() {
        let home = std::path::Path::new("/home");
        let app = std::path::Path::new("/app");
        let parts = plain_parts();
        let input = launch_input_with_plan(&parts, home, app, 5).expect("builds");
        assert!(!input.plan.overlay && !input.plan.without_steam && input.plan.drm_trace.is_none());
    }

    /// 97 WR-06: a launch the path check refuses keeps its fixed word, and its log line names no path.
    #[test]
    fn a_refused_launch_input_answers_its_word_and_the_line_names_no_path() {
        let home = std::path::Path::new("/home");
        let app = std::path::Path::new("/app");
        let mut parts = plain_parts();
        parts.wine_log = Some("/elsewhere/secret.wine.log".to_string());
        let word = launch_input_with_plan(&parts, home, app, 5)
            .err()
            .expect("the path check refuses a log outside the trace roots");
        assert_eq!(word, "steambridge_launch:bad-args");
        assert_eq!(
            refused_launch_line(&parts.app_id, &word),
            "SteamGame: appId 206060 bridge launch refused before it started: steambridge_launch:bad-args"
        );
    }

    #[test]
    fn bottle_ready_and_file_exists_read_the_fake_home() {
        let home = tempfile::tempdir().expect("a fake home");
        let ops = ops_over(home.path());
        let bottle = "GameLibSteamBridge-206060";
        assert!(!ops.bottle_ready(bottle));
        let dir = bottle_dir(home.path(), bottle);
        std::fs::create_dir_all(&dir).expect("make the bottle");
        std::fs::write(dir.join("cxbottle.conf"), "[Bottle]\n").expect("write the conf");
        assert!(ops.bottle_ready(bottle));
        let exe = dir.join("game.exe");
        assert!(!ops.file_exists(&exe));
        std::fs::write(&exe, b"MZ").expect("write the exe");
        assert!(ops.file_exists(&exe));
    }

    #[test]
    fn the_working_dir_is_none_without_a_stored_launch_target() {
        let home = tempfile::tempdir().expect("a fake home");
        let ops = ops_over(home.path());
        assert_eq!(ops.launch_working_dir("206060"), None);
        assert_eq!(ops.launch_working_dir("not-an-id"), None);
    }

    #[test]
    fn the_session_is_not_live_before_a_launch_and_the_facts_are_the_registries() {
        let home = tempfile::tempdir().expect("a fake home");
        let ops = ops_over(home.path());
        assert!(!ops.session_live("206060"));
        let facts = ops.bottle_facts("206060").expect("facts read");
        assert_eq!(facts.registered_wineserver_bin, None);
        assert_eq!(facts.drm_runner_bin_dir, None);
        assert!(facts.protected_names.is_empty());
    }

    #[test]
    fn a_dialog_over_the_head_host_settles_its_ack_once() {
        use crate::maintenance::ports::Copies;

        struct Plain;
        impl Copies for Plain {
            fn t(&self, _: &str, default: &str, _: &Map<String, Value>) -> String {
                default.to_string()
            }
            fn t_unescaped(&self, _: &str, default: &str, _: &Map<String, Value>) -> String {
                default.to_string()
            }
        }
        #[derive(Default)]
        struct Frames(Mutex<Vec<(String, Value)>>);
        impl Frontend for Frames {
            fn emit(&self, channel: &str, payload: Value) {
                self.0
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push((channel.to_string(), payload));
            }
            fn bus(&self, _: &str, _: Value) {}
        }

        let toasts = Arc::new(AtomicUsize::new(0));
        let raises = Arc::new(AtomicUsize::new(0));
        let (t, r) = (toasts.clone(), raises.clone());
        let host = Arc::new(HeadNoticeHost::new(HostEffects {
            toast: Box::new(move |_, _| {
                t.fetch_add(1, Ordering::SeqCst);
            }),
            raise_main_window: Box::new(move || {
                r.fetch_add(1, Ordering::SeqCst);
            }),
            raise_for_in_app_dialog: Box::new(|| {}),
            library_title: Box::new(|_| "Fixture".to_string()),
            next_notice_seq: Box::new(|| Ok(json!(7))),
            start_ack_timer: Arc::new(|_| {}),
        }));
        let frames = Arc::new(Frames::default());
        let ports = ProdNoticePorts::new(Arc::new(Plain), frames.clone(), host.clone());

        notices::notify_drm_mode_failed(&ports, "206060", notices::DrmStep::BottleStage, "boom");
        assert_eq!(toasts.load(Ordering::SeqCst), 1);
        assert_eq!(raises.load(Ordering::SeqCst), 1);
        assert_eq!(host.pending(), 1, "the dialog's ack waits on the renderer");
        let frames = frames.0.lock().unwrap_or_else(|e| e.into_inner()).clone();
        assert!(frames.iter().any(|(channel, _)| channel == "showDialog"));

        // The latch: the same step's notice is shown once per session, the log line every time.
        notices::notify_drm_mode_failed(&ports, "206060", notices::DrmStep::BottleStage, "boom");
        assert_eq!(toasts.load(Ordering::SeqCst), 1);

        assert!(host.confirm("head:ack-1", 12));
        assert!(!host.confirm("head:ack-1", 12), "an ack settles once");
        assert_eq!(host.pending(), 0);
        assert_eq!(ports.library_title("206060"), "Fixture");
    }
}

#[cfg(test)]
mod tests {
    use gamelib_core::clock::SystemClock;
    use gamelib_core::shutdown::Shutdown;
    use gamelib_engine::ctx::{EnginePaths, Platform};
    use gamelib_store::host::StoreHost;

    use super::*;

    /// An engine context over a path that is never touched: the online flag is all these tests read.
    fn engine() -> Arc<EngineCtx> {
        let root = PathBuf::from("/nonexistent-gamelib-head-prod-test");
        Arc::new(EngineCtx::new(
            Arc::new(StoreHost::new()),
            Arc::new(SystemClock),
            Platform::Mac,
            EnginePaths {
                tools_path: root.join("tools"),
                user_data: root.join("userData"),
                app_folder: root.join("app"),
                user_home: root.clone(),
                temp: root.join("tmp"),
            },
            Shutdown::new(),
        ))
    }

    #[test]
    fn a_flag_that_was_never_set_reads_as_unknown_and_never_as_offline() {
        // `false` is both "offline" and "not yet probed" in `engine_set_online`'s one boolean, so it can only be Unknown.
        let ctx = engine();
        let probe = {
            let ctx = Arc::clone(&ctx);
            ProdConnectivity::new(move || Some(Arc::clone(&ctx)))
        };
        assert_eq!(probe.status(), MonitorStatus::Unknown);
        ctx.set_online(true);
        assert_eq!(probe.status(), MonitorStatus::Online);
        ctx.set_online(false);
        assert_eq!(probe.status(), MonitorStatus::Unknown);
    }

    #[test]
    fn the_monitors_three_words_reach_the_status_the_head_reads() {
        let ctx = engine();
        let probe = {
            let ctx = Arc::clone(&ctx);
            ProdConnectivity::new(move || Some(Arc::clone(&ctx)))
        };
        ctx.set_connectivity(OnlineStatus::Offline);
        assert_eq!(probe.status(), MonitorStatus::Offline);
        assert!(!ctx.is_online());
        ctx.set_connectivity(OnlineStatus::Online);
        assert_eq!(probe.status(), MonitorStatus::Online);
        ctx.set_connectivity(OnlineStatus::Unknown);
        assert_eq!(probe.status(), MonitorStatus::Unknown);
    }

    #[test]
    fn a_fresh_offline_finding_leaves_the_engine_status_unchanged() {
        let ctx = engine();
        ctx.set_online(true);
        let probe = {
            let ctx = Arc::clone(&ctx);
            ProdConnectivity::new(move || Some(Arc::clone(&ctx)))
        };
        assert_eq!(probe.on_fresh_offline("launch 1", "no-interface"), Ok(()));
        assert!(ctx.is_online(), "the finding is logged, not written");
        assert_eq!(ctx.connectivity(), OnlineStatus::Online);
        let none = ProdConnectivity::new(|| None);
        assert_eq!(none.status(), MonitorStatus::Unknown);
        assert_eq!(
            none.on_fresh_offline("launch 1", "no-interface"),
            Err(NOT_READY.to_string())
        );
    }

    #[cfg(unix)]
    #[test]
    fn iface_usable_needs_up_and_running() {
        let (up, running) = (libc::IFF_UP as u32, libc::IFF_RUNNING as u32);
        assert!(iface_usable(up | running));
        assert!(!iface_usable(up));
        assert!(!iface_usable(running));
        assert!(!iface_usable(0));
    }

    #[test]
    fn the_probe_asks_the_two_hosts_under_the_cap() {
        let probe = ProdConnectivity::new(|| None);
        assert_eq!(probe.hosts(), ["github.com", "gog.com"]);
        assert_eq!(probe.timeout(), Duration::from_millis(1500));
    }

    #[cfg(unix)]
    #[test]
    fn the_interfaces_read_through_getifaddrs_name_the_loopback_as_internal() {
        let interfaces = read_interfaces().expect("the interface list reads");
        assert!(
            interfaces
                .iter()
                .any(|i| i.internal && i.family == IfaceFamily::V4 && i.address == "127.0.0.1"),
            "{interfaces:?}"
        );
        // Whatever else the machine has, an internal address never counts as routable.
        let internal_only: Vec<IfaceInfo> = interfaces.into_iter().filter(|i| i.internal).collect();
        assert!(!super::super::connectivity::has_routable_address(
            &internal_only
        ));
    }

    #[tokio::test]
    async fn a_lookup_of_localhost_resolves_through_the_system_resolver() {
        // `localhost` is answered from the hosts file: no network is reached.
        let probe = ProdConnectivity::new(|| None);
        assert_eq!(probe.lookup("localhost").await, Ok(()));
    }

    // -----------------------------------------------------------------------------------------
    // The engine ports (97-09)
    // -----------------------------------------------------------------------------------------

    /// A store with no record for any app.
    struct NoStore;

    impl BridgeStore for NoStore {
        fn bridge_record(&self, _app_id: &str) -> Option<Value> {
            None
        }
        fn replace_bridge_record(&self, _a: &str, _r: Option<Value>) -> Result<bool, String> {
            Err("read-only".to_string())
        }
    }

    /// An engine context over a real directory, which its `GamesConfig` and bottles live in.
    fn engine_in(root: &std::path::Path) -> Arc<EngineCtx> {
        Arc::new(EngineCtx::new(
            Arc::new(StoreHost::new()),
            Arc::new(SystemClock),
            Platform::Mac,
            EnginePaths {
                tools_path: root.join("tools"),
                user_data: root.join("app"),
                app_folder: root.join("app"),
                user_home: root.join("home"),
                temp: root.join("tmp"),
            },
            Shutdown::new(),
        ))
    }

    fn ports_over(ctx: &Arc<EngineCtx>) -> ProdEnginePorts {
        let ctx = Arc::clone(ctx);
        ProdEnginePorts::new(move || Some(Arc::clone(&ctx)), Arc::new(NoStore))
    }

    #[test]
    fn merged_settings_backfill_the_legacy_prefix() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("app")).unwrap();
        std::fs::write(
            dir.path().join("app/config.json"),
            r#"{"defaultSettings":{"defaultWinePrefix":"/legacy/prefixes","winePrefix":"~/Games/prefix"}}"#,
        )
        .unwrap();
        let ctx = engine_in(dir.path());
        let source =
            ProdSettingsSource::new(move || Some(Arc::clone(&ctx)), SettingsFacts::default);
        let settings = source.global_settings();
        assert_eq!(settings["defaultWinePrefixDir"], json!("/legacy/prefixes"));
        let home = dir.path().join("home");
        assert_eq!(
            settings["winePrefix"],
            json!(format!("{}/Games/prefix", home.to_string_lossy()))
        );
    }

    #[test]
    fn protected_names_are_trimmed_ordered_and_non_empty() {
        assert_eq!(
            protected_bottle_names(Some("  Steam "), Some("GameLibSteam")),
            vec!["Steam".to_string(), "GameLibSteam".to_string()]
        );
        assert!(protected_bottle_names(Some(""), None).is_empty());
        assert_eq!(
            protected_bottle_names(None, Some(" x ")),
            vec!["x".to_string()]
        );
        let facts = bottle_facts_of(None, &RunnerRegistry::new(), "1", vec!["a".into()]);
        assert_eq!(facts.protected_names, vec!["a".to_string()]);
    }

    #[tokio::test]
    async fn an_engine_context_that_is_not_installed_answers_the_fixed_word() {
        let ports = ProdEnginePorts::new(|| None, Arc::new(NoStore));
        assert_eq!(
            ports.decide_launch(json!({})).await,
            Err(NOT_READY.to_string())
        );
        assert_eq!(
            ports.prepare_bottle(json!({})).await,
            Err(NOT_READY.to_string())
        );
        assert_eq!(
            ports.record_decision(json!({})).await,
            Err(NOT_READY.to_string())
        );
        assert_eq!(
            ports.clear_selection("206060").await,
            Err(NOT_READY.to_string())
        );
        assert_eq!(
            ports.is_crossover_missing(Vec::new()).await,
            Err(NOT_READY.to_string())
        );
        assert!(matches!(
            ports.ensure_pinned_engine("p", "206060").await,
            EnsureOutcome::Failed {
                close_status: true,
                ..
            }
        ));
        assert_eq!(ports.stored_override("206060"), Value::Null);
        let pins = ports.pin_facts("GameLibSteamBridge-206060");
        assert!(pins.marker_kind.is_none() && !pins.current_pin_installed);
        assert!(!ports.path_exists("/nonexistent-gamelib-head-prod-test"));
        let settings = ProdSettingsSource::new(|| None, SettingsFacts::default);
        assert_eq!(settings.global_settings(), json!({}));
        assert!(settings.crossover_wine("x").is_none());
        assert!(settings.engine_selection("206060").is_none());
    }

    #[tokio::test]
    async fn a_phase_is_never_asked_for_an_app_id_that_is_not_a_steam_app_id() {
        let ports = ProdEnginePorts::new(|| None, Arc::new(NoStore));
        for bad in ["", "abc", "12345678901", "../1"] {
            assert_eq!(ports.monitor_phase(bad).await, None, "{bad:?}");
        }
    }

    #[test]
    fn the_stored_override_is_the_generic_key_then_the_older_steam_one() {
        let dir = tempfile::tempdir().unwrap();
        let games = dir.path().join("app/GamesConfig");
        std::fs::create_dir_all(&games).unwrap();
        let write = |app: &str, body: &str| {
            std::fs::write(games.join(format!("{app}.json")), body).unwrap()
        };
        write(
            "1",
            r#"{"1":{"engineOverride":"crossover","steamEngineOverride":"automatic"}}"#,
        );
        write("2", r#"{"2":{"steamEngineOverride":"pinned:x"}}"#);
        write(
            "3",
            r#"{"3":{"engineOverride":7,"steamEngineOverride":"crossover"}}"#,
        );
        write("4", r#"{"4":{"steamOverlayOverride":"off"}}"#);
        let ctx = engine_in(dir.path());
        let ports = ports_over(&ctx);
        assert_eq!(ports.stored_override("1"), json!("crossover"));
        // Unvalidated: the decision parses the closed grammar.
        assert_eq!(ports.stored_override("2"), json!("pinned:x"));
        // A generic key that is not text is not an override, so the older key answers.
        assert_eq!(ports.stored_override("3"), json!("crossover"));
        assert_eq!(ports.stored_override("4"), Value::Null);
        assert_eq!(ports.stored_override("5"), Value::Null);
    }

    #[tokio::test]
    async fn a_registered_selection_is_read_back_by_the_settings_source_and_cleared_by_the_op() {
        let dir = tempfile::tempdir().unwrap();
        let wine = dir.path().join("e/wine");
        let server = dir.path().join("e/wineserver");
        std::fs::create_dir_all(wine.parent().unwrap()).unwrap();
        std::fs::write(&wine, b"w").unwrap();
        std::fs::write(&server, b"s").unwrap();
        let ctx = engine_in(dir.path());
        let ports = ports_over(&ctx);
        let source = {
            let ctx = Arc::clone(&ctx);
            ProdSettingsSource::new(move || Some(Arc::clone(&ctx)), SettingsFacts::default)
        };
        let selection: EngineSelection = serde_json::from_value(json!({
            "kind": "pinned", "pinId": "p", "reason": "cx-missing",
            "wineBin": wine, "wineserverBin": server, "label": "Engine", "version": "1", "dxvk": null,
        }))
        .unwrap();
        assert!(source.engine_selection("206060").is_none());
        ports.register_selection("206060", &selection);
        assert_eq!(
            source.engine_selection("206060").map(|e| e.label),
            Some("Engine".to_string())
        );
        // The fallback settings are the engine's own builder, on the bottle's own directory.
        let fallback = source.fallback_settings(
            "GameLibSteamBridge-206060",
            &source.engine_selection("206060").unwrap(),
            &json!({ "enviromentOptions": [] }),
        );
        assert_eq!(
            fallback["wineCrossoverBottle"],
            json!("GameLibSteamBridge-206060")
        );
        assert!(fallback["winePrefix"]
            .as_str()
            .unwrap()
            .ends_with("Bottles/GameLibSteamBridge-206060"));
        assert_eq!(ports.clear_selection("206060").await, Ok(()));
        assert!(source.engine_selection("206060").is_none());
    }

    /// 97.3 review WR-64: a registered CrossOver selection names no engine binaries and still makes the title live.
    #[test]
    fn a_registered_crossover_selection_is_a_selection_with_no_engine() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = engine_in(dir.path());
        let source = {
            let ctx = Arc::clone(&ctx);
            ProdSettingsSource::new(move || Some(Arc::clone(&ctx)), SettingsFacts::default)
        };
        let selection: EngineSelection = serde_json::from_value(json!({
            "kind": "crossover", "reason": "default", "crossoverBuild": null, "binDir": "/cx/bin",
        }))
        .unwrap();
        assert!(!source.has_selection("206060"));
        assert!(ctx.registry.set_engine_selection(None, "206060", selection));
        assert!(source.has_selection("206060"));
        assert!(source.engine_selection("206060").is_none());
    }

    #[test]
    fn a_selection_whose_binaries_are_not_on_disk_is_not_registered() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = engine_in(dir.path());
        let ports = ports_over(&ctx);
        let selection: EngineSelection = serde_json::from_value(json!({
            "kind": "pinned", "pinId": "p", "reason": "cx-missing",
            "wineBin": dir.path().join("none/wine"), "wineserverBin": dir.path().join("none/ws"),
            "label": "Engine", "version": "1", "dxvk": null,
        }))
        .unwrap();
        ports.register_selection("206060", &selection);
        assert!(ctx.registry.get_engine_selection("206060").is_none());
    }

    #[test]
    fn the_install_bottle_and_the_override_eligibility_are_read_from_the_profile() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = engine_in(dir.path());
        let ports = ports_over(&ctx);
        // No bottle on disk: nothing is installed in the title's own bottle.
        let none = ports.state_facts("206060");
        assert_eq!(none["bottle"], Value::Null);
        assert_eq!(none["wineToolsEligible"], json!(false));
        assert_eq!(
            none["perGameBottleName"],
            json!("GameLibSteamBridge-206060")
        );
    }

    #[test]
    fn head_acks_carry_the_prefix_start_one_timer_each_and_confirm_once() {
        let started = Arc::new(Mutex::new(Vec::<String>::new()));
        let sink = started.clone();
        let host = HeadNoticeHost::new(HostEffects {
            toast: Box::new(|_, _| {}),
            raise_main_window: Box::new(|| {}),
            raise_for_in_app_dialog: Box::new(|| {}),
            library_title: Box::new(|_| String::new()),
            next_notice_seq: Box::new(|| Ok(json!(1))),
            start_ack_timer: Arc::new(move |id| sink.lock().unwrap().push(id)),
        });
        let id = host.new_ack_id();
        assert!(id.starts_with(HEAD_ACK_PREFIX), "{id}");
        let settled = Arc::new(Mutex::new(Vec::new()));
        let out = settled.clone();
        host.track_ack(&id, Box::new(move |r| out.lock().unwrap().push(r)));
        assert_eq!(*started.lock().unwrap(), vec![id.clone()]);
        assert!(!host.confirm_now("head:ack-99"), "an unknown id is false");
        assert!(host.confirm_now(&id));
        assert!(!host.confirm_now(&id), "a repeated id is false");
        assert!(!host.expire(&id, 15_000), "a confirmed ack is not expired");
        assert_eq!(settled.lock().unwrap().len(), 1);
    }
}
