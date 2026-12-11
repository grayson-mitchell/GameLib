//! `LegendaryHooks`: the legendary half of the launch funnel's `ManagerHooks` (91.1-16, D-16).
//!
//! The funnel asks its store manager for a handful of things (`launch_facts`, `launch`, `game_title`,
//! `force_uninstall`, `sync_saves`). Until 91.1 the shell answered all of them over the sidecar, in the TS manager.
//! This type answers the five legendary takes from Rust: the launch composition of [`super::launch`], the facts and
//! title reads of [`super::launch_facts`] and [`super::game_title`], and the two ops the 91 flows already ported
//! (`legendary_force_uninstall`, `legendary_sync_saves`). Every other hook method keeps the trait default
//! (`unavailable`): the shell's router never sends one here, and `wine_settings_write` stays with the TS settings
//! stores until Phase 98 (D-16's write-back half, amended by the operator on 2026-12-08).
//!
//! The crate reads no process fact of its own, so the shell supplies them through [`LaunchSource`], per call: the
//! context (looked up late, because the hooks are installed on the launch context before the legendary one exists),
//! the process hosts a launch runs under and whether the process started with `--no-gui`.
//!
//! A hook that fails answers the fixed category `failed` (T-88.2-14): no error text crosses into the funnel. A launch
//! that goes wrong is not a hook failure, though: it is the `{ launched: false }` answer, with the exception lines
//! written by [`super::launch`].

use std::sync::Arc;

use gamelib_core::process::BoxFuture;
use gamelib_launch::hooks::{
    GlobalFacts, HookError, LaunchFacts as SeamLaunchFacts, LaunchHookArgs, LaunchHookReply,
    ManagerHooks, SyncDirection, SyncSavesArgs,
};
use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_launch::runner::RunnerName;
use gamelib_log::{Level, Prefix};
use serde_json::{json, Value};

use super::{
    game_title, get_game_info, launch, launch_facts, GamelibLaunchSteps, LaunchArguments,
    LaunchHosts, LaunchRequest, LaunchSteps,
};
use crate::ctx::LegendaryCtx;

/// What the shell knows that a legendary hook may not read for itself.
pub trait LaunchSource: Send + Sync {
    /// The legendary context, or `None` before the shell installed it (every hook then answers `unavailable`).
    fn ctx(&self) -> Option<Arc<LegendaryCtx>>;

    /// The process facts a launch runs under (its environment and `PATH`, the prepare step's host and the tool facts),
    /// read now, never held: the environment a launch sees is the one at the launch.
    fn hosts(&self) -> LaunchHosts;

    /// `isCLINoGui`: the process was started with `--no-gui`.
    fn cli_no_gui(&self) -> bool;

    /// The launcher steps one call goes through. Production is [`GamelibLaunchSteps`] over the context; a test answers
    /// its own.
    fn steps(&self, ctx: &Arc<LegendaryCtx>, hosts: LaunchHosts) -> Arc<dyn LaunchSteps> {
        Arc::new(GamelibLaunchSteps::new((**ctx).clone(), hosts))
    }
}

/// `ManagerHooks` for legendary.
pub struct LegendaryHooks {
    source: Arc<dyn LaunchSource>,
}

impl LegendaryHooks {
    pub fn new(source: Arc<dyn LaunchSource>) -> LegendaryHooks {
        LegendaryHooks { source }
    }
}

/// The funnel's `launch` frame as the crate's request: the arguments as the TS passed them (an absent one stays absent,
/// a launch option that is not an object is none), `isCLINoGui`, the log hand-off and the runner host.
pub fn launch_request(
    app_name: &str,
    args: LaunchHookArgs,
    host: RunnerHost,
    no_gui: bool,
) -> LaunchRequest {
    LaunchRequest {
        app_name: app_name.to_string(),
        launch_arguments: match args.launch_arguments {
            None | Some(Value::Null) => None,
            Some(value) => {
                Some(serde_json::from_value::<LaunchArguments>(value).unwrap_or_default())
            }
        },
        args: args.args.unwrap_or_default(),
        skip_version_check: args.skip_version_check.unwrap_or(false),
        no_gui,
        log: args.log.to_runner_hand_off(),
        host,
    }
}

/// Whether the names a launch puts on legendary's command line may go there: the game's, and a DLC's from a launch option.
/// A name that starts with `-` would be read as an option of legendary's own (T-91.1-39's neighbour: the renderer sends the
/// launch option).
fn names_are_run_safe(app_name: &str, launch_arguments: Option<&LaunchArguments>) -> bool {
    crate::is_run_safe_app_name(app_name)
        && launch_arguments
            .and_then(|arguments| arguments.dlc_app_name.as_deref())
            .map_or(true, crate::is_run_safe_app_name)
}

/// `{ env, path }`, the shape the crate's ops decode a [`RunnerHost`] from.
fn host_value(host: &RunnerHost) -> Value {
    json!({ "env": host.env, "path": host.path })
}

/// A `legendary_*` op over `[call, host]`, the way the renderer's channel reaches it, so the hook is held to the same
/// bounds on its arguments and to the same shutdown contract as the channel.
async fn run_op(
    ctx: &LegendaryCtx,
    op: &str,
    call: Value,
    host: &RunnerHost,
) -> Result<Value, String> {
    crate::dispatch(op, &[call, host_value(host)], ctx).await
}

/// The TS handler's line for a failed save sync (`answerFunnelHook`'s `sync_saves` catch), without the JS error text: the
/// op's fixed failure word stands in for it.
fn sync_failure_line(direction: SyncDirection, title: &str, failure: &str) -> String {
    match direction {
        SyncDirection::SkipUpload => {
            format!("Error while downloading saves for {title}. {failure}")
        }
        SyncDirection::SkipDownload => {
            format!("Error uploading saves for {title}. Error: {failure}")
        }
    }
}

impl ManagerHooks for LegendaryHooks {
    fn game_title(
        &self,
        runner: RunnerName,
        app_name: &str,
    ) -> BoxFuture<Result<String, HookError>> {
        let source = Arc::clone(&self.source);
        let app_name = app_name.to_string();
        Box::pin(async move {
            if runner != RunnerName::Legendary {
                return Err(HookError("unavailable"));
            }
            let ctx = source.ctx().ok_or(HookError("unavailable"))?;
            game_title(&ctx, &app_name).map_err(|_| HookError("failed"))
        })
    }

    fn force_uninstall(
        &self,
        runner: RunnerName,
        app_name: &str,
    ) -> BoxFuture<Result<(), HookError>> {
        let source = Arc::clone(&self.source);
        let app_name = app_name.to_string();
        Box::pin(async move {
            if runner != RunnerName::Legendary {
                return Err(HookError("unavailable"));
            }
            let ctx = source.ctx().ok_or(HookError("unavailable"))?;
            let host = source.hosts().runner;
            run_op(
                &ctx,
                "legendary_force_uninstall",
                json!({ "appName": app_name }),
                &host,
            )
            .await
            .map(|_| ())
            .map_err(|_| HookError("failed"))
        })
    }

    fn launch_facts(
        &self,
        runner: RunnerName,
        app_name: &str,
    ) -> BoxFuture<Result<SeamLaunchFacts, HookError>> {
        let source = Arc::clone(&self.source);
        let app_name = app_name.to_string();
        Box::pin(async move {
            if runner != RunnerName::Legendary {
                return Err(HookError("unavailable"));
            }
            let ctx = source.ctx().ok_or(HookError("unavailable"))?;
            let steps = source.steps(&ctx, source.hosts());
            let facts = launch_facts(&ctx, steps.as_ref(), &app_name, source.cli_no_gui())
                .map_err(|_| HookError("failed"))?;
            Ok(SeamLaunchFacts {
                game_info: facts.game_info,
                settings: facts.settings,
                is_native: facts.is_native,
                global: GlobalFacts {
                    minimize_on_launch: facts.minimize_on_launch,
                    no_tray_icon: facts.no_tray_icon,
                    disable_logs: facts.disable_logs,
                    disable_playtime_sync: facts.disable_playtime_sync,
                },
                cli_no_gui: facts.cli_no_gui,
            })
        })
    }

    fn launch(
        &self,
        runner: RunnerName,
        app_name: &str,
        args: LaunchHookArgs,
    ) -> BoxFuture<Result<LaunchHookReply, HookError>> {
        let source = Arc::clone(&self.source);
        let app_name = app_name.to_string();
        Box::pin(async move {
            if runner != RunnerName::Legendary {
                return Err(HookError("unavailable"));
            }
            let ctx = source.ctx().ok_or(HookError("unavailable"))?;
            let hosts = source.hosts();
            let request =
                launch_request(&app_name, args, hosts.runner.clone(), source.cli_no_gui());
            if !names_are_run_safe(&app_name, request.launch_arguments.as_ref()) {
                return Err(HookError("failed"));
            }
            let steps = source.steps(&ctx, hosts);
            let outcome = launch(&ctx, steps.as_ref(), request).await;
            Ok(LaunchHookReply {
                launched: outcome.launched,
                rotated: outcome.rotated,
            })
        })
    }

    fn sync_saves(
        &self,
        runner: RunnerName,
        app_name: &str,
        args: SyncSavesArgs,
    ) -> BoxFuture<Result<(), HookError>> {
        let source = Arc::clone(&self.source);
        let app_name = app_name.to_string();
        Box::pin(async move {
            if runner != RunnerName::Legendary {
                return Err(HookError("unavailable"));
            }
            let ctx = source.ctx().ok_or(HookError("unavailable"))?;
            let host = source.hosts().runner;
            // `game.syncSaves(direction, savesPath ?? undefined, gogSaves)`: a store with no path answers its own
            // `No path provided.`; the GOG saves are GOG's.
            let path = args.saves_path.as_str().unwrap_or_default();
            let call = json!({
                "appName": app_name,
                "arg": args.direction.flag(),
                "path": path,
            });
            match run_op(&ctx, "legendary_sync_saves", call, &host).await {
                Ok(_) => Ok(()),
                Err(failure) => {
                    let title = get_game_info(&ctx, &app_name)
                        .ok()
                        .and_then(|info| {
                            info.get("title")
                                .and_then(Value::as_str)
                                .map(str::to_string)
                        })
                        .unwrap_or_default();
                    ctx.log_as(
                        Prefix::Backend,
                        Level::Error,
                        &sync_failure_line(args.direction, &title, &failure),
                    );
                    Err(HookError("failed"))
                }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use gamelib_launch::funnel::log::{LogHandOffWire, LogTargetWire};

    use super::*;

    /// A source with no context, as the shell is before it installs the legendary one.
    struct NoContext;

    impl LaunchSource for NoContext {
        fn ctx(&self) -> Option<Arc<LegendaryCtx>> {
            None
        }

        fn hosts(&self) -> LaunchHosts {
            LaunchHosts::default()
        }

        fn cli_no_gui(&self) -> bool {
            false
        }
    }

    fn hook_args(launch_arguments: Option<Value>) -> LaunchHookArgs {
        LaunchHookArgs {
            launch_arguments,
            args: None,
            skip_version_check: None,
            log: LogHandOffWire {
                target: LogTargetWire {
                    kind: "game",
                    app_name: "App".to_string(),
                    runner: "legendary",
                    log_type: "launch",
                },
                disabled: false,
                rotate: true,
            },
        }
    }

    #[test]
    fn an_absent_argument_stays_absent_and_the_process_facts_are_the_shells() {
        let host: RunnerHost =
            serde_json::from_value(json!({ "env": { "A": "b" }, "path": "/bin" })).unwrap();
        let request = launch_request("App", hook_args(None), host, true);
        assert_eq!(request.app_name, "App");
        assert!(request.launch_arguments.is_none());
        assert!(request.args.is_empty());
        assert!(!request.skip_version_check);
        assert!(request.no_gui, "isCLINoGui is the shell's");
        assert_eq!(request.host.path, "/bin");
        assert_eq!(request.host.env.get("A").map(String::as_str), Some("b"));
        assert!(request.log.rotate && !request.log.disabled);
    }

    #[test]
    fn a_launch_option_is_read_as_the_renderer_sent_it_and_a_non_object_is_none() {
        let option = json!({ "type": "dlc", "dlcAppName": "Dlc1" });
        let request = launch_request("App", hook_args(Some(option)), RunnerHost::default(), false);
        let arguments = request.launch_arguments.expect("a launch option");
        assert_eq!(arguments.kind.as_deref(), Some("dlc"));
        assert_eq!(arguments.dlc_app_name.as_deref(), Some("Dlc1"));
        // `null` is no option, and a value that is not an object reads as an option that selects nothing.
        let null = launch_request(
            "App",
            hook_args(Some(Value::Null)),
            RunnerHost::default(),
            false,
        );
        assert!(null.launch_arguments.is_none());
        let odd = launch_request(
            "App",
            hook_args(Some(json!(7))),
            RunnerHost::default(),
            false,
        );
        assert_eq!(odd.launch_arguments.expect("an option").kind, None);
    }

    #[test]
    fn a_name_legendary_would_read_as_an_option_never_reaches_its_command_line() {
        let dlc = |name: &str| LaunchArguments {
            kind: Some("dlc".to_string()),
            dlc_app_name: Some(name.to_string()),
            ..LaunchArguments::default()
        };
        assert!(names_are_run_safe("App", None));
        assert!(names_are_run_safe("App", Some(&dlc("Dlc1"))));
        assert!(!names_are_run_safe("--force", None));
        assert!(!names_are_run_safe("", None));
        assert!(!names_are_run_safe(
            "App",
            Some(&dlc("--skip-version-check"))
        ));
    }

    #[test]
    fn a_failed_sync_is_logged_as_the_ts_handler_wrote_it() {
        assert_eq!(
            sync_failure_line(SyncDirection::SkipUpload, "Title", "x:bad-args"),
            "Error while downloading saves for Title. x:bad-args"
        );
        assert_eq!(
            sync_failure_line(SyncDirection::SkipDownload, "Title", "x:bad-args"),
            "Error uploading saves for Title. Error: x:bad-args"
        );
    }

    #[tokio::test]
    async fn another_runner_and_a_missing_context_are_unavailable() {
        let hooks = LegendaryHooks::new(Arc::new(NoContext));
        assert_eq!(
            hooks.game_title(RunnerName::Gog, "App").await,
            Err(HookError("unavailable"))
        );
        assert_eq!(
            hooks.game_title(RunnerName::Legendary, "App").await,
            Err(HookError("unavailable"))
        );
        assert_eq!(
            hooks.force_uninstall(RunnerName::Legendary, "App").await,
            Err(HookError("unavailable"))
        );
        assert_eq!(
            hooks
                .launch_facts(RunnerName::Legendary, "App")
                .await
                .map(|_| ()),
            Err(HookError("unavailable"))
        );
        assert_eq!(
            hooks
                .launch(RunnerName::Legendary, "App", hook_args(None))
                .await
                .map(|_| ()),
            Err(HookError("unavailable"))
        );
        let sync = SyncSavesArgs {
            direction: SyncDirection::SkipUpload,
            saves_path: Value::Null,
            gog_saves: Value::Null,
        };
        assert_eq!(
            hooks.sync_saves(RunnerName::Legendary, "App", sync).await,
            Err(HookError("unavailable"))
        );
    }
}
