//! `GogHooks`: the GOG half of the launch funnel's `ManagerHooks` (92-26, D-16, D-17, D-20).
//!
//! The funnel asks its store manager for a handful of things (`launch_facts`, `launch`, `game_title`, `force_uninstall`,
//! `sync_saves`, the presence pair and the playtime post). Until 92.1 the shell answers all of them over the sidecar, in the TS
//! manager. This type answers the eight GOG takes from Rust and adds no logic of its own: the launch is 92-24's
//! [`super::launch`], the presence, playtime, saves and force-uninstall are 92-20's, 92-22's and 92-23's functions, and the
//! two reads are [`super::game_title`] and [`super::launch_facts`]. Every other hook method keeps the trait default
//! (`unavailable`): `persist_bottle_wine_version` is not GOG's (the TS GOG manager defines none) and `wine_settings_write`
//! stays with the TS settings stores until Phase 98 (91.1-16, the operator's amendment of 2026-12-08).
//!
//! The crate reads no process fact of its own, so the shell supplies them through [`LaunchSource`], per call: the context
//! (looked up late, because the hooks are installed on the launch context before the GOG one exists), the process hosts a
//! launch runs under and whether the process started with `--no-gui`.
//!
//! **Which hooks are guarded.** A hook that is a short piece of work (everything but `launch`) runs under [`crate::guarded`]:
//! it holds a `Shutdown` registrant for exactly its lifetime and ends with the token. `launch` runs for as long as the game
//! does and is not wrapped: the funnel races the whole launch against the shutdown token, so the future is dropped at the
//! exit, comet's helper goes with it and the game, a `SpawnClass::Game` process, does not (D-17, T-92-136).
//!
//! A hook that fails answers the fixed category `failed` (T-88.2-14): no error text crosses into the funnel. A launch that goes
//! wrong is not a hook failure, though: it is the `{ launched: false }` answer, with the exception lines written by
//! [`super::launch`].

use std::sync::Arc;

use gamelib_core::process::BoxFuture;
use gamelib_launch::hooks::{
    GlobalFacts, HookError, LaunchFacts as SeamLaunchFacts, LaunchHookArgs, LaunchHookReply,
    ManagerHooks, SyncDirection, SyncSavesArgs,
};
use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_launch::runner::RunnerName;
use gamelib_log::{Level, Prefix};
use serde_json::Value;

use super::{
    game_title, launch, launch_facts, GamelibLaunchSteps, LaunchArguments, LaunchHosts,
    LaunchRequest, LaunchSteps,
};
use crate::ctx::GogCtx;
use crate::game::uninstall::force_uninstall;
use crate::presence::{hook_clear_presence, hook_set_presence};
use crate::saves::sync_saves::{sync_saves, FAILED as SYNC_FAILED};
use crate::saves::SaveLocation;

/// What the shell knows that a GOG hook may not read for itself.
pub trait LaunchSource: Send + Sync {
    /// The GOG context, or `None` before the shell installed it (every hook then answers `unavailable`).
    fn ctx(&self) -> Option<Arc<GogCtx>>;

    /// The process facts a launch runs under (its environment and `PATH`, the prepare step's host and the tool facts), read
    /// now, never held: the environment a launch sees is the one at the launch.
    fn hosts(&self) -> LaunchHosts;

    /// `isCLINoGui`: the process was started with `--no-gui`.
    fn cli_no_gui(&self) -> bool;

    /// The launcher steps one call goes through. Production is [`GamelibLaunchSteps`] over the context; a test answers its
    /// own.
    fn steps(&self, ctx: &Arc<GogCtx>, hosts: LaunchHosts) -> Arc<dyn LaunchSteps> {
        Arc::new(GamelibLaunchSteps::new((**ctx).clone(), hosts))
    }
}

/// `ManagerHooks` for GOG.
pub struct GogHooks {
    source: Arc<dyn LaunchSource>,
}

impl GogHooks {
    pub fn new(source: Arc<dyn LaunchSource>) -> GogHooks {
        GogHooks { source }
    }
}

/// The funnel's `launch` frame as the crate's request: the arguments as the TS passed them (an absent one stays absent, a
/// launch option that is not an object is none), `isCLINoGui`, the log hand-off and the runner host.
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
        no_gui,
        log: args.log.to_runner_hand_off(),
        host,
    }
}

/// Whether an app name may reach gogdl's command line: not empty and not starting with `-`, which gogdl would read as an
/// option of its own (T-92-144: the renderer sends the app name, and a launch option names no other game).
fn is_run_safe_app_name(app_name: &str) -> bool {
    !app_name.is_empty() && !app_name.starts_with('-')
}

/// The TS handler's line for a failed save sync (`answerFunnelHook`'s `sync_saves` catch), without the JS error text: the op's
/// fixed failure word stands in for it (T-92-145).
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

/// The GOG save locations the funnel sends (`gogSaves`): `null` is none (the TS `undefined`), a list is its locations. Anything
/// else is not what the TS manager's `syncSaves` could be handed.
fn save_locations(value: &Value) -> Result<Option<Vec<SaveLocation>>, HookError> {
    match value {
        Value::Null => Ok(None),
        Value::Array(_) => serde_json::from_value::<Vec<SaveLocation>>(value.clone())
            .map(Some)
            .map_err(|_| HookError("failed")),
        _ => Err(HookError("failed")),
    }
}

/// The guarded work of a hook: `Ok` is the hook's answer, anything else the fixed `failed`.
async fn hook_work<F>(op: &str, ctx: &GogCtx, work: F) -> Result<(), HookError>
where
    F: std::future::Future<Output = Result<(), HookError>>,
{
    match crate::guarded(op, ctx, async move {
        work.await
            .map(|()| Value::Null)
            .map_err(|e| e.0.to_string())
    })
    .await
    {
        Ok(_) => Ok(()),
        Err(_) => Err(HookError("failed")),
    }
}

impl ManagerHooks for GogHooks {
    fn game_title(
        &self,
        runner: RunnerName,
        app_name: &str,
    ) -> BoxFuture<Result<String, HookError>> {
        let source = Arc::clone(&self.source);
        let app_name = app_name.to_string();
        Box::pin(async move {
            if runner != RunnerName::Gog {
                return Err(HookError("unavailable"));
            }
            let ctx = source.ctx().ok_or(HookError("unavailable"))?;
            Ok(game_title(&ctx, &app_name))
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
            if runner != RunnerName::Gog {
                return Err(HookError("unavailable"));
            }
            let ctx = source.ctx().ok_or(HookError("unavailable"))?;
            hook_work("gog_hook_force_uninstall", &ctx, async {
                force_uninstall(&ctx, &app_name)
                    .await
                    .map_err(|_| HookError("failed"))
            })
            .await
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
            if runner != RunnerName::Gog {
                return Err(HookError("unavailable"));
            }
            let ctx = source.ctx().ok_or(HookError("unavailable"))?;
            let steps = source.steps(&ctx, source.hosts());
            let facts = launch_facts(&ctx, steps.as_ref(), &app_name, source.cli_no_gui());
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
            if runner != RunnerName::Gog {
                return Err(HookError("unavailable"));
            }
            let ctx = source.ctx().ok_or(HookError("unavailable"))?;
            // A name gogdl would read as an option never reaches it (T-92-144).
            if !is_run_safe_app_name(&app_name) {
                return Err(HookError("failed"));
            }
            let hosts = source.hosts();
            let request =
                launch_request(&app_name, args, hosts.runner.clone(), source.cli_no_gui());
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
            if runner != RunnerName::Gog {
                return Err(HookError("unavailable"));
            }
            let ctx = source.ctx().ok_or(HookError("unavailable"))?;
            let host = source.hosts().runner;
            let locations = save_locations(&args.gog_saves)?;
            hook_work("gog_hook_sync_saves", &ctx, async {
                let arg = args.direction.flag();
                match sync_saves(&ctx, &host, &app_name, arg, locations.as_deref()).await {
                    Ok(_) => Ok(()),
                    Err(_) => {
                        let title = game_title(&ctx, &app_name);
                        ctx.launch.log_sink.general(
                            Prefix::Backend,
                            Level::Error,
                            &sync_failure_line(args.direction, &title, SYNC_FAILED),
                        );
                        Err(HookError("failed"))
                    }
                }
            })
            .await
        })
    }

    fn set_presence(&self, runner: RunnerName, app_name: &str) -> BoxFuture<Result<(), HookError>> {
        let source = Arc::clone(&self.source);
        let app_name = app_name.to_string();
        Box::pin(async move {
            if runner != RunnerName::Gog {
                return Err(HookError("unavailable"));
            }
            let ctx = source.ctx().ok_or(HookError("unavailable"))?;
            let host = source.hosts().runner;
            hook_work("gog_hook_set_presence", &ctx, async {
                hook_set_presence(&ctx, &host, &app_name).await;
                Ok(())
            })
            .await
        })
    }

    fn clear_presence(&self, runner: RunnerName) -> BoxFuture<Result<(), HookError>> {
        let source = Arc::clone(&self.source);
        Box::pin(async move {
            if runner != RunnerName::Gog {
                return Err(HookError("unavailable"));
            }
            let ctx = source.ctx().ok_or(HookError("unavailable"))?;
            let host = source.hosts().runner;
            hook_work("gog_hook_clear_presence", &ctx, async {
                hook_clear_presence(&ctx, &host).await;
                Ok(())
            })
            .await
        })
    }

    /// `update_gog_playtime` carries no runner: the TS handler went to the GOG manager unconditionally.
    fn update_gog_playtime(
        &self,
        app_name: &str,
        start_iso: &str,
        end_iso: &str,
    ) -> BoxFuture<Result<(), HookError>> {
        let source = Arc::clone(&self.source);
        let app_name = app_name.to_string();
        let (start, end) = (start_iso.to_string(), end_iso.to_string());
        Box::pin(async move {
            let ctx = source.ctx().ok_or(HookError("unavailable"))?;
            let host = source.hosts().runner;
            hook_work("gog_hook_update_playtime", &ctx, async {
                crate::playtime::update_gog_playtime(&ctx, &host, &app_name, &start, &end)
                    .await
                    .map_err(|_| HookError("failed"))
            })
            .await
        })
    }
}

#[cfg(test)]
mod tests {
    use gamelib_launch::funnel::log::{LogHandOffWire, LogTargetWire};
    use serde_json::json;

    use super::*;

    /// A source with no context, as the shell is before it installs the GOG one.
    struct NoContext;

    impl LaunchSource for NoContext {
        fn ctx(&self) -> Option<Arc<GogCtx>> {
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
                    runner: "gog",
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
        assert!(request.no_gui, "isCLINoGui is the shell's");
        assert_eq!(request.host.path, "/bin");
        assert_eq!(request.host.env.get("A").map(String::as_str), Some("b"));
        assert!(request.log.rotate && !request.log.disabled);
    }

    #[test]
    fn a_launch_option_is_read_as_the_renderer_sent_it_and_a_non_object_is_none() {
        let option = json!({ "type": "altExe", "executable": "other.exe" });
        let request = launch_request("App", hook_args(Some(option)), RunnerHost::default(), false);
        let arguments = request.launch_arguments.expect("a launch option");
        assert!(arguments.is_alt_exe());
        assert_eq!(arguments.executable.as_deref(), Some("other.exe"));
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
    fn a_name_gogdl_would_read_as_an_option_never_reaches_its_command_line() {
        assert!(is_run_safe_app_name("1423049311"));
        assert!(is_run_safe_app_name("gog-redist"));
        assert!(!is_run_safe_app_name("--force"));
        assert!(!is_run_safe_app_name("-1"));
        assert!(!is_run_safe_app_name(""));
    }

    #[test]
    fn a_failed_sync_is_logged_as_the_ts_handler_wrote_it() {
        assert_eq!(
            sync_failure_line(SyncDirection::SkipUpload, "Title", "x:failed"),
            "Error while downloading saves for Title. x:failed"
        );
        assert_eq!(
            sync_failure_line(SyncDirection::SkipDownload, "Title", "x:failed"),
            "Error uploading saves for Title. Error: x:failed"
        );
    }

    #[test]
    fn the_save_locations_are_a_list_a_null_or_a_refusal() {
        assert_eq!(save_locations(&Value::Null), Ok(None));
        assert_eq!(save_locations(&json!([])), Ok(Some(Vec::new())));
        let list = save_locations(&json!([{ "name": "slot1", "location": "/s/1" }]))
            .unwrap()
            .unwrap();
        assert_eq!(list[0].name, "slot1");
        assert!(save_locations(&json!([{ "name": "x" }])).is_err());
        assert!(save_locations(&json!("saves")).is_err());
    }

    #[tokio::test]
    async fn another_runner_and_a_missing_context_are_unavailable() {
        let hooks = GogHooks::new(Arc::new(NoContext));
        let unavailable: Result<(), HookError> = Err(HookError("unavailable"));
        assert_eq!(
            hooks
                .game_title(RunnerName::Legendary, "App")
                .await
                .map(|_| ()),
            unavailable
        );
        assert_eq!(
            hooks.game_title(RunnerName::Gog, "App").await.map(|_| ()),
            unavailable
        );
        assert_eq!(
            hooks.force_uninstall(RunnerName::Gog, "App").await,
            unavailable
        );
        assert_eq!(
            hooks.launch_facts(RunnerName::Gog, "App").await.map(|_| ()),
            unavailable
        );
        assert_eq!(
            hooks
                .launch(RunnerName::Gog, "App", hook_args(None))
                .await
                .map(|_| ()),
            unavailable
        );
        assert_eq!(
            hooks
                .launch(RunnerName::Legendary, "App", hook_args(None))
                .await
                .map(|_| ()),
            unavailable
        );
        let sync = SyncSavesArgs {
            direction: SyncDirection::SkipUpload,
            saves_path: Value::Null,
            gog_saves: Value::Null,
        };
        assert_eq!(
            hooks.sync_saves(RunnerName::Gog, "App", sync).await,
            unavailable
        );
        assert_eq!(
            hooks.set_presence(RunnerName::Gog, "App").await,
            unavailable
        );
        assert_eq!(hooks.clear_presence(RunnerName::Gog).await, unavailable);
        assert_eq!(
            hooks.update_gog_playtime("App", "a", "b").await,
            unavailable
        );
    }

    #[tokio::test]
    async fn the_two_hooks_gog_does_not_define_keep_the_trait_default() {
        let hooks = GogHooks::new(Arc::new(NoContext));
        assert_eq!(
            hooks
                .persist_bottle_wine_version(RunnerName::Gog, "App", json!({}))
                .await,
            Err(HookError("unavailable"))
        );
        assert_eq!(
            hooks
                .wine_settings_write("App", gamelib_launch::hooks::WineSettingsWrite::default())
                .await,
            Err(HookError("unavailable"))
        );
    }
}
