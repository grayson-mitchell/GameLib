//! The context the shell builds once per boot (90.2-20): the [`LaunchCtx`] over the production ports, the
//! per-boot hosts every op reads beside it, and the process-wide holder the shell installs them into.
//!
//! Built exactly once per boot, by [`production`]:
//!
//! | Host | Built from | Shared with |
//! | --- | --- | --- |
//! | [`Enricher`] | `StoreMetadataWrite` over the `steam_metadata` store, `KnownFixReader` | route, install, play |
//! | [`StopHost`] | `SettingsSteamLibraries`, `HostProcFacts`, `FunnelTrackedRuns`, one `WatchRegistry` | the watch (its registry), adoption (its libraries) |
//! | [`WatchHost`] | `WatchHost::new(<the StopHost>, <the direct host's NoticeSeq>)` | play's terminals |
//! | [`DirectHost`] | `SteamcmLaunchPics`, `KnownFixDrmReader`, `SettingsSteamBottle`, `FunnelDirectGames`, one `NoticeSeq` | adoption and stop (the notice seq; stop's through the `steamlaunch_stop` op), play |
//! | [`AdoptionHost`] | one `AdoptionState`, the direct host's `NoticeSeq`, the stop host's libraries, `SteamfilesAcfParse` | install, play |
//! | [`RouteHost`] | `KnownFixDrmReader`, `SettingsSteamBottle`, `ConfigSteamBottleFacts`, the shell's monitors and lease, the built 64-bit shim | install, update, play |
//! | [`InstallHost`] | the enricher, the route host, the adoption host | install and uninstall |
//! | [`PlayHost`] | the enricher, the route host, and `RustTerminals` | play |
//!
//! [`Hosts::assemble`] does the sharing, so a test that builds its hosts from scripted ports gets the same
//! wiring the production boot does.
//!
//! The session (D-19). The shell's op registry ([`crate::ops::OpRegistry`]) runs every op against a ctx
//! bound to the registry's session [`Shutdown`] ([`Installed::bind`]): its clock and its process spawner
//! race that session's token, so the app's exit cancels every op, watch and sleep in flight, within
//! `ExitBudget::DEFAULT`, and every op holds a registrant on the process-wide token while it runs, so exit
//! waits for it.

use std::sync::{Arc, OnceLock};

use gamelib_core::shutdown::Shutdown;
use gamelib_i18n::Catalog;
use gamelib_info::ctx::InfoCtx;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_steambridge::prod::InProcessScans;
use gamelib_steambridge::session::ports::GameScripts;
use gamelib_steaminstall::update::UpdateSettings;
use gamelib_store::host::{Store, StoreHost};
use serde_json::Value;

use crate::adoption::{AdoptionHost, AdoptionState, SteamfilesAcfParse};
use crate::direct::{
    DirectHost, FollowHost, FunnelDirectGames, KnownFixDrmReader, NoticeSeq, SettingsSteamBottle,
    SteamcmLaunchPics,
};
use crate::enrich::{Enricher, KnownFixReader, StoreMetadataWrite};
use crate::install_route::InstallHost;
use crate::play::{PlayHost, RustTerminals};
use crate::ports::{
    EngineOps, Frontend, LaunchCtx, LaunchPaths, NetworkState, Notifier, Opener, SteamWindow,
};
use crate::prod::{
    FunnelFlights, FunnelTrackedRuns, HostLaunchStore, HostProcFacts, InfoRecent, ProcSpawner,
    ProcStampedKill, ProdBridgeVerdicts, SettingsSteamLibraries, StdFiles, SteamcmStoreEnrich,
    SteaminstallOps, SteamlibOwner, SteampollOps, SteamsvcAuthTrigger, SystemClock,
};
use crate::route::{AuthLease, BottleMonitors, ConfigSteamBottleFacts, RouteHost};
use crate::stop::StopHost;
use crate::watch::{WatchHost, WatchOptions, WatchRegistry};

// ---------------------------------------------------------------------------------------------
// The per-boot hosts
// ---------------------------------------------------------------------------------------------

/// Every per-boot host an op reads beside the [`LaunchCtx`], each built once and shared where the table in
/// the module doc says.
#[derive(Clone)]
pub struct Hosts {
    pub enricher: Arc<Enricher>,
    pub stop: StopHost,
    pub watch: WatchHost,
    pub direct: Arc<DirectHost>,
    pub adoption: AdoptionHost,
    pub route: Arc<RouteHost>,
    pub install: InstallHost,
    pub play: PlayHost,
}

/// The hosts' own parts, before the sharing [`Hosts::assemble`] does.
pub struct HostParts {
    pub enricher: Enricher,
    pub stop: StopHost,
    pub direct: DirectHost,
    pub route: RouteHost,
    pub acf: Arc<dyn crate::adoption::AcfParse>,
    /// `%SystemRoot%` as the shell read it (Windows `tasklist.exe`), `None` for the default.
    pub system_root: Option<String>,
    pub watch_options: WatchOptions,
}

impl Hosts {
    /// Wires the parts once: the watch shares the stop host (so Stop's `cancel_watch` reaches the watch
    /// Play started), adoption shares the stop host's libraries and the direct host's notice seq, and the
    /// install, route and play hosts share one enricher, one route host and one adoption host.
    pub fn assemble(parts: HostParts) -> Hosts {
        let enricher = Arc::new(parts.enricher);
        let route = Arc::new(parts.route);
        let stop = parts.stop;
        let watch = WatchHost::new(stop.clone(), Arc::clone(&parts.direct.notice_seq));
        // The direct launch's follow runs over the one watch host, so Stop's cascade reaches it.
        let mut direct = parts.direct;
        direct.follow = Some(FollowHost {
            watch: watch.clone(),
            options: parts.watch_options,
        });
        let direct = Arc::new(direct);
        let adoption = AdoptionHost {
            state: Arc::new(AdoptionState::new()),
            notice_seq: Arc::clone(&direct.notice_seq),
            libraries: Arc::clone(&stop.libraries),
            acf: parts.acf,
            system_root: parts.system_root,
        };
        let install = InstallHost {
            enricher: Arc::clone(&enricher),
            route: Arc::clone(&route),
            adoption: adoption.clone(),
        };
        let play = PlayHost {
            enricher: Arc::clone(&enricher),
            route: Arc::clone(&route),
            terminals: Arc::new(RustTerminals {
                adoption: adoption.clone(),
                direct: Arc::clone(&direct),
                watch: watch.clone(),
                watch_options: parts.watch_options,
            }),
        };
        Hosts {
            enricher,
            stop,
            watch,
            direct,
            adoption,
            route,
            install,
            play,
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The installed state and the session binding
// ---------------------------------------------------------------------------------------------

/// Builds the ctx an op runs against from the base ctx and the current session's [`Shutdown`].
pub type Bind = Arc<dyn Fn(&LaunchCtx, &Shutdown) -> LaunchCtx + Send + Sync>;

/// The installed launch path: the base ctx, the hosts and how a ctx is bound to a session.
pub struct Installed {
    pub base: LaunchCtx,
    pub hosts: Hosts,
    pub bind: Bind,
}

impl Installed {
    /// The ctx one op runs against: the base ctx with its shutdown (and, in production, its clock and its
    /// spawner) bound to `session`.
    pub fn bind(&self, session: &Shutdown) -> LaunchCtx {
        (self.bind)(&self.base, session)
    }
}

/// The production binding: the shutdown, the clock (whose sleeps race it) and the process spawner (whose
/// helpers it ends) all follow `session`. Every other port is the base's, shared.
pub fn bind_production(base: &LaunchCtx, session: &Shutdown) -> LaunchCtx {
    let mut ctx = base.clone();
    ctx.shutdown = session.clone();
    ctx.clock = Arc::new(SystemClock::new(session.clone()));
    ctx.spawner = Arc::new(ProcSpawner::new(session.clone()));
    ctx
}

/// A binding that only swaps the shutdown (a test whose clock and spawner are scripted).
pub fn bind_shutdown_only(base: &LaunchCtx, session: &Shutdown) -> LaunchCtx {
    let mut ctx = base.clone();
    ctx.shutdown = session.clone();
    ctx
}

static INSTALLED: OnceLock<Arc<Installed>> = OnceLock::new();

/// Installs the boot's launch path. `false` when one was already installed (the first stays).
pub fn install(installed: Arc<Installed>) -> bool {
    INSTALLED.set(installed).is_ok()
}

/// The installed launch path, `None` before the shell's boot installed it.
pub fn current() -> Option<Arc<Installed>> {
    INSTALLED.get().cloned()
}

// ---------------------------------------------------------------------------------------------
// The production build
// ---------------------------------------------------------------------------------------------

/// What only the shell has: its own port implementations (the frontend, the opener, notifications, the
/// Steam window, the online monitor, the engine, the bottle monitors and the auth lease).
pub struct ShellPorts {
    pub frontend: Arc<dyn Frontend>,
    pub opener: Arc<dyn Opener>,
    pub notifier: Arc<dyn Notifier>,
    pub steam_window: Arc<dyn SteamWindow>,
    pub network: Arc<dyn NetworkState>,
    pub engine: Arc<dyn EngineOps>,
    pub monitors: Arc<dyn BottleMonitors>,
    pub lease: Arc<dyn AuthLease>,
}

/// The contexts the shell built before this one.
pub struct ShellContexts {
    /// The launch funnel (its flights, its game spawner, its tracked runs).
    pub funnel: Arc<gamelib_launch::ctx::LaunchCtx>,
    pub info: Arc<InfoCtx>,
    pub known_fix: KnownFixCtx,
    /// The scripts of a game GameLib starts itself, shared with the bridge session.
    pub scripts: Arc<dyn GameScripts>,
    pub store_host: Arc<StoreHost>,
    /// The `store_cache/steam_metadata` store, opened on the host.
    pub metadata: Arc<Store>,
}

/// What the shell reads fresh on each call (settings) or once at boot (the environment).
pub struct ShellReaders {
    /// The install crate's settings facts (`defaultSteamPath`, the Steam bottle).
    pub install_settings: Box<dyn Fn() -> UpdateSettings + Send + Sync>,
    /// The `defaultSteamPath` setting, `None` when the settings cannot be read.
    pub default_steam_path: Box<dyn Fn() -> Option<String> + Send + Sync>,
    /// The Steam bottle's `wineCrossoverBottle` (the `steam_store/config` document).
    pub steam_bottle_name: Arc<dyn Fn() -> Option<String> + Send + Sync>,
    /// The whole `steam_store/config` document (the Steam bottle row).
    pub steam_config: Box<dyn Fn() -> Option<Value> + Send + Sync>,
    /// The environment a game launched without Steam starts with (the one the TS game inherited).
    pub game_env: Box<dyn Fn() -> Vec<(String, String)> + Send + Sync>,
    /// `%SystemRoot%` (Windows), `None` off Windows or when unset.
    pub system_root: Option<String>,
}

/// Everything [`production`] builds from.
pub struct Production {
    pub ports: ShellPorts,
    pub contexts: ShellContexts,
    pub readers: ShellReaders,
    pub paths: LaunchPaths,
    pub catalog: Arc<Catalog>,
    pub platform: &'static str,
    pub arch: &'static str,
    pub self_pids: Vec<u32>,
    /// The app-wide shutdown (`gamelib_core::shutdown::global()` in the shell): the flights' waits race it
    /// and the first session is bound from it.
    pub app_shutdown: Shutdown,
}

/// Builds the boot's launch path over the production ports: one ctx and one of every host. Starts nothing,
/// reads no file and spawns nothing; the first op does.
pub fn production(p: Production) -> Installed {
    let Production {
        ports,
        contexts,
        readers,
        paths,
        catalog,
        platform,
        arch,
        self_pids,
        app_shutdown,
    } = p;
    let flights = Arc::new(FunnelFlights::new(
        (*contexts.funnel.flights).clone(),
        app_shutdown.clone(),
    ));
    let store = Arc::new(HostLaunchStore::new(
        Arc::clone(&contexts.store_host),
        paths.user_data.clone(),
        paths.app_folder.clone(),
    ));
    let base = LaunchCtx {
        owner: Arc::new(SteamlibOwner),
        poll: Arc::new(SteampollOps),
        install: Arc::new(SteaminstallOps::new(readers.install_settings)),
        enrich: Arc::new(SteamcmStoreEnrich),
        auth: Arc::new(SteamsvcAuthTrigger),
        engine: ports.engine,
        flights: flights.clone(),
        recent: Arc::new(InfoRecent::new(Arc::clone(&contexts.info))),
        notifier: ports.notifier,
        steam_window: ports.steam_window,
        frontend: ports.frontend,
        opener: ports.opener,
        network: ports.network,
        spawner: Arc::new(ProcSpawner::new(app_shutdown.clone())),
        kill: Arc::new(ProcStampedKill),
        store,
        clock: Arc::new(SystemClock::new(app_shutdown.clone())),
        files: Arc::new(StdFiles),
        paths: paths.clone(),
        catalog,
        platform,
        arch,
        self_pids,
        shutdown: app_shutdown,
    };
    let steam_bottle = Arc::new(SettingsSteamBottle::new({
        let read = Arc::clone(&readers.steam_bottle_name);
        Box::new(move || read())
    }));
    let known_fix_drm = Arc::new(KnownFixDrmReader::new(contexts.known_fix.clone()));
    let stop = StopHost {
        libraries: Arc::new(SettingsSteamLibraries::new(readers.default_steam_path)),
        procs: Arc::new(HostProcFacts::new(readers.system_root.clone())),
        tracked: Arc::new(FunnelTrackedRuns::new(Arc::clone(&contexts.funnel))),
        watches: Arc::new(WatchRegistry::keeping(paths.app_folder.clone())),
    };
    let direct = DirectHost {
        pics: Arc::new(SteamcmLaunchPics),
        known_fix: known_fix_drm.clone(),
        steam_bottle: steam_bottle.clone(),
        games: Arc::new(FunnelDirectGames::new(
            Arc::clone(&contexts.funnel),
            readers.game_env,
        )),
        notice_seq: Arc::new(NoticeSeq::new()),
        follow: None,
        // 97.3-08: a bridge install's verdict, over `ProdBridgeProbes` and the installed head's `BridgeCtx`.
        bridge: Some(Arc::new(ProdBridgeVerdicts::new(
            known_fix_drm.clone(),
            Arc::new(SteamcmLaunchPics),
        ))),
        scripts: contexts.scripts,
        pe_scans: Arc::new(InProcessScans),
        libraries: Arc::clone(&stop.libraries),
    };
    let route = RouteHost {
        known_fix_drm,
        steam_bottle,
        bottle: Arc::new(ConfigSteamBottleFacts::new(readers.steam_config)),
        monitors: ports.monitors,
        lease: ports.lease,
        shim64_path: paths.built_bridge_shim64.clone(),
    };
    let hosts = Hosts::assemble(HostParts {
        enricher: Enricher::new(
            Arc::new(StoreMetadataWrite::new(contexts.metadata)),
            Arc::new(KnownFixReader::new(contexts.known_fix)),
        ),
        stop,
        direct,
        route,
        acf: Arc::new(SteamfilesAcfParse),
        system_root: readers.system_root,
        watch_options: WatchOptions::default(),
    });
    Installed {
        base,
        hosts,
        bind: Arc::new(bind_production),
    }
}
