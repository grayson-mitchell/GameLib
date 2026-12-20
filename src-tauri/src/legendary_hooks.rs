//! The router the launch funnel's manager hooks go through (91.1-16, D-16; the gog arm 92.1-08).
//!
//! The funnel and the runner's error handler ask the store libraries for a few things (`ManagerHooks`). Legendary's
//! five are answered in Rust (`gamelib_legendary::launch::LegendaryHooks`), and so are GOG's five (92.1-08,
//! `gamelib_gog::launch::GogHooks` over the GOG context the ops use), sideload's (92.3-10, `gamelib_sideload::launch::
//! SideloadHooks` over the sideload context `sideload_dispatch` installs) and nile's (92.3-12, `gamelib_nile::launch::NileHooks`,
//! whose launch steps run nile's prefix setup). Nothing here crosses to the sidecar: the channel the funnel asked the TS
//! managers through was retired in 98.2-01.
//! [`RoutedHooks`] sits in front of all of them and is the only place that decides. It overrides
//! every trait method on purpose: a method left to the trait default would answer `unavailable` for a runner whose crate
//! really implements it, and nothing else would notice (RESEARCH Pitfall 9). The static test below calls each method for each
//! runner and pins the side that answered; a method added to the trait without a row in that table fails it.
//!
//! The five a store side takes are `game_title`, `force_uninstall`, `launch_facts`, `launch` and `sync_saves`. Steam's side is
//! [`SteamNotInFunnel`]: Steam Play is `steamlaunch_play`, and the funnel refuses a Steam game at its entry
//! (`launch_dispatch::launch_run_over`), so no hook is ever asked about one. `set_presence` and `clear_presence` are GOG's for
//! the gog runner; no other store has a presence hook, so the router answers `unavailable` itself, which the funnel reads as
//! "the store defines none". `update_gog_playtime` is GOG's for every call, because it carries no runner and only GOG posts a
//! playtime session.
//!
//! A gog hook that fails answers a fixed category word (`unavailable`, `failed`) and the shell only logs it: nothing here
//! branches on the word (92-26), so no routing or retry decision hangs on an error's spelling.
//!
//! `wine_settings_write` is Rust's for every runner (98.1-08): the router records the Wine the launch's check chose with
//! the settings writer ([`record_wine_versions`]), which stores only `wineVersion` for the game (D-981-01). The op carries
//! no runner, so no runner's side is asked. The nile and sideload sources write the same way through their
//! `set_wine_version` seam. No store carries a `persist_bottle_wine_version` hook (96.3-09), so the router answers
//! `unavailable` for every runner.

use std::sync::Arc;

use gamelib_core::process::BoxFuture;
use gamelib_engine::settings_write::write_wine_versions;
use gamelib_gog::ctx::GogCtx;
use gamelib_gog::launch::{
    GogHooks, LaunchHosts as GogLaunchHosts, LaunchSource as GogLaunchSource,
};
use gamelib_launch::hooks::{
    HookError, LaunchFacts, LaunchHookArgs, LaunchHookReply, ManagerHooks, SyncSavesArgs,
    WineSettingsWrite,
};
use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_launch::runner::RunnerName;
use gamelib_legendary::ctx::LegendaryCtx;
use gamelib_legendary::launch::{LaunchHosts, LaunchSource, LegendaryHooks};
use gamelib_nile::ctx::NileCtx;
use gamelib_nile::launch::{
    GamelibLaunchSteps as NileLaunchSteps, LaunchError as NileLaunchError,
    LaunchHosts as NileLaunchHosts, LaunchSource as NileLaunchSource, LaunchSteps as NileSteps,
    NileHooks, PrefixHook, WineScope as NileWineScope,
};
use gamelib_nile::runner::SeamFuture;
use gamelib_sideload::ctx::SideloadCtx;
use gamelib_sideload::launch::{
    LaunchHosts as SideloadLaunchHosts, LaunchSource as SideloadLaunchSource, SideloadHooks,
    WineScope as SideloadWineScope,
};
use serde_json::Value;

use crate::{
    engine_dispatch, gog_dispatch, launch_dispatch, legendary_dispatch, nile_dispatch,
    settings_native, shell_log, sideload_dispatch, single_instance, wine_dispatch,
};

/// Records the Wine a launch's check chose: [`record_wine_versions`] in the shell, a recorder in a test.
type WineWrite = Arc<
    dyn Fn(&str, Option<&Value>, Option<&Value>) -> Result<(), HookError> + Send + Sync + 'static,
>;

/// The wine write-back over the running shell: the engine's writer with the boot's facts, so a global write fills a missing
/// member with the same default the boot wrote. It registers with the shutdown token for as long as it writes. The log line
/// carries the refusal's word only.
fn record_wine_versions(
    app_name: &str,
    global: Option<&Value>,
    game: Option<&Value>,
) -> Result<(), HookError> {
    let ctx = engine_dispatch::engine_ctx().ok_or(HookError("unavailable"))?;
    let _writing = gamelib_core::shutdown::global().register("launch-wine-write");
    write_wine_versions(ctx, &settings_native::boot_facts(), app_name, global, game).map_err(
        |refusal| {
            shell_log(&format!("launch wine write failed: {refusal:?}"));
            HookError("failed")
        },
    )
}

/// The answer of a hook no store defines. The funnel reads it as "nothing to do".
fn undefined_hook() -> BoxFuture<Result<(), HookError>> {
    Box::pin(async { Err(HookError("unavailable")) })
}

/// Steam's side of the router: a Steam game never enters the launch funnel (Steam Play is `steamlaunch_play`), so it answers
/// `unavailable` to everything (the trait's defaults cover the other ops).
struct SteamNotInFunnel;

impl ManagerHooks for SteamNotInFunnel {
    fn game_title(
        &self,
        _runner: RunnerName,
        _app_name: &str,
    ) -> BoxFuture<Result<String, HookError>> {
        Box::pin(async { Err(HookError("unavailable")) })
    }

    fn force_uninstall(
        &self,
        _runner: RunnerName,
        _app_name: &str,
    ) -> BoxFuture<Result<(), HookError>> {
        undefined_hook()
    }
}

/// The hooks a launch context carries: legendary's, GOG's, sideload's and nile's in Rust, [`SteamNotInFunnel`] for Steam, and
/// the wine write-back for every runner. The nile arm was held behind a `NILE_ON_RUST` switch (92.3-10) until the Rust nile
/// library booted; 92.3-12 turned the switch on in the commit that starts the boot and the switch is gone, so `side()` routes
/// `RunnerName::Nile` outright.
pub(crate) struct RoutedHooks {
    legendary: Arc<dyn ManagerHooks>,
    gog: Arc<dyn ManagerHooks>,
    nile: Arc<dyn ManagerHooks>,
    sideload: Arc<dyn ManagerHooks>,
    steam: Arc<dyn ManagerHooks>,
    wine_write: WineWrite,
}

impl RoutedHooks {
    pub(crate) fn new(
        legendary: Arc<dyn ManagerHooks>,
        gog: Arc<dyn ManagerHooks>,
        nile: Arc<dyn ManagerHooks>,
        sideload: Arc<dyn ManagerHooks>,
    ) -> RoutedHooks {
        RoutedHooks {
            legendary,
            gog,
            nile,
            sideload,
            steam: Arc::new(SteamNotInFunnel),
            wine_write: Arc::new(record_wine_versions),
        }
    }

    /// The router with another wine write-back.
    #[cfg(test)]
    fn with_wine_write(mut self, wine_write: WineWrite) -> RoutedHooks {
        self.wine_write = wine_write;
        self
    }

    /// The router with another Steam side.
    #[cfg(test)]
    fn with_steam(mut self, steam: Arc<dyn ManagerHooks>) -> RoutedHooks {
        self.steam = steam;
        self
    }

    /// The side that answers one of the five ops a store side takes (`game_title`, `force_uninstall`, `launch_facts`,
    /// `launch`, `sync_saves`): each runner's own. Every runner is named, so a runner added to [`RunnerName`] fails to
    /// compile here until someone chooses its side (92.3-18, 92.2-HANDOFF item 5).
    fn side(&self, runner: RunnerName) -> &Arc<dyn ManagerHooks> {
        match runner {
            RunnerName::Legendary => &self.legendary,
            RunnerName::Gog => &self.gog,
            RunnerName::Sideload => &self.sideload,
            RunnerName::Nile => &self.nile,
            RunnerName::Steam => &self.steam,
        }
    }

    /// The side that has a presence hook: GOG's, for the gog runner. No other store defines one. Every runner is named
    /// (92.3-18).
    fn presence_side(&self, runner: RunnerName) -> Option<&Arc<dyn ManagerHooks>> {
        match runner {
            RunnerName::Gog => Some(&self.gog),
            RunnerName::Legendary | RunnerName::Nile | RunnerName::Sideload | RunnerName::Steam => {
                None
            }
        }
    }
}

impl ManagerHooks for RoutedHooks {
    fn game_title(
        &self,
        runner: RunnerName,
        app_name: &str,
    ) -> BoxFuture<Result<String, HookError>> {
        self.side(runner).game_title(runner, app_name)
    }

    fn force_uninstall(
        &self,
        runner: RunnerName,
        app_name: &str,
    ) -> BoxFuture<Result<(), HookError>> {
        self.side(runner).force_uninstall(runner, app_name)
    }

    fn launch_facts(
        &self,
        runner: RunnerName,
        app_name: &str,
    ) -> BoxFuture<Result<LaunchFacts, HookError>> {
        self.side(runner).launch_facts(runner, app_name)
    }

    fn launch(
        &self,
        runner: RunnerName,
        app_name: &str,
        args: LaunchHookArgs,
    ) -> BoxFuture<Result<LaunchHookReply, HookError>> {
        self.side(runner).launch(runner, app_name, args)
    }

    fn sync_saves(
        &self,
        runner: RunnerName,
        app_name: &str,
        args: SyncSavesArgs,
    ) -> BoxFuture<Result<(), HookError>> {
        self.side(runner).sync_saves(runner, app_name, args)
    }

    // Presence and the playtime post (92.1-10): GOG's for the gog runner and the runner-less playtime post; no other store
    // defines any of them.

    fn set_presence(&self, runner: RunnerName, app_name: &str) -> BoxFuture<Result<(), HookError>> {
        match self.presence_side(runner) {
            Some(side) => side.set_presence(runner, app_name),
            None => undefined_hook(),
        }
    }

    fn clear_presence(&self, runner: RunnerName) -> BoxFuture<Result<(), HookError>> {
        match self.presence_side(runner) {
            Some(side) => side.clear_presence(runner),
            None => undefined_hook(),
        }
    }

    fn persist_bottle_wine_version(
        &self,
        _runner: RunnerName,
        _app_name: &str,
        _wine: Value,
    ) -> BoxFuture<Result<(), HookError>> {
        undefined_hook()
    }

    fn update_gog_playtime(
        &self,
        app_name: &str,
        start_iso: &str,
        end_iso: &str,
    ) -> BoxFuture<Result<(), HookError>> {
        // The op has no runner: only GOG posts a playtime session, so every call is GOG's.
        self.gog.update_gog_playtime(app_name, start_iso, end_iso)
    }

    /// Rust's for every runner (98.1-08, the write-back half of D-16). The op carries no runner and asks no side.
    fn wine_settings_write(
        &self,
        app_name: &str,
        write: WineSettingsWrite,
    ) -> BoxFuture<Result<(), HookError>> {
        let wine_write = Arc::clone(&self.wine_write);
        let app_name = app_name.to_string();
        Box::pin(async move { wine_write(&app_name, write.global.as_ref(), write.game.as_ref()) })
    }
}

/// What the legendary hooks read from the running shell, per call: the legendary context (looked up late, because the
/// launch context carries the hooks before the legendary context is built), the facts of this process a launch runs under,
/// built here and never taken from the sidecar (T-88.1-14, T-88.1-26, T-87-34), and whether the process started with
/// `--no-gui`. [`GogShellSource`] reads the same facts for GOG.
struct ShellLaunchSource;

/// Decodes one of the shell's own host values into the crate's type. The shell builds the value, so it always decodes; a
/// failure falls back to the empty host rather than failing a launch over a fact.
fn decoded<T: serde::de::DeserializeOwned + Default>(value: Value) -> T {
    serde_json::from_value(value).unwrap_or_default()
}

impl LaunchSource for ShellLaunchSource {
    fn ctx(&self) -> Option<Arc<LegendaryCtx>> {
        legendary_dispatch::legendary_ctx().cloned()
    }

    fn hosts(&self) -> LaunchHosts {
        LaunchHosts {
            runner: decoded::<RunnerHost>(launch_dispatch::runner_host()),
            prepare: decoded(launch_dispatch::prepare_host()),
            tools: wine_dispatch::tools_host(),
        }
    }

    fn cli_no_gui(&self) -> bool {
        process_cli_no_gui()
    }
}

/// `isCLINoGui`: the sidecar's is `process.argv.includes('--no-gui')`, and the sidecar receives the flag from this process's own
/// arguments (`single_instance::sidecar_forward_args`), so this process's arguments say the same.
fn process_cli_no_gui() -> bool {
    let args: Vec<String> = std::env::args().skip(1).collect();
    single_instance::cli_no_gui(&args)
}

/// Legendary's launch hooks over the running shell.
pub(crate) fn legendary_hooks() -> Arc<dyn ManagerHooks> {
    Arc::new(LegendaryHooks::new(Arc::new(ShellLaunchSource)))
}

/// What the GOG hooks read from the running shell, per call: the GOG context (looked up late, because the launch context carries
/// the hooks before the GOG one is built), and the same process facts and `--no-gui` flag [`ShellLaunchSource`] reads. The
/// context is the one `gog_dispatch` installed, the same `Arc` every GOG op runs over, so a launch and an install share one
/// library, one abort table and one shutdown token.
struct GogShellSource;

impl GogLaunchSource for GogShellSource {
    fn ctx(&self) -> Option<Arc<GogCtx>> {
        gog_dispatch::gog_ctx().cloned()
    }

    fn hosts(&self) -> GogLaunchHosts {
        GogLaunchHosts {
            runner: decoded::<RunnerHost>(launch_dispatch::runner_host()),
            prepare: decoded(launch_dispatch::prepare_host()),
            tools: wine_dispatch::tools_host(),
        }
    }

    fn cli_no_gui(&self) -> bool {
        process_cli_no_gui()
    }
}

/// GOG's launch hooks over the running shell.
pub(crate) fn gog_hooks() -> Arc<dyn ManagerHooks> {
    Arc::new(GogHooks::new(Arc::new(GogShellSource)))
}

/// What the sideload hooks read from the running shell, per call: the sideload context `sideload_dispatch` installed (looked up
/// late, because the launch context carries the hooks before the sideload one is built), and the same process facts and
/// `--no-gui` flag [`ShellLaunchSource`] reads. `set_wine_version` writes through [`record_wine_versions`].
struct SideloadShellSource;

impl SideloadLaunchSource for SideloadShellSource {
    fn ctx(&self) -> Option<Arc<SideloadCtx>> {
        sideload_dispatch::sideload_ctx().cloned()
    }

    fn hosts(&self) -> SideloadLaunchHosts {
        SideloadLaunchHosts {
            runner: decoded::<RunnerHost>(launch_dispatch::runner_host()),
            prepare: decoded(launch_dispatch::prepare_host()),
            tools: wine_dispatch::tools_host(),
        }
    }

    fn cli_no_gui(&self) -> bool {
        process_cli_no_gui()
    }

    fn set_wine_version(
        &self,
        scope: SideloadWineScope<'_>,
        value: &Value,
    ) -> Result<(), HookError> {
        match scope {
            SideloadWineScope::Global => record_wine_versions("default", Some(value), None),
            SideloadWineScope::Game(app_name) => record_wine_versions(app_name, None, Some(value)),
        }
    }
}

/// Sideload's launch hooks over the running shell.
pub(crate) fn sideload_hooks() -> Arc<dyn ManagerHooks> {
    Arc::new(SideloadHooks::new(Arc::new(SideloadShellSource)))
}

/// What running nile's setup for an app comes to, as the prefix hook needs it: it ran, or it did not (the category is the
/// crate's own fixed word, which the hook never shows). `launch_settings` are the launch's selected settings.
pub(crate) trait NileSetupRun: Send + Sync {
    fn run<'a>(
        &'a self,
        app_name: &'a str,
        launch_settings: &'a Value,
    ) -> SeamFuture<'a, Result<(), ()>>;
}

/// Nile's setup over the running shell: the nile context `nile_dispatch` installed (looked up at the call), the production setup
/// ports over this process's runner host, and the crate's `setup_in_launch` for the app, run under the shutdown token like every
/// nile op (`gamelib_nile::guarded`: a registrant for exactly the work, cancelled at exit, never started once shutdown has begun).
struct ShellNileSetup;

/// Runs nile's setup for `app_name` over `ctx` (`None`: no nile context installed yet, so nothing starts and it did not run).
/// Split from [`ShellNileSetup`] so a test can hand it a context of its own.
async fn run_nile_setup(
    ctx: Option<&Arc<NileCtx>>,
    app_name: &str,
    launch_settings: &Value,
) -> Result<(), ()> {
    let ctx = ctx.ok_or(())?;
    let host = decoded::<RunnerHost>(launch_dispatch::runner_host());
    let ports = gamelib_nile::setup::SetupPorts::production(ctx, &host);
    gamelib_nile::guarded("nile_hook_prefix_setup", ctx, async {
        // The TS `prepareLaunch` ignored the Windows programs that did not finish (`install` is what withdraws a game for
        // them), so the outcome's count is not read here.
        gamelib_nile::setup::setup_in_launch(ctx, &ports, app_name, None, launch_settings)
            .await
            .map(|_| Value::Null)
            .map_err(|failure| failure.category().to_string())
    })
    .await
    .map(|_| ())
    .map_err(|_| ())
}

impl NileSetupRun for ShellNileSetup {
    fn run<'a>(
        &'a self,
        app_name: &'a str,
        launch_settings: &'a Value,
    ) -> SeamFuture<'a, Result<(), ()>> {
        Box::pin(async move {
            run_nile_setup(nile_dispatch::nile_ctx(), app_name, launch_settings).await
        })
    }
}

/// The store's prepare hook for a nile launch (`launchHooks.prepareLaunch`, `nileSetup`): the launch steps run it when the prefix
/// or bottle gained the game. A setup that failed is the crate's fixed launch error, never the setup's own text.
pub(crate) struct NilePrefixHook {
    setup: Arc<dyn NileSetupRun>,
}

impl NilePrefixHook {
    pub(crate) fn new(setup: Arc<dyn NileSetupRun>) -> NilePrefixHook {
        NilePrefixHook { setup }
    }

    fn shell() -> NilePrefixHook {
        NilePrefixHook::new(Arc::new(ShellNileSetup))
    }
}

impl PrefixHook for NilePrefixHook {
    fn run<'a>(
        &'a self,
        app_name: &'a str,
        launch_settings: &'a Value,
    ) -> SeamFuture<'a, Result<(), NileLaunchError>> {
        Box::pin(async move {
            self.setup
                .run(app_name, launch_settings)
                .await
                .map_err(|()| NileLaunchError::new("Error: the nile setup did not finish"))
        })
    }
}

/// The nile launch steps with the prefix hook filled: what a launch runs its prepare through.
fn nile_steps(
    ctx: &Arc<NileCtx>,
    hosts: NileLaunchHosts,
    hook: Arc<dyn PrefixHook>,
) -> Arc<dyn NileSteps> {
    Arc::new(NileLaunchSteps::new((**ctx).clone(), hosts).with_prefix_hook(hook))
}

/// What the nile hooks read from the running shell, per call: the nile context (looked up late), the process facts and
/// `--no-gui` flag [`ShellLaunchSource`] reads, and launch steps whose prefix hook runs nile's setup (92.2-19 carry-forward).
/// `set_wine_version` writes through [`record_wine_versions`], as sideload's does.
struct NileShellSource;

impl NileLaunchSource for NileShellSource {
    fn ctx(&self) -> Option<Arc<NileCtx>> {
        nile_dispatch::nile_ctx().cloned()
    }

    fn hosts(&self) -> NileLaunchHosts {
        NileLaunchHosts {
            runner: decoded::<RunnerHost>(launch_dispatch::runner_host()),
            prepare: decoded(launch_dispatch::prepare_host()),
            tools: wine_dispatch::tools_host(),
        }
    }

    fn cli_no_gui(&self) -> bool {
        process_cli_no_gui()
    }

    fn steps(&self, ctx: &Arc<NileCtx>, hosts: NileLaunchHosts) -> Arc<dyn NileSteps> {
        nile_steps(ctx, hosts, Arc::new(NilePrefixHook::shell()))
    }

    fn set_wine_version(&self, scope: NileWineScope<'_>, value: &Value) -> Result<(), HookError> {
        match scope {
            NileWineScope::Global => record_wine_versions("default", Some(value), None),
            NileWineScope::Game(app_name) => record_wine_versions(app_name, None, Some(value)),
        }
    }
}

/// Nile's launch hooks over the running shell. Built into the router (92.3-12 routes the nile runner to it).
pub(crate) fn nile_hooks() -> Arc<dyn ManagerHooks> {
    Arc::new(NileHooks::new(Arc::new(NileShellSource)))
}

#[cfg(test)]
mod tests {
    use std::future::Future;
    use std::sync::{Arc, Mutex};

    use gamelib_launch::funnel::log::{LogHandOffWire, LogTargetWire};
    use gamelib_launch::hooks::testing::{HookCall, RecordingHooks};
    use gamelib_launch::hooks::SyncDirection;
    use serde_json::json;

    use super::*;

    /// Drives a future that is ready at its first poll (a `RecordingHooks` answer) to its answer.
    fn ready<F: Future>(future: F) -> F::Output {
        struct Nobody;
        impl std::task::Wake for Nobody {
            fn wake(self: Arc<Self>) {}
        }
        let waker = std::task::Waker::from(Arc::new(Nobody));
        let mut cx = std::task::Context::from_waker(&waker);
        match std::pin::pin!(future).as_mut().poll(&mut cx) {
            std::task::Poll::Ready(answer) => answer,
            std::task::Poll::Pending => panic!("a recording hook did not answer at once"),
        }
    }

    const RUNNERS: [RunnerName; 5] = [
        RunnerName::Legendary,
        RunnerName::Gog,
        RunnerName::Nile,
        RunnerName::Sideload,
        RunnerName::Steam,
    ];

    /// The five sides, each recording what it was asked, and the router over them.
    struct Sides {
        legendary: Arc<RecordingHooks>,
        gog: Arc<RecordingHooks>,
        nile: Arc<RecordingHooks>,
        sideload: Arc<RecordingHooks>,
        steam: Arc<RecordingHooks>,
        /// The shell's own wine write-backs.
        shell: ShellWrites,
        routed: RoutedHooks,
    }

    /// Every `(app name, global, game)` the router handed the shell's writer.
    type ShellWrites = Arc<Mutex<Vec<(String, Option<Value>, Option<Value>)>>>;

    impl Sides {
        fn new() -> Sides {
            let legendary = Arc::new(RecordingHooks::new());
            let gog = Arc::new(RecordingHooks::new());
            let nile = Arc::new(RecordingHooks::new());
            let sideload = Arc::new(RecordingHooks::new());
            let steam = Arc::new(RecordingHooks::new());
            let shell = ShellWrites::default();
            let writes = Arc::clone(&shell);
            let routed = RoutedHooks::new(
                legendary.clone(),
                gog.clone(),
                nile.clone(),
                sideload.clone(),
            )
            .with_steam(steam.clone())
            .with_wine_write(Arc::new(move |app_name, global, game| {
                writes
                    .lock()
                    .unwrap()
                    .push((app_name.to_string(), global.cloned(), game.cloned()));
                Ok(())
            }));
            Sides {
                legendary,
                gog,
                nile,
                sideload,
                steam,
                shell,
                routed,
            }
        }

        /// The side that answers `runner`'s call of a method routed as `takes`, or `None` when the router answers itself.
        fn answering(&self, runner: RunnerName, takes: Takes) -> Option<&Arc<RecordingHooks>> {
            match (takes, runner) {
                (Takes::Funnel, RunnerName::Legendary) => Some(&self.legendary),
                (Takes::Funnel | Takes::GogOnly, RunnerName::Gog) | (Takes::GogAlways, _) => {
                    Some(&self.gog)
                }
                (Takes::Funnel, RunnerName::Sideload) => Some(&self.sideload),
                (Takes::Funnel, RunnerName::Nile) => Some(&self.nile),
                (Takes::Funnel, RunnerName::Steam) => Some(&self.steam),
                (
                    Takes::GogOnly,
                    RunnerName::Legendary
                    | RunnerName::Nile
                    | RunnerName::Sideload
                    | RunnerName::Steam,
                )
                | (Takes::Nobody, _) => None,
                (Takes::Shell, _) => panic!("no side answers a shell method"),
            }
        }

        /// Every side that did not answer.
        fn others(&self, answering: Option<&Arc<RecordingHooks>>) -> Vec<&Arc<RecordingHooks>> {
            self.all()
                .into_iter()
                .filter(|side| !answering.is_some_and(|answering| Arc::ptr_eq(side, answering)))
                .collect()
        }

        fn all(&self) -> [&Arc<RecordingHooks>; 5] {
            [
                &self.legendary,
                &self.gog,
                &self.nile,
                &self.sideload,
                &self.steam,
            ]
        }
    }

    fn hand_off(app: &str) -> LaunchHookArgs {
        LaunchHookArgs {
            launch_arguments: None,
            args: None,
            skip_version_check: None,
            log: LogHandOffWire {
                target: LogTargetWire {
                    kind: "game",
                    app_name: app.to_string(),
                    runner: "legendary",
                    log_type: "launch",
                },
                disabled: false,
                rotate: true,
            },
        }
    }

    fn sync_args() -> SyncSavesArgs {
        SyncSavesArgs {
            direction: SyncDirection::SkipUpload,
            saves_path: json!("/saves"),
            gog_saves: Value::Null,
        }
    }

    #[test]
    fn legendary_hooks_route_launch_by_runner() {
        let sides = Sides::new();
        let call = |app: &str, runner| HookCall::Launch {
            runner,
            app_name: app.to_string(),
            args: hand_off(app),
        };
        for (app, runner) in [
            ("epic-app", RunnerName::Legendary),
            ("gog-app", RunnerName::Gog),
            ("nile-app", RunnerName::Nile),
            ("side-app", RunnerName::Sideload),
            ("steam-app", RunnerName::Steam),
        ] {
            let _ = ready(sides.routed.launch(runner, app, hand_off(app)));
        }
        assert_eq!(
            sides.legendary.calls(),
            [call("epic-app", RunnerName::Legendary)],
            "a legendary launch reaches the legendary side only"
        );
        assert_eq!(
            sides.gog.calls(),
            [call("gog-app", RunnerName::Gog)],
            "a gog launch reaches the gog side once, and only it"
        );
        assert_eq!(
            sides.sideload.calls(),
            [call("side-app", RunnerName::Sideload)],
            "a sideload launch reaches the sideload side only (92.3-10)"
        );
        assert_eq!(
            sides.nile.calls(),
            [call("nile-app", RunnerName::Nile)],
            "a nile launch reaches the nile side only (92.3-12)"
        );
        assert_eq!(
            sides.steam.calls(),
            [call("steam-app", RunnerName::Steam)],
            "steam reaches the steam side only"
        );
    }

    /// 98.2-01: the production router asks no store about a Steam game and answers every one of its ops `unavailable`; the
    /// one runner-less op (the playtime post) stays GOG's.
    #[test]
    fn steam_is_answered_unavailable_and_nothing_else_is_asked() {
        let recorder = Arc::new(RecordingHooks::new());
        let routed = RoutedHooks::new(
            recorder.clone(),
            recorder.clone(),
            recorder.clone(),
            recorder.clone(),
        );
        let steam = RunnerName::Steam;
        let gone = Err(HookError("unavailable"));
        assert_eq!(
            ready(routed.game_title(steam, "app")),
            Err(HookError("unavailable"))
        );
        assert_eq!(ready(routed.force_uninstall(steam, "app")), gone);
        assert!(matches!(
            ready(routed.launch_facts(steam, "app")),
            Err(HookError("unavailable"))
        ));
        assert!(matches!(
            ready(routed.launch(steam, "app", hand_off("app"))),
            Err(HookError("unavailable"))
        ));
        assert_eq!(ready(routed.sync_saves(steam, "app", sync_args())), gone);
        assert_eq!(ready(routed.set_presence(steam, "app")), gone);
        assert_eq!(ready(routed.clear_presence(steam)), gone);
        assert_eq!(
            ready(routed.persist_bottle_wine_version(steam, "app", json!({}))),
            gone
        );
        assert!(
            recorder.calls().is_empty(),
            "no store was asked about Steam"
        );
    }

    /// Who answers a method.
    #[derive(Clone, Copy)]
    enum Takes {
        /// Each runner's own side (legendary, GOG, sideload, nile, Steam's).
        Funnel,
        /// GOG's side for the gog runner; no side for any other runner (the router answers `unavailable`).
        GogOnly,
        /// GOG's side for every call (the op carries no runner).
        GogAlways,
        /// No side for any runner: the router answers `unavailable`.
        Nobody,
        /// The shell's own settings write, for every runner: no side is asked.
        Shell,
    }

    /// One row per `ManagerHooks` method: its name, and who answers it. The count below is the trait's;
    /// `the_table_names_every_method_the_trait_has` reads the trait's source, so a method added to the trait without a row here,
    /// and an override left out of [`RoutedHooks`], both fail.
    const ROUTES: [(&str, Takes); 10] = [
        ("game_title", Takes::Funnel),
        ("force_uninstall", Takes::Funnel),
        ("launch_facts", Takes::Funnel),
        ("launch", Takes::Funnel),
        ("sync_saves", Takes::Funnel),
        // 92.1-10: GOG's presence pair and playtime post. No other store has a presence hook (98.2-01).
        ("set_presence", Takes::GogOnly),
        ("clear_presence", Takes::GogOnly),
        ("persist_bottle_wine_version", Takes::Nobody),
        ("update_gog_playtime", Takes::GogAlways),
        // 98.1-08: the settings writer is Rust's. The op carries no runner.
        ("wine_settings_write", Takes::Shell),
    ];

    /// Calls one method of the router for `runner` (a method with no runner argument is called the same for each).
    fn call(routed: &RoutedHooks, method: &str, runner: RunnerName) {
        match method {
            "game_title" => {
                let _ = ready(routed.game_title(runner, "app"));
            }
            "force_uninstall" => {
                let _ = ready(routed.force_uninstall(runner, "app"));
            }
            "launch_facts" => {
                let _ = ready(routed.launch_facts(runner, "app"));
            }
            "launch" => {
                let _ = ready(routed.launch(runner, "app", hand_off("app")));
            }
            "sync_saves" => {
                let _ = ready(routed.sync_saves(runner, "app", sync_args()));
            }
            "set_presence" => {
                let _ = ready(routed.set_presence(runner, "app"));
            }
            "clear_presence" => {
                let _ = ready(routed.clear_presence(runner));
            }
            "persist_bottle_wine_version" => {
                let _ = ready(routed.persist_bottle_wine_version(runner, "app", json!({})));
            }
            "update_gog_playtime" => {
                let _ = ready(routed.update_gog_playtime("app", "start", "end"));
            }
            "wine_settings_write" => {
                let _ = ready(routed.wine_settings_write("app", WineSettingsWrite::default()));
            }
            other => panic!("the table names a method this test cannot call: {other}"),
        }
    }

    /// The method a recorded call was made to.
    fn method_of(recorded: &HookCall) -> &'static str {
        match recorded {
            HookCall::GameTitle { .. } => "game_title",
            HookCall::ForceUninstall { .. } => "force_uninstall",
            HookCall::LaunchFacts { .. } => "launch_facts",
            HookCall::Launch { .. } => "launch",
            HookCall::SyncSaves { .. } => "sync_saves",
            HookCall::SetPresence { .. } => "set_presence",
            HookCall::ClearPresence { .. } => "clear_presence",
            HookCall::PersistBottleWineVersion { .. } => "persist_bottle_wine_version",
            HookCall::UpdateGogPlaytime { .. } => "update_gog_playtime",
            HookCall::WineSettingsWrite { .. } => "wine_settings_write",
        }
    }

    #[test]
    fn legendary_hooks_route_every_method_for_every_runner() {
        let mut cases = 0;
        for runner in RUNNERS {
            for (method, takes) in ROUTES {
                let sides = Sides::new();
                call(&sides.routed, method, runner);
                if matches!(takes, Takes::Shell) {
                    assert_eq!(sides.shell.lock().unwrap().len(), 1, "{method}");
                    for side in sides.all() {
                        assert!(side.calls().is_empty(), "{method} {}", runner.as_str());
                    }
                    cases += 1;
                    continue;
                }
                assert!(sides.shell.lock().unwrap().is_empty(), "{method}");
                let answering = sides.answering(runner, takes);
                if let Some(answering) = answering {
                    let seen: Vec<&str> = answering.calls().iter().map(method_of).collect();
                    assert_eq!(
                        seen,
                        [method],
                        "{method} for {} reached the wrong side",
                        runner.as_str()
                    );
                }
                for other in sides.others(answering) {
                    assert!(
                        other.calls().is_empty(),
                        "{method} for {} reached two sides",
                        runner.as_str()
                    );
                }
                cases += 1;
            }
        }
        assert_eq!(cases, RUNNERS.len() * ROUTES.len(), "every case ran");
    }

    #[test]
    fn the_gog_side_answers_exactly_the_eight_rust_methods_for_the_gog_runner() {
        let rust: Vec<&str> = ROUTES
            .iter()
            .filter(|(_, takes)| !matches!(takes, Takes::Nobody | Takes::Shell))
            .map(|(method, _)| *method)
            .collect();
        assert_eq!(
            rust,
            [
                "game_title",
                "force_uninstall",
                "launch_facts",
                "launch",
                "sync_saves",
                "set_presence",
                "clear_presence",
                "update_gog_playtime"
            ]
        );
        for method in rust {
            let sides = Sides::new();
            call(&sides.routed, method, RunnerName::Gog);
            assert_eq!(sides.gog.calls().len(), 1, "{method}");
            assert!(sides.legendary.calls().is_empty(), "{method}");
            assert!(sides.steam.calls().is_empty(), "{method}");
        }
    }

    /// 98.2-01: no store but GOG has a presence hook, so the router answers `unavailable` for every other runner and asks no
    /// side; a playtime post reaches GOG whichever runner the router is asked about (the op has none).
    #[test]
    fn presence_is_unavailable_for_every_runner_but_gog_and_the_playtime_post_is_always_gogs() {
        for runner in RUNNERS.into_iter().filter(|r| *r != RunnerName::Gog) {
            let sides = Sides::new();
            assert_eq!(
                ready(sides.routed.set_presence(runner, "app")),
                Err(HookError("unavailable")),
                "{}",
                runner.as_str()
            );
            assert_eq!(
                ready(sides.routed.clear_presence(runner)),
                Err(HookError("unavailable")),
                "{}",
                runner.as_str()
            );
            for side in sides.all() {
                assert!(side.calls().is_empty(), "{}", runner.as_str());
            }
        }
        for runner in RUNNERS {
            let sides = Sides::new();
            call(&sides.routed, "update_gog_playtime", runner);
            assert_eq!(sides.gog.calls().len(), 1, "{}", runner.as_str());
            assert!(sides.steam.calls().is_empty(), "{}", runner.as_str());
        }
    }

    #[test]
    fn wine_settings_write_is_the_shells_for_every_runner_and_reaches_no_side() {
        let (global, game) = (json!({"name": "global"}), json!({"name": "game"}));
        let sides = Sides::new();
        let write = WineSettingsWrite {
            global: Some(global.clone()),
            game: Some(game.clone()),
        };
        assert_eq!(
            ready(sides.routed.wine_settings_write("app", write)),
            Ok(())
        );
        assert_eq!(
            *sides.shell.lock().unwrap(),
            [("app".to_string(), Some(global), Some(game))]
        );
        for side in sides.all() {
            assert!(side.calls().is_empty());
        }
    }

    /// Before `gog_dispatch::install` the source has no context, so every gog hook answers the fixed word `unavailable` and no
    /// work starts (the hooks are installed on the launch context before the GOG one exists).
    #[test]
    fn the_gog_source_has_no_context_before_install_and_every_gog_hook_answers_unavailable() {
        assert!(GogShellSource.ctx().is_none());
        let hooks = gog_hooks();
        let gog = RunnerName::Gog;
        assert!(matches!(
            ready(hooks.game_title(gog, "app")),
            Err(HookError("unavailable"))
        ));
        assert!(matches!(
            ready(hooks.force_uninstall(gog, "app")),
            Err(HookError("unavailable"))
        ));
        assert!(matches!(
            ready(hooks.launch_facts(gog, "app")),
            Err(HookError("unavailable"))
        ));
        assert!(matches!(
            ready(hooks.launch(gog, "app", hand_off("app"))),
            Err(HookError("unavailable"))
        ));
        assert!(matches!(
            ready(hooks.sync_saves(gog, "app", sync_args())),
            Err(HookError("unavailable"))
        ));
    }

    /// The gog source reads the process facts the legendary source reads, at the call: the runner host (this process's
    /// environment and `PATH`), the wine host (its environment and, on a Mac, the Darwin release) and `--no-gui`.
    #[test]
    fn the_gog_source_hands_a_launch_the_runner_host_and_the_wine_host_of_this_process() {
        let gog = GogShellSource.hosts();
        let legendary = ShellLaunchSource.hosts();
        assert_eq!(gog.runner.path, std::env::var("PATH").unwrap_or_default());
        assert_eq!(gog.runner.path, legendary.runner.path);
        assert_eq!(gog.runner.env.len(), legendary.runner.env.len());
        assert_eq!(
            gog.prepare.wine.darwin_release,
            legendary.prepare.wine.darwin_release
        );
        #[cfg(target_os = "macos")]
        assert!(
            gog.prepare.wine.darwin_release.is_some(),
            "a Mac launch carries the Darwin release"
        );
        assert_eq!(GogShellSource.cli_no_gui(), ShellLaunchSource.cli_no_gui());
    }

    /// A sideload source over a test context: the shell's own source reads the one installed global, which a unit test cannot set.
    struct TestSideloadSource {
        ctx: Option<Arc<SideloadCtx>>,
    }

    impl SideloadLaunchSource for TestSideloadSource {
        fn ctx(&self) -> Option<Arc<SideloadCtx>> {
            self.ctx.clone()
        }

        fn hosts(&self) -> SideloadLaunchHosts {
            SideloadShellSource.hosts()
        }

        fn cli_no_gui(&self) -> bool {
            false
        }
    }

    const SIDELOAD_APP: &str = "sideload-app-1";

    /// A sideload context over a fake home whose library holds [`SIDELOAD_APP`].
    fn seeded_sideload_ctx(home: &gamelib_testutil::FakeHome) -> Arc<SideloadCtx> {
        let dir = home.root().join("userData").join("sideload_apps");
        std::fs::create_dir_all(&dir).unwrap();
        let entry = json!({
            "runner": "sideload", "app_name": SIDELOAD_APP, "title": "Oracle Sideload",
            "install": { "executable": "/g/game", "install_path": "/g", "platform": "linux", "is_dlc": false },
            "art_cover": "https://example.invalid/cover.png", "art_square": "https://example.invalid/square.png",
            "is_installed": true, "canRunOffline": true
        });
        std::fs::write(
            dir.join("library.json"),
            json!({ "games": [entry] }).to_string(),
        )
        .unwrap();
        Arc::new(sideload_dispatch::build_ctx(
            legendary_dispatch::tests::launch_over(home.root()),
            gamelib_sideload::ctx::Platform::Linux,
        ))
    }

    /// The tracer: a sideload hook asked through the router is answered by `SideloadHooks` over the sideload context.
    #[test]
    fn a_sideload_launch_facts_through_the_router_is_answered_by_the_sideload_hooks_over_the_sideload_context(
    ) {
        let home = gamelib_testutil::FakeHome::new("hooks-sideload");
        let source = TestSideloadSource {
            ctx: Some(seeded_sideload_ctx(&home)),
        };
        let routed = RoutedHooks::new(
            Arc::new(RecordingHooks::new()),
            Arc::new(RecordingHooks::new()),
            Arc::new(RecordingHooks::new()),
            Arc::new(SideloadHooks::new(Arc::new(source))),
        );
        let sideload = RunnerName::Sideload;
        let title = ready(routed.game_title(sideload, SIDELOAD_APP)).unwrap();
        assert_eq!(title, "Oracle Sideload", "the library of the context");
        let facts = ready(routed.launch_facts(sideload, SIDELOAD_APP)).unwrap();
        assert_eq!(facts.game_info["app_name"], SIDELOAD_APP);
        // A hook the sideload crate answers with the TS warning and success (it has no force-uninstall or save sync).
        assert!(ready(routed.force_uninstall(sideload, SIDELOAD_APP)).is_ok());
        assert!(ready(routed.sync_saves(sideload, SIDELOAD_APP, sync_args())).is_ok());
        // An app the library lacks is refused with the fixed word, by the crate.
        assert!(matches!(
            ready(routed.launch_facts(sideload, "not-in-the-library")),
            Err(HookError("failed"))
        ));
    }

    /// Before `sideload_dispatch::install` the source has no context, so every sideload hook answers the fixed word `unavailable`.
    #[test]
    fn the_sideload_source_has_no_context_before_install_and_every_sideload_hook_answers_unavailable(
    ) {
        assert!(SideloadShellSource.ctx().is_none());
        let hooks = sideload_hooks();
        let sideload = RunnerName::Sideload;
        assert!(matches!(
            ready(hooks.game_title(sideload, "app")),
            Err(HookError("unavailable"))
        ));
        assert!(matches!(
            ready(hooks.force_uninstall(sideload, "app")),
            Err(HookError("unavailable"))
        ));
        assert!(matches!(
            ready(hooks.launch_facts(sideload, "app")),
            Err(HookError("unavailable"))
        ));
        assert!(matches!(
            ready(hooks.launch(sideload, "app", hand_off("app"))),
            Err(HookError("unavailable"))
        ));
        assert!(matches!(
            ready(hooks.sync_saves(sideload, "app", sync_args())),
            Err(HookError("unavailable"))
        ));
    }

    /// The sideload source reads the process facts the legendary source reads, at the call.
    #[test]
    fn the_sideload_source_hands_a_launch_the_runner_host_and_the_wine_host_of_this_process() {
        let sideload = SideloadShellSource.hosts();
        let legendary = ShellLaunchSource.hosts();
        assert_eq!(
            sideload.runner.path,
            std::env::var("PATH").unwrap_or_default()
        );
        assert_eq!(sideload.runner.path, legendary.runner.path);
        assert_eq!(sideload.runner.env.len(), legendary.runner.env.len());
        assert_eq!(
            sideload.prepare.wine.darwin_release,
            legendary.prepare.wine.darwin_release
        );
        assert_eq!(
            SideloadShellSource.cli_no_gui(),
            ShellLaunchSource.cli_no_gui()
        );
    }

    /// Nile's setup, recorded: the app and the launch settings the prefix hook handed it, and what it answers.
    struct RecordingSetup {
        asked: std::sync::Mutex<Vec<(String, Value)>>,
        answer: Result<(), ()>,
    }

    impl RecordingSetup {
        fn new(answer: Result<(), ()>) -> Arc<RecordingSetup> {
            Arc::new(RecordingSetup {
                asked: std::sync::Mutex::new(Vec::new()),
                answer,
            })
        }

        fn asked(&self) -> Vec<(String, Value)> {
            self.asked.lock().unwrap().clone()
        }
    }

    impl NileSetupRun for RecordingSetup {
        fn run<'a>(
            &'a self,
            app_name: &'a str,
            launch_settings: &'a Value,
        ) -> SeamFuture<'a, Result<(), ()>> {
            self.asked
                .lock()
                .unwrap()
                .push((app_name.to_string(), launch_settings.clone()));
            let answer = self.answer;
            Box::pin(async move { answer })
        }
    }

    /// The launch's selected settings, as the wine prepare hands them to the hook.
    fn launch_settings() -> Value {
        serde_json::json!({
            "wineVersion": { "name": "CrossOver 24", "type": "crossover" },
            "wineCrossoverBottle": "a-bottle",
        })
    }

    /// A launch whose prefix gained the game runs the store's prepare hook with the app name and the launch's settings, and the
    /// hook runs nile's setup for that app on those settings, unchanged, once.
    #[test]
    fn the_nile_prefix_hook_runs_nile_setup_once_for_the_app() {
        let setup = RecordingSetup::new(Ok(()));
        let hook = NilePrefixHook::new(setup.clone());
        assert!(ready(hook.run("amzn1.adg.product.0001", &launch_settings())).is_ok());
        assert_eq!(
            setup.asked(),
            [("amzn1.adg.product.0001".to_string(), launch_settings())]
        );
    }

    /// A setup that failed is the crate's fixed launch error: no app name, no path, nothing of the setup's own text.
    #[test]
    fn a_failed_nile_setup_surfaces_as_the_fixed_launch_error_with_no_path() {
        let setup = RecordingSetup::new(Err(()));
        let hook = NilePrefixHook::new(setup.clone());
        let error = ready(hook.run("amzn1.adg.product.0001", &launch_settings())).unwrap_err();
        assert_eq!(error.general, "Error: the nile setup did not finish");
        assert_eq!(error.writer, error.general);
        assert!(!error.general.contains('/') && !error.general.contains("amzn1"));
    }

    /// The production setup is the crate's own `setup_in_launch` over a nile context: with none installed nothing starts and the
    /// hook fails; over a context, an app the library lacks is the crate's logged skip, which is not a failure.
    #[test]
    fn the_shell_nile_setup_runs_the_crates_setup_only_over_an_installed_context() {
        let settings = launch_settings();
        let app = "amzn1.adg.product.0001";
        assert!(ready(run_nile_setup(None, app, &settings)).is_err());
        assert!(ready(NilePrefixHook::shell().run(app, &settings)).is_err());
        let home = gamelib_testutil::FakeHome::new("hooks-nile-setup");
        let ctx = nile_dispatch::tests::bare_ctx(&home);
        assert!(ready(run_nile_setup(Some(&ctx), app, &settings)).is_ok());
        // Shutdown has begun: the guarded work is not started, and the hook fails rather than hanging a launch.
        ctx.launch.engine.shutdown.token().cancel();
        assert!(ready(run_nile_setup(Some(&ctx), app, &settings)).is_err());
    }

    /// The wiring the unit above cannot see from outside the crate (the steps hold the hook privately): the nile source builds its
    /// steps through `nile_steps` with the shell's prefix hook, and `nile_steps` fills the crate's hook seam.
    #[test]
    fn the_nile_source_builds_its_steps_with_the_prefix_hook_filled() {
        let this = include_str!("legendary_hooks.rs");
        let steps_fn = &this[this.find("fn nile_steps(").unwrap()..];
        let steps_fn = &steps_fn[..steps_fn.find("\n}\n").unwrap()];
        assert!(steps_fn.contains(".with_prefix_hook(hook)"), "{steps_fn}");
        let source = &this[this
            .find("impl NileLaunchSource for NileShellSource")
            .unwrap()..];
        let source = &source[..source.find("\n}\n").unwrap()];
        let steps_method = &source[source.find("fn steps(").unwrap()..];
        assert!(
            steps_method.contains("nile_steps(ctx, hosts, Arc::new(NilePrefixHook::shell()))"),
            "{steps_method}"
        );
    }

    /// A nile source over a test context: the shell's own reads the one installed global, which a unit test cannot set.
    struct TestNileSource {
        ctx: Option<Arc<NileCtx>>,
    }

    impl NileLaunchSource for TestNileSource {
        fn ctx(&self) -> Option<Arc<NileCtx>> {
            self.ctx.clone()
        }

        fn hosts(&self) -> NileLaunchHosts {
            NileShellSource.hosts()
        }

        fn cli_no_gui(&self) -> bool {
            false
        }
    }

    /// The nile arm answers from the crate over its context, and the router sends the nile runner's five funnel ops to it (92.3-12:
    /// the Rust nile library boots in the same commit).
    #[test]
    fn the_nile_arm_answers_from_the_crate_over_its_context_and_the_router_routes_nile_to_it() {
        let home = gamelib_testutil::FakeHome::new("hooks-nile-arm");
        let nile = Arc::new(NileHooks::new(Arc::new(TestNileSource {
            ctx: Some(nile_dispatch::tests::bare_ctx(&home)),
        })));
        // The crate answers a hook it has (a game the library lacks is refused with the fixed word, not `unavailable`).
        assert!(matches!(
            ready(nile.launch_facts(RunnerName::Nile, "amzn1.adg.product.0001")),
            Err(HookError("failed"))
        ));
        // And only for its own runner.
        assert!(matches!(
            ready(nile.launch_facts(RunnerName::Sideload, "app")),
            Err(HookError("unavailable"))
        ));
        let routed = RoutedHooks::new(
            Arc::new(RecordingHooks::new()),
            Arc::new(RecordingHooks::new()),
            nile,
            Arc::new(RecordingHooks::new()),
        );
        // The router reaches the nile arm: the crate's fixed refusal comes back.
        assert!(matches!(
            ready(routed.launch_facts(RunnerName::Nile, "amzn1.adg.product.0001")),
            Err(HookError("failed"))
        ));
    }

    /// A nile source with no context installed answers `unavailable` for every hook (the shell installs the context after the
    /// launch context carries the hooks).
    #[test]
    fn the_nile_source_has_no_context_before_install_and_every_nile_hook_answers_unavailable() {
        assert!(NileShellSource.ctx().is_none());
        let hooks = nile_hooks();
        let nile = RunnerName::Nile;
        assert!(matches!(
            ready(hooks.game_title(nile, "app")),
            Err(HookError("unavailable"))
        ));
        assert!(matches!(
            ready(hooks.launch(nile, "app", hand_off("app"))),
            Err(HookError("unavailable"))
        ));
    }

    /// A side of the router, named.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Side {
        Legendary,
        Gog,
        Nile,
        Sideload,
        Steam,
        /// The router itself: no store side was asked.
        Router,
        Shell,
    }

    /// The side that answered `method` for `runner` on a fresh router: the one recorder that was asked, and only that one.
    fn side_that_answered(method: &str, runner: RunnerName) -> Side {
        let sides = Sides::new();
        call(&sides.routed, method, runner);
        let asked: Vec<(Side, &Arc<RecordingHooks>)> = [
            (Side::Legendary, &sides.legendary),
            (Side::Gog, &sides.gog),
            (Side::Nile, &sides.nile),
            (Side::Sideload, &sides.sideload),
            (Side::Steam, &sides.steam),
        ]
        .into_iter()
        .filter(|(_, side)| !side.calls().is_empty())
        .collect();
        if !sides.shell.lock().unwrap().is_empty() {
            assert!(asked.is_empty(), "{method} {}", runner.as_str());
            return Side::Shell;
        }
        if asked.is_empty() {
            return Side::Router;
        }
        assert_eq!(
            asked.len(),
            1,
            "{method} for {} was answered by more than one side",
            runner.as_str()
        );
        assert_eq!(asked[0].1.calls().len(), 1, "{method} {}", runner.as_str());
        asked[0].0
    }

    /// Which runner's hooks answer where, written out cell by cell (92.3-10, T-92.3-31): a hook routed to the wrong side is a
    /// launch answered by the wrong manager, and nothing else would notice. The columns are the hooks in the trait's order.
    ///
    /// - Nile's five funnel ops are the nile arm's (92.3-12, in the commit the Rust nile library boots, so no nile launch reaches a
    ///   library that has not loaded).
    /// - Steam's five funnel ops are [`SteamNotInFunnel`]'s: the funnel refuses a Steam game at its entry.
    /// - `update_gog_playtime` carries no runner, and only GOG posts a playtime session, so it is GOG's in every row.
    /// - Presence outside GOG and `persist_bottle_wine_version` in every row are the router's own `unavailable` (98.2-01).
    /// - `wine_settings_write` is the shell's own settings write in every row (98.1-08).
    #[test]
    fn side_table_is_pinned() {
        use Side::{
            Gog as G, Legendary as L, Nile as N, Router as R, Shell as H, Sideload as D, Steam as S,
        };
        const HOOKS: [&str; 10] = [
            "game_title",
            "force_uninstall",
            "launch_facts",
            "launch",
            "sync_saves",
            "set_presence",
            "clear_presence",
            "persist_bottle_wine_version",
            "update_gog_playtime",
            "wine_settings_write",
        ];
        let table: [(RunnerName, [Side; 10]); 5] = [
            (RunnerName::Legendary, [L, L, L, L, L, R, R, R, G, H]),
            (RunnerName::Gog, [G, G, G, G, G, G, G, R, G, H]),
            (RunnerName::Nile, [N, N, N, N, N, R, R, R, G, H]),
            (RunnerName::Sideload, [D, D, D, D, D, R, R, R, G, H]),
            (RunnerName::Steam, [S, S, S, S, S, R, R, R, G, H]),
        ];
        assert_eq!(
            table.iter().map(|(runner, _)| *runner).collect::<Vec<_>>(),
            RUNNERS,
            "a row for every runner"
        );
        assert_eq!(
            HOOKS.to_vec(),
            ROUTES.iter().map(|(name, _)| *name).collect::<Vec<_>>(),
            "a column for every hook, in the trait's order"
        );
        let mut cells = 0;
        for (runner, row) in table {
            for (method, want) in HOOKS.into_iter().zip(row) {
                assert_eq!(
                    side_that_answered(method, runner),
                    want,
                    "{method} for {}",
                    runner.as_str()
                );
                cells += 1;
            }
        }
        assert_eq!(cells, 50, "every cell ran");
    }

    /// The names of the methods declared between `start` and `end` in `source`.
    fn method_names<'a>(source: &'a str, start: &str, end: &str) -> Vec<&'a str> {
        let from = source.find(start).unwrap_or_else(|| panic!("no {start}"));
        let body = &source[from..];
        let body = &body[..body.find(end).unwrap_or(body.len())];
        body.lines()
            .filter_map(|line| line.strip_prefix("    fn "))
            .filter_map(|rest| rest.split(['(', '<']).next())
            .collect()
    }

    #[test]
    fn the_table_names_every_method_the_trait_has() {
        let trait_source = include_str!("../crates/gamelib-launch/src/hooks.rs");
        let in_trait = method_names(
            trait_source,
            "pub trait ManagerHooks",
            "#[cfg(feature = \"testing\")]",
        );
        let in_table: Vec<&str> = ROUTES.iter().map(|(name, _)| *name).collect();
        assert_eq!(
            in_trait, in_table,
            "the trait's methods and the table's rows"
        );

        // Every method is overridden by name in the router: none left to the trait's `unavailable` default.
        let this = include_str!("legendary_hooks.rs");
        let in_router = method_names(
            this,
            "impl ManagerHooks for RoutedHooks",
            "/// What the legendary hooks read from the running shell",
        );
        assert_eq!(
            in_router, in_table,
            "the router overrides every method, in the trait's order"
        );
    }
}
