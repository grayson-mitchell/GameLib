//! The router the launch funnel's manager hooks go through (91.1-16, D-16; the gog arm 92.1-08).
//!
//! The funnel and the runner's error handler ask the TS library managers for a few things (`ManagerHooks`). Legendary's
//! five are answered in Rust now (`gamelib_legendary::launch::LegendaryHooks`), and so are GOG's five (92.1-08,
//! `gamelib_gog::launch::GogHooks` over the GOG context the ops use); every other runner, and every hook a Rust side does not
//! take, still reaches the sidecar. [`RoutedHooks`] sits in front of all three and is the only place that decides. It overrides
//! every trait method on purpose: a method left to the trait default would answer `unavailable` for a runner whose TS manager
//! really implements it, and nothing else would notice (RESEARCH Pitfall 9). The static test below calls each method for each
//! runner and pins the side that answered; a method added to the trait without a row in that table fails it.
//!
//! The five a Rust side takes are `game_title`, `force_uninstall`, `launch_facts`, `launch` and `sync_saves`. GOG's crate also
//! answers the presence pair and the playtime post, and from 92.1-10 they are GOG's: `set_presence` and `clear_presence` for the
//! gog runner (every other runner's presence stays on the sidecar, which still holds their TS managers) and `update_gog_playtime`
//! for every call, because it carries no runner and only GOG posts a playtime session. They moved in the commit the TS presence
//! and playtime boot legs went off, so each has exactly one owner at every commit.
//!
//! A gog hook that fails answers a fixed category word (`unavailable`, `failed`) and the shell only logs it: nothing here
//! branches on the word (92-26), so no routing or retry decision hangs on an error's spelling.
//!
//! `wine_settings_write` and `persist_bottle_wine_version` go to the sidecar for every runner, legendary and GOG included.
//! D-16 listed the settings write-back among the legendary ops that become Rust; the operator amended that half on 2026-12-08,
//! at plan time (91.1-16, RESEARCH Open Question 4, option a), and 91.1-01 recorded it in COVERAGE.md. A Rust write lands
//! behind the TS config objects' in-memory copies (`GlobalConfigV0` answers from `this.config`, `GameConfig` writes its whole
//! cached document), so the next TS settings write could put the old `wineVersion` back; the TS stores stay the one writer until
//! Phase 98 moves them. That is also where `check_wine`'s persisted Wine write lands for a GOG launch (92-16): the live first
//! run is the 92.2 gate's item 2 on the Mac and Phase 99 on Windows.

use std::sync::Arc;

use gamelib_core::process::BoxFuture;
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
use serde_json::Value;

use crate::{gog_dispatch, launch_dispatch, legendary_dispatch, single_instance, wine_dispatch};

/// The hooks a launch context carries: legendary's and GOG's in Rust, the rest over the sidecar.
pub(crate) struct RoutedHooks {
    legendary: Arc<dyn ManagerHooks>,
    gog: Arc<dyn ManagerHooks>,
    sidecar: Arc<dyn ManagerHooks>,
}

impl RoutedHooks {
    pub(crate) fn new(
        legendary: Arc<dyn ManagerHooks>,
        gog: Arc<dyn ManagerHooks>,
        sidecar: Arc<dyn ManagerHooks>,
    ) -> RoutedHooks {
        RoutedHooks {
            legendary,
            gog,
            sidecar,
        }
    }

    /// The side that answers one of the five ops a Rust side takes (`game_title`, `force_uninstall`, `launch_facts`,
    /// `launch`, `sync_saves`): legendary's own for legendary, GOG's own for GOG, the sidecar for every other runner.
    fn side(&self, runner: RunnerName) -> &Arc<dyn ManagerHooks> {
        match runner {
            RunnerName::Legendary => &self.legendary,
            RunnerName::Gog => &self.gog,
            _ => &self.sidecar,
        }
    }

    /// The side that answers `set_presence` and `clear_presence`: GOG's for the gog runner, the sidecar for every other runner.
    fn presence_side(&self, runner: RunnerName) -> &Arc<dyn ManagerHooks> {
        match runner {
            RunnerName::Gog => &self.gog,
            _ => &self.sidecar,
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

    // Presence and the playtime post (92.1-10): GOG's for the gog runner and the runner-less playtime post; legendary defines
    // none of them, and every other runner's presence is still its TS manager's.

    fn set_presence(&self, runner: RunnerName, app_name: &str) -> BoxFuture<Result<(), HookError>> {
        self.presence_side(runner).set_presence(runner, app_name)
    }

    fn clear_presence(&self, runner: RunnerName) -> BoxFuture<Result<(), HookError>> {
        self.presence_side(runner).clear_presence(runner)
    }

    fn persist_bottle_wine_version(
        &self,
        runner: RunnerName,
        app_name: &str,
        wine: Value,
    ) -> BoxFuture<Result<(), HookError>> {
        self.sidecar
            .persist_bottle_wine_version(runner, app_name, wine)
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

    /// Sidecar-answered for every runner, legendary and GOG included, until Phase 98: D-16's write-back half, amended by the
    /// operator on 2026-12-08 at plan time (see the module comment). The op carries no runner, so nothing here could
    /// route it by one.
    fn wine_settings_write(
        &self,
        app_name: &str,
        write: WineSettingsWrite,
    ) -> BoxFuture<Result<(), HookError>> {
        self.sidecar.wine_settings_write(app_name, write)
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

#[cfg(test)]
mod tests {
    use std::future::Future;
    use std::sync::Arc;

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

    /// The three sides, each recording what it was asked, and the router over them.
    struct Sides {
        legendary: Arc<RecordingHooks>,
        gog: Arc<RecordingHooks>,
        sidecar: Arc<RecordingHooks>,
        routed: RoutedHooks,
    }

    impl Sides {
        fn new() -> Sides {
            let legendary = Arc::new(RecordingHooks::new());
            let gog = Arc::new(RecordingHooks::new());
            let sidecar = Arc::new(RecordingHooks::new());
            let routed = RoutedHooks::new(legendary.clone(), gog.clone(), sidecar.clone());
            Sides {
                legendary,
                gog,
                sidecar,
                routed,
            }
        }

        /// The side that answers `runner`'s call of a method routed as `takes`.
        fn answering(&self, runner: RunnerName, takes: Takes) -> &Arc<RecordingHooks> {
            match (takes, runner) {
                (Takes::LegendaryAndGog, RunnerName::Legendary) => &self.legendary,
                (Takes::LegendaryAndGog | Takes::GogOnly, RunnerName::Gog)
                | (Takes::GogAlways, _) => &self.gog,
                _ => &self.sidecar,
            }
        }

        /// Every side that did not answer.
        fn others(&self, answering: &Arc<RecordingHooks>) -> Vec<&Arc<RecordingHooks>> {
            [&self.legendary, &self.gog, &self.sidecar]
                .into_iter()
                .filter(|side| !Arc::ptr_eq(side, answering))
                .collect()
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
            sides.sidecar.calls(),
            [
                call("nile-app", RunnerName::Nile),
                call("side-app", RunnerName::Sideload),
                call("steam-app", RunnerName::Steam),
            ],
            "nile, sideload and steam reach the sidecar"
        );
    }

    /// Who answers a method.
    #[derive(Clone, Copy)]
    enum Takes {
        /// Legendary's side for legendary, GOG's for gog; the sidecar for every other runner.
        LegendaryAndGog,
        /// GOG's side for the gog runner; the sidecar for every other runner, legendary included.
        GogOnly,
        /// GOG's side for every call (the op carries no runner).
        GogAlways,
        /// The sidecar for every runner.
        Sidecar,
    }

    /// One row per `ManagerHooks` method: its name, and who answers it. The count below is the trait's;
    /// `the_table_names_every_method_the_trait_has` reads the trait's source, so a method added to the trait without a row here,
    /// and an override left out of [`RoutedHooks`], both fail.
    const ROUTES: [(&str, Takes); 10] = [
        ("game_title", Takes::LegendaryAndGog),
        ("force_uninstall", Takes::LegendaryAndGog),
        ("launch_facts", Takes::LegendaryAndGog),
        ("launch", Takes::LegendaryAndGog),
        ("sync_saves", Takes::LegendaryAndGog),
        // 92.1-10: GOG's presence pair and playtime post moved with the TS boot legs. Another runner's presence is its TS manager's.
        ("set_presence", Takes::GogOnly),
        ("clear_presence", Takes::GogOnly),
        ("persist_bottle_wine_version", Takes::Sidecar),
        ("update_gog_playtime", Takes::GogAlways),
        // D-16's write-back half, amended by the operator on 2026-12-08 at plan time (91.1-16): sidecar for every runner,
        // legendary and GOG included, until Phase 98 moves the settings stores. The op carries no runner.
        ("wine_settings_write", Takes::Sidecar),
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
                let answering = sides.answering(runner, takes);
                let seen: Vec<&str> = answering.calls().iter().map(method_of).collect();
                assert_eq!(
                    seen,
                    [method],
                    "{method} for {} reached the wrong side",
                    runner.as_str()
                );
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
            .filter(|(_, takes)| !matches!(takes, Takes::Sidecar))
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
            assert!(sides.sidecar.calls().is_empty(), "{method}");
        }
    }

    /// 92.1-10: another runner's presence is still its TS manager's, legendary's included, and a playtime post reaches GOG whichever
    /// runner the router is asked about (the op has none).
    #[test]
    fn presence_stays_on_the_sidecar_for_every_runner_but_gog_and_the_playtime_post_is_always_gogs()
    {
        for runner in RUNNERS.into_iter().filter(|r| *r != RunnerName::Gog) {
            for method in ["set_presence", "clear_presence"] {
                let sides = Sides::new();
                call(&sides.routed, method, runner);
                assert_eq!(
                    sides.sidecar.calls().len(),
                    1,
                    "{method} {}",
                    runner.as_str()
                );
                assert!(sides.gog.calls().is_empty(), "{method} {}", runner.as_str());
            }
        }
        for runner in RUNNERS {
            let sides = Sides::new();
            call(&sides.routed, "update_gog_playtime", runner);
            assert_eq!(sides.gog.calls().len(), 1, "{}", runner.as_str());
            assert!(sides.sidecar.calls().is_empty(), "{}", runner.as_str());
        }
    }

    #[test]
    fn wine_settings_write_stays_on_the_sidecar_for_every_runner_legendary_and_gog_included() {
        // The one row of the table that differs from D-16 as locked (the amendment is in the module comment).
        assert!(ROUTES
            .iter()
            .any(|(method, takes)| *method == "wine_settings_write"
                && matches!(takes, Takes::Sidecar)));
        for runner in RUNNERS {
            let sides = Sides::new();
            call(&sides.routed, "wine_settings_write", runner);
            assert!(sides.legendary.calls().is_empty(), "{}", runner.as_str());
            assert!(sides.gog.calls().is_empty(), "{}", runner.as_str());
            assert_eq!(sides.sidecar.calls().len(), 1, "{}", runner.as_str());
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
