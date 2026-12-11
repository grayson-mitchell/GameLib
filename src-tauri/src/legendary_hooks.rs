//! The router the launch funnel's manager hooks go through (91.1-16, D-16).
//!
//! The funnel and the runner's error handler ask the TS library managers for a few things (`ManagerHooks`). Legendary's
//! five are answered in Rust now (`gamelib_legendary::launch::LegendaryHooks`); every other runner, and every hook
//! legendary does not take, still reaches the sidecar. [`RoutedHooks`] sits in front of both and is the only place that
//! decides. It overrides every trait method on purpose: a method left to the trait default would answer `unavailable`
//! for a runner whose TS manager really implements it, and nothing else would notice (RESEARCH Pitfall 9). The static
//! test below calls each method for each runner and pins the side that answered; a method added to the trait without a
//! row in that table fails it.
//!
//! `wine_settings_write` goes to the sidecar for every runner, legendary included. D-16 listed the settings write-back
//! among the legendary ops that become Rust; the operator amended that half on 2026-12-08, at plan time (91.1-16, RESEARCH
//! Open Question 4, option a), and 91.1-01 recorded it in COVERAGE.md. A Rust write lands behind the TS config objects'
//! in-memory copies (`GlobalConfigV0` answers from `this.config`, `GameConfig` writes its whole cached document), so the
//! next TS settings write could put the old `wineVersion` back; the TS stores stay the one writer until Phase 98 moves
//! them.

use std::sync::Arc;

use gamelib_core::process::BoxFuture;
use gamelib_launch::hooks::{
    HookError, LaunchFacts, LaunchHookArgs, LaunchHookReply, ManagerHooks, SyncSavesArgs,
    WineSettingsWrite,
};
use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_launch::runner::RunnerName;
use gamelib_legendary::ctx::LegendaryCtx;
use gamelib_legendary::launch::{LaunchHosts, LaunchSource, LegendaryHooks};
use serde_json::Value;

use crate::{launch_dispatch, legendary_dispatch, single_instance, wine_dispatch};

/// The hooks a launch context carries: legendary's in Rust, the rest over the sidecar.
pub(crate) struct RoutedHooks {
    legendary: Arc<dyn ManagerHooks>,
    sidecar: Arc<dyn ManagerHooks>,
}

impl RoutedHooks {
    pub(crate) fn new(
        legendary: Arc<dyn ManagerHooks>,
        sidecar: Arc<dyn ManagerHooks>,
    ) -> RoutedHooks {
        RoutedHooks { legendary, sidecar }
    }

    /// The side that answers one of the five ops legendary takes (`game_title`, `force_uninstall`, `launch_facts`,
    /// `launch`, `sync_saves`): legendary's own for legendary, the sidecar for every other runner.
    fn side(&self, runner: RunnerName) -> &Arc<dyn ManagerHooks> {
        if runner == RunnerName::Legendary {
            &self.legendary
        } else {
            &self.sidecar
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

    // The five below are the TS managers' for every runner: legendary defines none of them.

    fn set_presence(&self, runner: RunnerName, app_name: &str) -> BoxFuture<Result<(), HookError>> {
        self.sidecar.set_presence(runner, app_name)
    }

    fn clear_presence(&self, runner: RunnerName) -> BoxFuture<Result<(), HookError>> {
        self.sidecar.clear_presence(runner)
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
        self.sidecar
            .update_gog_playtime(app_name, start_iso, end_iso)
    }

    /// Sidecar-answered for every runner, legendary included, until Phase 98: D-16's write-back half, amended by the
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
/// `--no-gui`.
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
        // The sidecar's `isCLINoGui` is `process.argv.includes('--no-gui')`, and the sidecar receives the flag from this
        // process's own arguments (`single_instance::sidecar_forward_args`), so this process's arguments say the same.
        let args: Vec<String> = std::env::args().skip(1).collect();
        single_instance::cli_no_gui(&args)
    }
}

/// Legendary's launch hooks over the running shell.
pub(crate) fn legendary_hooks() -> Arc<dyn ManagerHooks> {
    Arc::new(LegendaryHooks::new(Arc::new(ShellLaunchSource)))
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

    fn router() -> (Arc<RecordingHooks>, Arc<RecordingHooks>, RoutedHooks) {
        let legendary = Arc::new(RecordingHooks::new());
        let sidecar = Arc::new(RecordingHooks::new());
        let routed = RoutedHooks::new(legendary.clone(), sidecar.clone());
        (legendary, sidecar, routed)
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
        let (legendary, sidecar, routed) = router();
        let _ = ready(routed.launch(RunnerName::Legendary, "epic-app", hand_off("epic-app")));
        let _ = ready(routed.launch(RunnerName::Gog, "gog-app", hand_off("gog-app")));
        let call = |app: &str, runner| HookCall::Launch {
            runner,
            app_name: app.to_string(),
            args: hand_off(app),
        };
        assert_eq!(
            legendary.calls(),
            [call("epic-app", RunnerName::Legendary)],
            "a legendary launch reaches the legendary side only"
        );
        assert_eq!(
            sidecar.calls(),
            [call("gog-app", RunnerName::Gog)],
            "a gog launch reaches the sidecar only"
        );
    }

    /// One row per `ManagerHooks` method: its name, and whether legendary answers it (for the legendary runner). The count
    /// below is the trait's; `the_table_names_every_method_the_trait_has` reads the trait's source, so a method added to the
    /// trait without a row here, and an override left out of [`RoutedHooks`], both fail.
    const ROUTES: [(&str, bool); 10] = [
        ("game_title", true),
        ("force_uninstall", true),
        ("launch_facts", true),
        ("launch", true),
        ("sync_saves", true),
        ("set_presence", false),
        ("clear_presence", false),
        ("persist_bottle_wine_version", false),
        ("update_gog_playtime", false),
        // D-16's write-back half, amended by the operator on 2026-12-08 at plan time (91.1-16): sidecar for every runner,
        // legendary included, until Phase 98 moves the settings stores. The op carries no runner.
        ("wine_settings_write", false),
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
            for (method, legendary_takes) in ROUTES {
                let (legendary, sidecar, routed) = router();
                call(&routed, method, runner);
                let (answering, other) = if runner == RunnerName::Legendary && legendary_takes {
                    (&legendary, &sidecar)
                } else {
                    (&sidecar, &legendary)
                };
                let seen: Vec<&str> = answering.calls().iter().map(method_of).collect();
                assert_eq!(
                    seen,
                    [method],
                    "{method} for {} reached the wrong side",
                    runner.as_str()
                );
                assert!(
                    other.calls().is_empty(),
                    "{method} for {} reached both sides",
                    runner.as_str()
                );
                cases += 1;
            }
        }
        assert_eq!(cases, RUNNERS.len() * ROUTES.len(), "every case ran");
    }

    #[test]
    fn wine_settings_write_stays_on_the_sidecar_for_every_runner_legendary_included() {
        // The one row of the table that differs from D-16 as locked (the amendment is in the module comment).
        assert!(ROUTES.contains(&("wine_settings_write", false)));
        for runner in RUNNERS {
            let (legendary, sidecar, routed) = router();
            call(&routed, "wine_settings_write", runner);
            assert!(legendary.calls().is_empty(), "{}", runner.as_str());
            assert_eq!(sidecar.calls().len(), 1, "{}", runner.as_str());
        }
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
