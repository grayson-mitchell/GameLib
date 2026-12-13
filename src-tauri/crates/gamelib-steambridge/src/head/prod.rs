//! The production fills of the head's ports (97-07; 97-08 to 97-10 add theirs).
//!
//! | Port | Production |
//! | --- | --- |
//! | [`KnownFixPorts`] | [`ProdKnownFixPorts`]: gamelib-wine's `run_wine_command` and winetricks install, gamelib-knownfix's `knownfix_apply_registry` and `knownfix_resolve_overlay_env` ops, in process, and the in-process PE scan |
//! | [`NoticePorts`] | [`ProdNoticePorts`]: the profile-language catalogue, the renderer's frames, the `log` facade and the shell's own toast, window, display-ack table and counters |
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

use std::collections::BTreeMap;
use std::net::ToSocketAddrs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gamelib_core::process::BoxFuture;
use gamelib_engine::ctx::EngineCtx;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_steaminstall::ports::Frontend;
use gamelib_wine::wine_cmd::command::{run_wine_command, WineCommandArgs};
use gamelib_wine::wine_cmd::env::GameSettingsView;
use gamelib_wine::winetricks::install::install;
use gamelib_wine::winetricks::{is_verb_shape, HostLauncher, Session, Target, ToolSettings};
use serde_json::{json, Map, Value};

use super::connectivity::{IfaceFamily, IfaceInfo, MonitorStatus, FRESH_DNS_CAP_MS, PROBE_HOSTS};
use super::notices;
use super::ports::{ConnectivityPort, KnownFixPorts, NoticeHost, NoticePorts, WineRun};
use crate::maintenance::ports::Copies;
use crate::ports::PeScans;

/// What a port answers when the shell's known-fix context (and with it the wine core) is not installed yet.
pub const NOT_READY: &str = "steambridge:head-not-ready";

/// What a port answers for arguments the wine crate does not decode.
pub const BAD_ARGS: &str = "steambridge:head-bad-args";

/// What the interface read answers when `getifaddrs` fails.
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
/// **The monitor's word.** `engine_set_online` feeds one boolean, the online monitor's `isOnline()`: `false` is both
/// "offline" and "not yet probed" (`check-online` behaves as not online, `EngineCtx::online` starts `false`). So the flag
/// can say `Online`, never a definite `Offline`: `false` reads as [`MonitorStatus::Unknown`] and the OS check decides,
/// which is CR-01 (an online Play is never refused on a flag that was only never set).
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

/// Off unix the interfaces are not read: one undescribed, non-internal interface counts as routable, so DNS decides and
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
            Some(engine) if engine.is_online() => MonitorStatus::Online,
            _ => MonitorStatus::Unknown,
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
        // `recheckConnectivity` told the TypeScript monitor to re-probe; here the monitor's word is the engine's flag,
        // so a fresh offline finding takes it down until the monitor next reports online.
        let engine = (self.engine)().ok_or(NOT_READY)?;
        engine.set_online(false);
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
    fn a_fresh_offline_finding_takes_the_flag_down_and_a_missing_context_is_refused() {
        let ctx = engine();
        ctx.set_online(true);
        let probe = {
            let ctx = Arc::clone(&ctx);
            ProdConnectivity::new(move || Some(Arc::clone(&ctx)))
        };
        assert_eq!(probe.on_fresh_offline("launch 1", "no-interface"), Ok(()));
        assert!(!ctx.is_online());
        let none = ProdConnectivity::new(|| None);
        assert_eq!(none.status(), MonitorStatus::Unknown);
        assert_eq!(
            none.on_fresh_offline("launch 1", "no-interface"),
            Err(NOT_READY.to_string())
        );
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
}
